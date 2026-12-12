//! Continuous league PPO trainer for the tank arena.
//!
//! Each of the eight tanks owns an independent policy network. Every iteration
//! trains one focal tank against a frozen lineup drawn from a league of past
//! snapshots and the tactical scripted sparring partner. This keeps the
//! learning signal stable (opponents do not move under the policy's feet)
//! while still producing eight distinct, self-play-trained brains.
//!
//! Training is resumable: `--init assets/weights.json` continues a checkpoint.

use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tanksim::nn::{gauss, Brain, BrainMeta, BrainPack, HIDDEN, INPUTS, OUTPUTS};
use tanksim::*;

pub const AGENTS: usize = 8;
const SCRIPTED_OPPONENTS: usize = 2;
const TANKS: usize = AGENTS + SCRIPTED_OPPONENTS;
const LEAGUE_OPPONENTS: usize = TANKS - 1 - SCRIPTED_OPPONENTS;
const FIRE_SCALE: f32 = 3.0;
const VH: usize = 128;
const GAMMA: f32 = 0.995;
const LAMBDA: f32 = 0.95;
const CLIP: f32 = 0.18;
const ENT_COEF: f32 = 0.0012;
const VALUE_COEF: f32 = 0.5;
const POLICY_LR: f32 = 2.2e-4;
const VALUE_LR: f32 = 7.0e-4;
const EPOCHS: usize = 4;
const MINIBATCH: usize = 256;
const LOG_STD_MIN: f32 = -2.0;
const LOG_STD_MAX: f32 = 0.35;
const LEAGUE_CAP: usize = 40;

#[derive(Clone)]
struct Policy {
    brain: Brain,
    log_std: [f32; 3],
}

#[derive(Clone)]
struct Critic {
    w1: Vec<f32>,
    b1: Vec<f32>,
    w2: Vec<f32>,
    b2: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Action {
    cont: [f32; 3],
    raw: [f32; 3],
    fire: bool,
    logp: f32,
}

#[derive(Clone)]
struct Step {
    obs: [f32; INPUTS],
    act: Action,
    value: f32,
    reward: f32,
    done: bool,
    dodge_teacher: Option<[f32; 2]>,
}

#[derive(Clone, Copy)]
struct Snap {
    kills: u32,
    deaths: u32,
    dmg_dealt: f32,
    dmg_taken: f32,
    shots: u32,
    hits: u32,
    alive: bool,
}

struct Batch {
    obs: Vec<[f32; INPUTS]>,
    cont: Vec<[f32; 3]>,
    raw: Vec<[f32; 3]>,
    dodge_teacher: Vec<Option<[f32; 2]>>,
    fire: Vec<bool>,
    old_logp: Vec<f32>,
    adv: Vec<f32>,
    ret: Vec<f32>,
}

#[derive(Default)]
struct EvalStats {
    games: f32,
    kills: f32,
    deaths: f32,
    shots: f32,
    hits: f32,
    dmg_dealt: f32,
    dmg_taken: f32,
    distance_sum: f32,
    distance_n: f32,
    threat_steps: f32,
    dodge_steps: f32,
    evades: f32,
}

pub struct Config {
    pub iters: u32,
    pub steps_per_iter: usize,
    pub eval_every: u32,
    pub seed: u64,
    pub pretrain: bool,
    pub init: Option<PathBuf>,
    pub weights_path: PathBuf,
    pub report_path: PathBuf,
}

impl Critic {
    fn new(rng: &mut Rng) -> Self {
        let l1 = (6.0f32 / (INPUTS + VH) as f32).sqrt();
        Self {
            w1: (0..INPUTS * VH).map(|_| rng.range(-l1, l1)).collect(),
            b1: vec![0.0; VH],
            w2: (0..VH).map(|_| rng.range(-0.1, 0.1)).collect(),
            b2: 0.0,
        }
    }

    fn forward(&self, x: &[f32; INPUTS], hidden: &mut [f32; VH]) -> f32 {
        for h in 0..VH {
            let row = &self.w1[h * INPUTS..(h + 1) * INPUTS];
            let mut sum = self.b1[h];
            for (w, v) in row.iter().zip(x.iter()) {
                sum += w * v;
            }
            hidden[h] = sum.tanh();
        }
        let mut v = self.b2;
        for h in 0..VH {
            v += self.w2[h] * hidden[h];
        }
        v
    }
}

impl Policy {
    fn new(rng: &mut Rng) -> Self {
        Self {
            brain: Brain::random(rng),
            log_std: [-0.9; 3],
        }
    }

    fn from_brain(brain: Brain) -> Self {
        Self {
            brain,
            log_std: [-0.9; 3],
        }
    }

    fn sample(&self, obs: &[f32; INPUTS], rng: &mut Rng) -> Action {
        let mut hidden = [0.0f32; HIDDEN];
        let mut out = [0.0f32; OUTPUTS];
        self.brain.forward(obs, &mut hidden, &mut out);
        let mut act = Action::default();
        let mut logp = 0.0f32;
        for j in 0..3 {
            let std = self.log_std[j].exp().max(1e-4);
            let u = out[j] + std * gauss(rng);
            act.raw[j] = u;
            act.cont[j] = u.tanh();
            let d = (u - out[j]) / std;
            let a = act.cont[j];
            logp += -0.5 * d * d - self.log_std[j] - 0.918_938_5 - (1.0 - a * a).max(1e-6).ln();
        }
        let p = sigmoid(FIRE_SCALE * out[3]);
        act.fire = rng.next_f32() < p;
        logp += if act.fire { p.ln() } else { (1.0 - p).ln() };
        act.logp = logp;
        act
    }

    fn log_prob(&self, out: &[f32; OUTPUTS], act: &Action) -> f32 {
        let mut logp = 0.0f32;
        for j in 0..3 {
            let std = self.log_std[j].exp().max(1e-4);
            let d = (act.raw[j] - out[j]) / std;
            let a = act.cont[j];
            logp += -0.5 * d * d - self.log_std[j] - 0.918_938_5 - (1.0 - a * a).max(1e-6).ln();
        }
        let p = sigmoid(FIRE_SCALE * out[3]).clamp(1e-6, 1.0 - 1e-6);
        logp += if act.fire { p.ln() } else { (1.0 - p).ln() };
        logp
    }

    fn act_deterministic(&self, obs: &[f32; INPUTS]) -> Control {
        let mut hidden = [0.0f32; HIDDEN];
        let mut out = [0.0f32; OUTPUTS];
        self.brain.forward(obs, &mut hidden, &mut out);
        Control {
            throttle: out[0].clamp(-1.0, 1.0),
            steer: out[1].clamp(-1.0, 1.0),
            turret: out[2].clamp(-1.0, 1.0),
            fire: out[3] > 0.35,
        }
    }
}

pub fn run(cfg: &Config) {
    println!("=== NEURAL TANK ARENA :: LEAGUE PPO SELF-PLAY ===");
    println!(
        "agents {} | obs {} | hidden {} | params {} | iters {} | steps/iter {}",
        AGENTS,
        INPUTS,
        HIDDEN,
        tanksim::PARAMS,
        cfg.iters,
        cfg.steps_per_iter
    );
    let mut rng = Rng::new(cfg.seed);
    let mut policies: Vec<Policy> = Vec::with_capacity(AGENTS);
    let mut critics: Vec<Critic> = Vec::with_capacity(AGENTS);
    let mut loaded = 0usize;
    if let Some(path) = &cfg.init {
        if let Ok(text) = fs::read_to_string(path) {
            if let Ok(pack) = serde_json::from_str::<BrainPack>(&text) {
                if pack.meta.inputs == INPUTS && pack.brains.len() == AGENTS {
                    for b in pack.brains {
                        policies.push(Policy::from_brain(b));
                        loaded += 1;
                    }
                }
            }
        }
    }
    if loaded == 0 && cfg.pretrain {
        println!("collecting tactical demonstrations for behavior-clone warm start ...");
        let base = behavior_clone(&mut rng);
        policies.push(Policy::from_brain(base.clone()));
        while policies.len() < AGENTS {
            let mut b = base.clone();
            b.mutate(&mut rng, 0.025, 0.2);
            policies.push(Policy::from_brain(b));
        }
    }
    while policies.len() < AGENTS {
        policies.push(Policy::new(&mut rng));
    }
    for _ in 0..AGENTS {
        critics.push(Critic::new(&mut rng));
    }
    let mut policy_opts: Vec<PolicyOpt> = (0..AGENTS).map(|_| PolicyOpt::new()).collect();
    let mut critic_opts: Vec<CriticOpt> = (0..AGENTS).map(|_| CriticOpt::new()).collect();
    if loaded > 0 {
        println!(
            "resumed {loaded} policies from {}",
            cfg.init.as_ref().unwrap().display()
        );
    }

    // A fixed evaluation lineup makes scores comparable between checkpoints.
    let eval_opponents: Vec<Brain> = (0..LEAGUE_OPPONENTS)
        .map(|i| policies[(i + 1) % AGENTS].brain.clone())
        .collect();

    // League of frozen snapshots; starts with the cloned population.
    let mut league: Vec<Brain> = policies.iter().map(|p| p.brain.clone()).collect();

    let mut best_score;
    let mut best_iter = 0u32;
    let mut history = Vec::new();
    {
        let (fitness, stats) = evaluate_vs(&policies, &eval_opponents, cfg.seed ^ 0xA11CE, 3, 45.0);
        let score = fitness.iter().sum::<f32>() / AGENTS as f32;
        best_score = score;
        if loaded == 0 {
            save_pack(&policies, &fitness, 0, score, &cfg.weights_path);
        }
        let games = stats.games.max(1.0);
        println!(
            "initial score {:.1} | k {:.1} d {:.1} dmg {:.0} dist {:.0} dodge {:.0}% ev {:.1}",
            score,
            stats.kills / games,
            stats.deaths / games,
            stats.dmg_dealt / games,
            stats.distance_sum / stats.distance_n.max(1.0),
            dodge_pct(&stats),
            stats.evades / games
        );
    }

    let started = Instant::now();
    let steps_per_agent = (cfg.steps_per_iter / AGENTS).max(128);

    for iter in 1..=cfg.iters {
        let t0 = Instant::now();
        // Anneal exploration smoothly: the old one-shot decay collapsed the
        // policy to nearly deterministic behavior at iteration 50.
        let target_std = -0.9 - 0.65 * (iter as f32 / cfg.iters.max(1) as f32);
        for p in policies.iter_mut() {
            for s in p.log_std.iter_mut() {
                *s = target_std.max(LOG_STD_MIN);
            }
        }

        let lineups: Vec<Vec<Brain>> = (0..AGENTS)
            .map(|_| sample_lineup(&league, &mut rng))
            .collect();
        let seeds: Vec<u64> = (0..AGENTS)
            .map(|i| {
                mix64(
                    cfg.seed
                        ^ (iter as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                        ^ (i as u64).wrapping_mul(0xD1B5_4A32_1F3B_5C7D),
                )
            })
            .collect();
        let batches: Vec<Vec<Step>> = policies
            .par_iter()
            .zip(critics.par_iter())
            .enumerate()
            .map(|(i, (policy, critic))| {
                let mut local_rng = Rng::new(seeds[i] ^ 0xA5A5_F00D);
                let mut batch = Vec::with_capacity(steps_per_agent);
                let teacher_slots = if iter <= 20 {
                    5
                } else if iter <= 70 {
                    4
                } else if iter <= 150 {
                    3
                } else {
                    SCRIPTED_OPPONENTS
                };
                let survival = i % 8 < 3;
                collect_focal(
                    policy,
                    critic,
                    &mut batch,
                    &mut local_rng,
                    &lineups[i],
                    seeds[i],
                    steps_per_agent,
                    teacher_slots,
                    survival,
                );
                batch
            })
            .collect();
        let built: Vec<Batch> = batches.par_iter().map(|b| build_batch(b)).collect();
        policies
            .par_iter_mut()
            .zip(critics.par_iter_mut())
            .zip(policy_opts.par_iter_mut())
            .zip(critic_opts.par_iter_mut())
            .enumerate()
            .for_each(|(i, (((policy, critic), opt_p), opt_v))| {
                train_policy(
                    policy,
                    critic,
                    &built[i],
                    iter as u64 + i as u64,
                    opt_p,
                    opt_v,
                );
            });

        if iter % 8 == 0 {
            let pick = rng.range_usize(0, AGENTS);
            league.push(policies[pick].brain.clone());
            if league.len() > LEAGUE_CAP {
                league.remove(0);
            }
        }

        if iter % cfg.eval_every == 0 || iter == cfg.iters {
            let (fitness, stats) =
                evaluate_vs(&policies, &eval_opponents, cfg.seed ^ 0xA11CE, 3, 45.0);
            let score = fitness.iter().sum::<f32>() / AGENTS as f32;
            let games = stats.games.max(1.0);
            let mean_dist = stats.distance_sum / stats.distance_n.max(1.0);
            let acc = if stats.shots > 0.0 {
                stats.hits / stats.shots
            } else {
                0.0
            };
            println!(
                "iter {:>4}/{} | score {:>8.1} | k {:>4.1} d {:>4.1} dmg {:>6.0} taken {:>5.0} acc {:.0}% dist {:.0} dodge {:.0}% ev {:.1} | {:.1}s",
                iter,
                cfg.iters,
                score,
                stats.kills / games,
                stats.deaths / games,
                stats.dmg_dealt / games,
                stats.dmg_taken / games,
                acc * 100.0,
                mean_dist,
                dodge_pct(&stats),
                stats.evades / games,
                t0.elapsed().as_secs_f32()
            );
            history.push(serde_json::json!({
                "iteration": iter,
                "score": score,
                "kills": stats.kills / games,
                "deaths": stats.deaths / games,
                "damage": stats.dmg_dealt / games,
                "damage_taken": stats.dmg_taken / games,
                "accuracy": acc,
                "avg_distance": mean_dist,
                "dodge": dodge_pct(&stats),
                "evades": stats.evades / games,
                "league": league.len(),
            }));
            if score > best_score {
                best_score = score;
                best_iter = iter;
                save_pack(&policies, &fitness, iter, score, &cfg.weights_path);
                println!("    new best -> {}", cfg.weights_path.display());
            }
            write_report(
                &cfg.report_path,
                iter,
                best_iter,
                best_score,
                &history,
                cfg.iters,
                league.len(),
            );
        }
    }

    let (fitness, _stats) = evaluate_vs(&policies, &eval_opponents, cfg.seed ^ 0xBEEF, 3, 60.0);
    let final_score = fitness.iter().sum::<f32>() / AGENTS as f32;
    if final_score > best_score {
        save_pack(
            &policies,
            &fitness,
            cfg.iters,
            final_score,
            &cfg.weights_path,
        );
    }
    println!(
        "done in {:.1}s | best score {:.1} @ iter {} | weights {}",
        started.elapsed().as_secs_f32(),
        best_score.max(final_score),
        best_iter,
        cfg.weights_path.display()
    );
}

fn sample_lineup(league: &[Brain], rng: &mut Rng) -> Vec<Brain> {
    let mut out = Vec::with_capacity(LEAGUE_OPPONENTS);
    for _ in 0..LEAGUE_OPPONENTS {
        if league.is_empty() {
            break;
        }
        let i = rng.range_usize(0, league.len());
        out.push(league[i].clone());
    }
    out
}

fn survival_world(seed: u64) -> World {
    let mut world = World::new(seed, 2, 0, 9999);
    world.arena.tiles.fill(Tile::Empty);
    world.round_duration = 1_000.0;
    world.round_time = 1_000.0;
    let mut rng = Rng::new(seed ^ 0x51A7_E7AD);
    let angle = rng.range(0.0, std::f32::consts::TAU);
    let center = Vec2::new(WORLD_W * 0.5, WORLD_H * 0.5);
    let radius = 205.0;
    let a = center + Vec2::from_angle(angle) * radius;
    let b = center - Vec2::from_angle(angle) * radius;
    world.tanks[0].pos = a;
    world.tanks[1].pos = b;
    let facing = (b - a).angle();
    world.tanks[0].body_ang = facing;
    world.tanks[0].turret_ang = facing;
    world.tanks[1].body_ang = facing + std::f32::consts::PI;
    world.tanks[1].turret_ang = facing + std::f32::consts::PI;
    world.tanks[0].shield = 0.0;
    world.tanks[1].shield = 0.0;
    world
}

fn collect_focal(
    policy: &Policy,
    critic: &Critic,
    batch: &mut Vec<Step>,
    rng: &mut Rng,
    opponents: &[Brain],
    seed: u64,
    steps: usize,
    teacher_slots: usize,
    survival: bool,
) {
    let mut world = if survival {
        survival_world(seed)
    } else {
        World::new(seed, TANKS, 0, 9999)
    };
    if !survival {
        world.round_duration = 1_000.0;
        world.round_time = 1_000.0;
    }
    let mut obs = [0.0f32; INPUTS];
    let mut oobs = [0.0f32; INPUTS];
    let mut ohidden = [0.0f32; HIDDEN];
    let mut oout = [0.0f32; OUTPUTS];
    let mut vhidden = [0.0f32; VH];

    for _step in 0..steps {
        let before = {
            let focal = &world.tanks[0];
            Snap {
                kills: focal.kills,
                deaths: focal.deaths,
                dmg_dealt: focal.dmg_dealt,
                dmg_taken: focal.dmg_taken,
                shots: focal.shots,
                hits: focal.hits,
                alive: focal.alive,
            }
        };
        let mut act = Action::default();
        let mut value = 0.0f32;
        if before.alive {
            world.observe_tank(0, &mut obs);
            act = policy.sample(&obs, rng);
            value = critic.forward(&obs, &mut vhidden);
            world.tanks[0].control = Control {
                throttle: act.cont[0],
                steer: act.cont[1],
                turret: act.cont[2],
                fire: act.fire,
            };
        } else {
            world.tanks[0].control = Control::IDLE;
        }

        for idx in 1..world.tanks.len() {
            if !world.tanks[idx].alive {
                world.tanks[idx].control = Control::IDLE;
                continue;
            }
            if idx <= teacher_slots {
                world.tanks[idx].control = scripted_control(&world, idx);
            } else {
                let brain = &opponents[idx.saturating_sub(teacher_slots + 1).min(opponents.len() - 1)];
                world.observe_tank(idx, &mut oobs);
                brain.forward(&oobs, &mut ohidden, &mut oout);
                world.tanks[idx].control = Control::from_outputs(&oout);
            }
        }

        // Demonstration label must describe the same state the policy saw:
        // compute it before physics advances, never from the post-step world.
        let dodge_teacher = if before.alive {
            urgent_dodge_demo(&world, &world.tanks[0], 0)
        } else {
            None
        };

        world.step_control();
        if before.alive {
            let after = &world.tanks[0];
            let died = after.deaths > before.deaths;
            let mut reward = if survival { 0.014 } else { 0.0025 };
            reward += 0.060 * (after.dmg_dealt - before.dmg_dealt);
            reward -= if survival { 0.085 } else { 0.045 }
                * (after.dmg_taken - before.dmg_taken);
            // hits counts shots this tank landed on enemies, so it is a
            // positive signal only. Damage taken already covers being hit.
            reward += 0.9 * (after.hits - before.hits) as f32;
            reward += 12.0 * (after.kills - before.kills) as f32;
            reward -= 0.006 * (after.shots - before.shots) as f32;
            if died {
                reward -= if survival { 10.0 } else { 8.0 };
            } else {
                reward += shaping(&world, after, 0);
                let ev = world
                    .events
                    .iter()
                    .filter(|e| matches!(e, Event::Evade { tank: 0, .. }))
                    .count();
                reward += if survival { 1.15 } else { 0.65 } * ev as f32;
            }
            batch.push(Step {
                obs,
                act,
                value,
                reward,
                done: died,
                dodge_teacher,
            });
        }
        world.clear_events();
        if survival && !world.tanks[0].alive {
            // Fresh duel immediately after a death; stats and GAE terminate
            // at the death transition, without a respawn-delay gap.
            world = survival_world(seed.wrapping_add(_step as u64 + 1));
        }
    }
    if let Some(last) = batch.last_mut() {
        last.done = true;
    }
}

fn urgent_dodge_demo(world: &World, tank: &Tank, id: usize) -> Option<[f32; 2]> {
    let mut best: Option<(f32, Vec2, f32)> = None;
    for b in world.bullets.iter().filter(|b| b.owner != id) {
        let to = tank.pos - b.pos;
        let speed = b.vel.len().max(1.0);
        let dir = b.vel / speed;
        let along = to.dot(dir);
        let tti = along / speed;
        let lateral = to.dot(dir.perp());
        if b.vel.dot(to.normalized()) <= 20.0
            || !(0.0..0.85).contains(&tti)
            || lateral.abs() > 85.0
        {
            continue;
        }
        let urgency = (1.0 - tti / 0.85) * (1.0 - lateral.abs() / 85.0);
        if best.map(|(u, _, _)| urgency > u).unwrap_or(true) {
            let sign = if lateral.abs() > 2.0 {
                lateral.signum()
            } else {
                let left = world.arena.ray(tank.pos, -dir.perp(), 110.0);
                let right = world.arena.ray(tank.pos, dir.perp(), 110.0);
                if right >= left { 1.0 } else { -1.0 }
            };
            best = Some((urgency, dir.perp() * sign, tti));
        }
    }
    let (_, escape, tti) = best?;
    let desired = escape.angle();
    let err = wrap_pi(desired - tank.body_ang);
    let steer = (err * 2.8).clamp(-1.0, 1.0);
    let throttle = if tti < 0.42 {
        1.0
    } else {
        (0.72 + 0.28 * err.cos().max(0.0)).clamp(0.0, 1.0)
    };
    Some([throttle, steer])
}

fn shaping(world: &World, tank: &Tank, id: usize) -> f32 {
    let mut r = 0.0f32;
    let mut nearest: Option<(f32, &Tank)> = None;
    for (j, o) in world.tanks.iter().enumerate() {
        if j == id || !o.alive {
            continue;
        }
        let d = (o.pos - tank.pos).len();
        if nearest.map(|(nd, _)| d < nd).unwrap_or(true) {
            nearest = Some((d, o));
        }
    }
    if let Some((dist, enemy)) = nearest {
        if dist < 120.0 {
            r -= 0.0040 * (120.0 - dist) / 120.0;
        } else if dist > 480.0 {
            r -= 0.0018 * ((dist - 480.0) / 480.0).min(1.0);
        }
        let aim = wrap_pi((enemy.pos - tank.pos).angle() - tank.turret_ang);
        r += 0.0025 * aim.cos().max(0.0);
        if tank.hp < 45.0 {
            let toward = tank.vel.dot((enemy.pos - tank.pos).normalized());
            if toward < -15.0 {
                r += 0.002;
            } else if toward > 25.0 {
                r -= 0.002;
            }
        }
    }

    for b in world.bullets.iter() {
        if b.owner == id {
            continue;
        }
        let speed = b.vel.len().max(1.0);
        let dir = b.vel * (1.0 / speed);
        let to_tank = tank.pos - b.pos;
        let closing = b.vel.dot(to_tank.normalized());
        if closing <= 20.0 {
            continue;
        }
        let tti = to_tank.dot(dir) / speed;
        if !(0.0..1.05).contains(&tti) {
            continue;
        }
        let lateral = to_tank.dot(dir.perp());
        let miss = lateral.abs();
        if miss < 105.0 {
            let urgency = (1.0 - miss / 105.0) * (1.0 - tti / 1.05);
            r -= 0.020 * urgency;
            let sign = if lateral.abs() > 1.0 {
                lateral.signum()
            } else if tank.vel.dot(dir.perp()) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let escape = dir.perp() * sign;
            let lateral_speed = tank.vel.dot(escape);
            r += 0.026 * (lateral_speed / MAX_SPEED).clamp(-0.2, 1.0) * urgency;
            // Reward increasing the predicted miss radius, not merely
            // spinning the tracks while already safely outside the path.
            if lateral_speed * lateral.signum() > 20.0 {
                r += 0.010 * urgency;
            }
        }
    }
    r
}

fn build_batch(steps: &[Step]) -> Batch {
    let mut b = Batch {
        obs: Vec::with_capacity(steps.len()),
        cont: Vec::with_capacity(steps.len()),
        raw: Vec::with_capacity(steps.len()),
        dodge_teacher: Vec::with_capacity(steps.len()),
        fire: Vec::with_capacity(steps.len()),
        old_logp: Vec::with_capacity(steps.len()),
        adv: vec![0.0; steps.len()],
        ret: vec![0.0; steps.len()],
    };
    for s in steps {
        b.obs.push(s.obs);
        b.cont.push(s.act.cont);
        b.raw.push(s.act.raw);
        b.dodge_teacher.push(s.dodge_teacher);
        b.fire.push(s.act.fire);
        b.old_logp.push(s.act.logp);
    }
    for i in (0..steps.len()).rev() {
        let s = &steps[i];
        let nonterminal = if s.done { 0.0 } else { 1.0 };
        let next_v = if i + 1 < steps.len() && !s.done {
            steps[i + 1].value
        } else {
            0.0
        };
        let next_adv = if i + 1 < steps.len() && !s.done {
            b.adv[i + 1]
        } else {
            0.0
        };
        let delta = s.reward + GAMMA * next_v * nonterminal - s.value;
        let gae = delta + GAMMA * LAMBDA * nonterminal * next_adv;
        b.adv[i] = gae;
        b.ret[i] = gae + s.value;
    }
    let n = b.adv.len() as f32;
    if n > 1.0 {
        let mean = b.adv.iter().sum::<f32>() / n;
        let var = b.adv.iter().map(|a| (a - mean) * (a - mean)).sum::<f32>() / n;
        let std = var.sqrt().max(1e-5);
        for a in b.adv.iter_mut() {
            *a = (*a - mean) / std;
        }
    }
    b
}

#[derive(Default)]
struct Grads {
    gw1: Vec<f32>,
    gb1: Vec<f32>,
    gw2: Vec<f32>,
    gb2: Vec<f32>,
    gw3: Vec<f32>,
    gb3: Vec<f32>,
    log_std: [f32; 3],
}

impl Grads {
    fn new() -> Self {
        Self {
            gw1: vec![0.0; INPUTS * HIDDEN],
            gb1: vec![0.0; HIDDEN],
            gw2: vec![0.0; HIDDEN * HIDDEN],
            gb2: vec![0.0; HIDDEN],
            gw3: vec![0.0; HIDDEN * OUTPUTS],
            gb3: vec![0.0; OUTPUTS],
            log_std: [0.0; 3],
        }
    }
    fn zero(&mut self) {
        self.gw1.iter_mut().for_each(|v| *v = 0.0);
        self.gb1.iter_mut().for_each(|v| *v = 0.0);
        self.gw2.iter_mut().for_each(|v| *v = 0.0);
        self.gb2.iter_mut().for_each(|v| *v = 0.0);
        self.gw3.iter_mut().for_each(|v| *v = 0.0);
        self.gb3.iter_mut().for_each(|v| *v = 0.0);
        self.log_std = [0.0; 3];
    }
    fn norm(&self) -> f32 {
        self.gw1
            .iter()
            .chain(self.gb1.iter())
            .chain(self.gw2.iter())
            .chain(self.gb2.iter())
            .chain(self.gw3.iter())
            .chain(self.gb3.iter())
            .chain(self.log_std.iter())
            .map(|v| v * v)
            .sum::<f32>()
            .sqrt()
    }
}

struct CriticGrads {
    gw1: Vec<f32>,
    gb1: Vec<f32>,
    gw2: Vec<f32>,
    gb2: f32,
}
impl CriticGrads {
    fn new() -> Self {
        Self {
            gw1: vec![0.0; INPUTS * VH],
            gb1: vec![0.0; VH],
            gw2: vec![0.0; VH],
            gb2: 0.0,
        }
    }
    fn zero(&mut self) {
        self.gw1.iter_mut().for_each(|v| *v = 0.0);
        self.gb1.iter_mut().for_each(|v| *v = 0.0);
        self.gw2.iter_mut().for_each(|v| *v = 0.0);
        self.gb2 = 0.0;
    }
    fn norm(&self) -> f32 {
        self.gw1
            .iter()
            .chain(self.gb1.iter())
            .chain(self.gw2.iter())
            .map(|v| v * v)
            .sum::<f32>()
            .sqrt()
    }
}

struct Adam {
    m: Vec<f32>,
    v: Vec<f32>,
    t: u32,
}
impl Adam {
    fn new(n: usize) -> Self {
        Self {
            m: vec![0.0; n],
            v: vec![0.0; n],
            t: 0,
        }
    }
    fn step(&mut self, params: &mut [f32], grads: &[f32], scale: f32, lr: f32) {
        self.t += 1;
        let b1 = 0.9f32;
        let b2 = 0.999f32;
        let eps = 1e-8f32;
        let c1 = 1.0 - b1.powi(self.t as i32);
        let c2 = 1.0 - b2.powi(self.t as i32);
        for i in 0..params.len() {
            let g = grads[i] * scale;
            self.m[i] = b1 * self.m[i] + (1.0 - b1) * g;
            self.v[i] = b2 * self.v[i] + (1.0 - b2) * g * g;
            let mh = self.m[i] / c1;
            let vh = self.v[i] / c2;
            params[i] = (params[i] - lr * mh / (vh.sqrt() + eps)).clamp(-8.0, 8.0);
        }
    }
}

struct PolicyOpt {
    w1: Adam,
    b1: Adam,
    w2: Adam,
    b2: Adam,
    w3: Adam,
    b3: Adam,
    log_std: Adam,
}
impl PolicyOpt {
    fn new() -> Self {
        Self {
            w1: Adam::new(INPUTS * HIDDEN),
            b1: Adam::new(HIDDEN),
            w2: Adam::new(HIDDEN * HIDDEN),
            b2: Adam::new(HIDDEN),
            w3: Adam::new(HIDDEN * OUTPUTS),
            b3: Adam::new(OUTPUTS),
            log_std: Adam::new(3),
        }
    }
}
struct CriticOpt {
    w1: Adam,
    b1: Adam,
    w2: Adam,
    b2: Adam,
}
impl CriticOpt {
    fn new() -> Self {
        Self {
            w1: Adam::new(INPUTS * VH),
            b1: Adam::new(VH),
            w2: Adam::new(VH),
            b2: Adam::new(1),
        }
    }
}

fn train_policy(
    policy: &mut Policy,
    critic: &mut Critic,
    batch: &Batch,
    seed: u64,
    opt_p: &mut PolicyOpt,
    opt_v: &mut CriticOpt,
) {
    if batch.obs.is_empty() {
        return;
    }
    let n = batch.obs.len();
    let mut order: Vec<usize> = (0..n).collect();
    let mut rng = Rng::new(seed.wrapping_mul(0x9E37_79B9) ^ 0xABCD_EF01);
    let mut pg = Grads::new();
    let mut cg = CriticGrads::new();

    for _epoch in 0..EPOCHS {
        rng.shuffle(&mut order);
        for chunk in order.chunks(MINIBATCH) {
            pg.zero();
            cg.zero();
            for &idx in chunk {
                let obs = &batch.obs[idx];
                let act = Action {
                    cont: batch.cont[idx],
                    raw: batch.raw[idx],
                    fire: batch.fire[idx],
                    logp: 0.0,
                };
                let adv = batch.adv[idx];

                let mut h = [0.0f32; HIDDEN];
                let mut h2 = [0.0f32; HIDDEN];
                let mut out = [0.0f32; OUTPUTS];
                policy.brain.forward_layers(obs, &mut h, &mut h2, &mut out);
                let logp = policy.log_prob(&out, &act);
                let ratio = (logp - batch.old_logp[idx]).exp().clamp(0.0, 12.0);
                let clipped =
                    (adv > 0.0 && ratio > 1.0 + CLIP) || (adv < 0.0 && ratio < 1.0 - CLIP);
                let dlogp = if clipped { 0.0 } else { -ratio * adv };
                let mut dout = [0.0f32; OUTPUTS];

                for j in 0..3 {
                    let std = policy.log_std[j].exp().max(1e-4);
                    let diff = batch.raw[idx][j] - out[j];
                    dout[j] = dlogp * diff / (std * std);
                    pg.log_std[j] += dlogp * (diff * diff / (std * std) - 1.0) - ENT_COEF;
                }
                if let Some([target_throttle, target_steer]) = batch.dodge_teacher[idx] {
                    // Auxiliary demonstration gradient for urgent threats.
                    // Small enough not to erase the PPO objective; no teacher
                    // code or privileged state is shipped in the game brain.
                    const DODGE_BC: f32 = 0.045;
                    dout[0] += DODGE_BC * 2.0 * (out[0] - target_throttle);
                    dout[1] += DODGE_BC * 2.0 * (out[1] - target_steer);
                }
                let p = sigmoid(FIRE_SCALE * out[3]);
                let fire = if act.fire { 1.0 } else { 0.0 };
                let z = FIRE_SCALE * out[3];
                dout[3] = dlogp * FIRE_SCALE * (fire - p)
                    - ENT_COEF * (FIRE_SCALE * p * (1.0 - p) * (-z));

                backprop_brain(&policy.brain, obs, &h, &h2, &out, &dout, &mut pg);

                let mut vh = [0.0f32; VH];
                let v = critic.forward(obs, &mut vh);
                let dv = (v - batch.ret[idx]) * VALUE_COEF;
                backprop_critic(critic, obs, &vh, dv, &mut cg);
            }

            let scale = 1.0 / chunk.len() as f32;
            let pnorm = pg.norm();
            let pscale = if pnorm > 5.0 { 5.0 / pnorm } else { 1.0 };
            opt_p
                .w1
                .step(&mut policy.brain.w1, &pg.gw1, scale * pscale, POLICY_LR);
            opt_p
                .b1
                .step(&mut policy.brain.b1, &pg.gb1, scale * pscale, POLICY_LR);
            opt_p
                .w2
                .step(&mut policy.brain.w2, &pg.gw2, scale * pscale, POLICY_LR);
            opt_p
                .b2
                .step(&mut policy.brain.b2, &pg.gb2, scale * pscale, POLICY_LR);
            opt_p
                .w3
                .step(&mut policy.brain.w3, &pg.gw3, scale * pscale, POLICY_LR);
            opt_p
                .b3
                .step(&mut policy.brain.b3, &pg.gb3, scale * pscale, POLICY_LR);
            opt_p
                .log_std
                .step(&mut policy.log_std, &pg.log_std, scale * pscale, POLICY_LR);
            for s in policy.log_std.iter_mut() {
                *s = s.clamp(LOG_STD_MIN, LOG_STD_MAX);
            }

            let cnorm = cg.norm();
            let cscale = if cnorm > 10.0 { 10.0 / cnorm } else { 1.0 };
            opt_v
                .w1
                .step(&mut critic.w1, &cg.gw1, scale * cscale, VALUE_LR);
            opt_v
                .b1
                .step(&mut critic.b1, &cg.gb1, scale * cscale, VALUE_LR);
            opt_v
                .w2
                .step(&mut critic.w2, &cg.gw2, scale * cscale, VALUE_LR);
            opt_v.b2.step(
                std::slice::from_mut(&mut critic.b2),
                &[cg.gb2],
                scale * cscale,
                VALUE_LR,
            );
        }
    }
}

fn backprop_brain(
    brain: &Brain,
    x: &[f32; INPUTS],
    h1: &[f32; HIDDEN],
    h2: &[f32; HIDDEN],
    out: &[f32; OUTPUTS],
    dout: &[f32; OUTPUTS],
    g: &mut Grads,
) {
    // Output consumes the mean of both hidden layers; divide the projection
    // gradient by two to match the forward skip path exactly.
    let mut dh2 = [0.0f32; HIDDEN];
    let mut dh1_skip = [0.0f32; HIDDEN];
    for j in 0..OUTPUTS {
        let dz3 = dout[j] * (1.0 - out[j] * out[j]);
        g.gb3[j] += dz3;
        for h in 0..HIDDEN {
            let w = brain.w3[j * HIDDEN + h] * 0.5;
            g.gw3[j * HIDDEN + h] += dz3 * (h1[h] + h2[h]) * 0.5;
            dh2[h] += w * dz3;
            dh1_skip[h] += w * dz3;
        }
    }

    let mut dz2 = [0.0f32; HIDDEN];
    for h in 0..HIDDEN {
        dz2[h] = dh2[h] * (1.0 - h2[h] * h2[h]);
        g.gb2[h] += dz2[h];
        for k in 0..HIDDEN {
            g.gw2[h * HIDDEN + k] += dz2[h] * h1[k];
        }
    }

    for k in 0..HIDDEN {
        let mut through_h2 = 0.0;
        for h in 0..HIDDEN {
            through_h2 += brain.w2[h * HIDDEN + k] * dz2[h];
        }
        let dz1 = (through_h2 + dh1_skip[k]) * (1.0 - h1[k] * h1[k]);
        g.gb1[k] += dz1;
        for i in 0..INPUTS {
            g.gw1[k * INPUTS + i] += dz1 * x[i];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survival_course_is_open_and_has_a_visible_sniper() {
        let world = survival_world(123);
        assert_eq!(world.tanks.len(), 2);
        assert!(world.arena.tiles.iter().all(|t| *t == Tile::Empty));
        let dist = (world.tanks[0].pos - world.tanks[1].pos).len();
        assert!((350.0..700.0).contains(&dist));
        let dir = (world.tanks[1].pos - world.tanks[0].pos).normalized();
        assert!(world.arena.ray(world.tanks[0].pos, dir, dist) >= dist - 1.0);
        assert_eq!(world.tanks[0].shield, 0.0);
        assert_eq!(world.tanks[1].shield, 0.0);
    }

    #[test]
    fn deep_policy_gradients_match_finite_differences() {
        let mut rng = Rng::new(42);
        let brain = Brain::random(&mut rng);
        let x = [0.17; INPUTS];
        let dout = [0.3, -0.2, 0.5, 0.1];
        let mut h1 = [0.0; HIDDEN];
        let mut h2 = [0.0; HIDDEN];
        let mut out = [0.0; OUTPUTS];
        brain.forward_layers(&x, &mut h1, &mut h2, &mut out);
        let mut grads = Grads::new();
        backprop_brain(&brain, &x, &h1, &h2, &out, &dout, &mut grads);

        let loss = |b: &Brain| {
            let mut a = [0.0; HIDDEN];
            let mut c = [0.0; HIDDEN];
            let mut o = [0.0; OUTPUTS];
            b.forward_layers(&x, &mut a, &mut c, &mut o);
            o.iter().zip(dout.iter()).map(|(v, d)| v * d).sum::<f32>()
        };
        let eps = 2.0e-3;
        let checks = [
            (&brain.w1, &grads.gw1, 17),
            (&brain.w2, &grads.gw2, 19 + 31 * HIDDEN),
            (&brain.w3, &grads.gw3, 3 * HIDDEN + 7),
        ];
        for (weights, analytic, index) in checks {
            let mut plus = brain.clone();
            let mut minus = brain.clone();
            // Select the matching parameter vector by pointer-free index.
            if std::ptr::eq(weights.as_ptr(), brain.w1.as_ptr()) {
                plus.w1[index] += eps;
                minus.w1[index] -= eps;
            } else if std::ptr::eq(weights.as_ptr(), brain.w2.as_ptr()) {
                plus.w2[index] += eps;
                minus.w2[index] -= eps;
            } else {
                plus.w3[index] += eps;
                minus.w3[index] -= eps;
            }
            let numeric = (loss(&plus) - loss(&minus)) / (2.0 * eps);
            let diff = (numeric - analytic[index]).abs();
            assert!(
                diff < 2.0e-2,
                "gradient mismatch numeric={numeric} analytic={} diff={diff}",
                analytic[index]
            );
        }
    }
}

fn backprop_critic(
    critic: &Critic,
    x: &[f32; INPUTS],
    hidden: &[f32; VH],
    dv: f32,
    g: &mut CriticGrads,
) {
    g.gb2 += dv;
    for h in 0..VH {
        g.gw2[h] += dv * hidden[h];
        let dz = dv * critic.w2[h] * (1.0 - hidden[h] * hidden[h]);
        g.gb1[h] += dz;
        for i in 0..INPUTS {
            g.gw1[h * INPUTS + i] += dz * x[i];
        }
    }
}

fn dodge_pct(s: &EvalStats) -> f32 {
    if s.threat_steps > 0.0 {
        s.dodge_steps / s.threat_steps * 100.0
    } else {
        0.0
    }
}

fn dodge_probe(world: &World, tank: &Tank) -> (bool, bool) {
    let mut threat = false;
    let mut dodging = false;
    for b in world.bullets.iter() {
        if b.owner == tank.id {
            continue;
        }
        let speed = b.vel.len().max(1.0);
        let dir = b.vel * (1.0 / speed);
        let to_tank = tank.pos - b.pos;
        if b.vel.dot(to_tank.normalized()) <= 20.0 {
            continue;
        }
        let tti = to_tank.dot(dir) / speed;
        if !(0.0..0.85).contains(&tti) {
            continue;
        }
        let lateral = to_tank.dot(dir.perp());
        if lateral.abs() >= 80.0 {
            continue;
        }
        threat = true;
        let sign = if lateral.abs() > 1.0 {
            lateral.signum()
        } else if tank.vel.dot(dir.perp()) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        if tank.vel.dot(dir.perp() * sign) / MAX_SPEED > 0.10 {
            dodging = true;
        }
    }
    (threat, dodging)
}

fn evaluate_vs(
    policies: &[Policy],
    opponents: &[Brain],
    seed: u64,
    maps: usize,
    seconds: f32,
) -> (Vec<f32>, EvalStats) {
    let mut stats = EvalStats::default();
    let mut per_agent = vec![0.0f32; AGENTS];
    let mut obs = [0.0f32; INPUTS];
    let mut oobs = [0.0f32; INPUTS];
    let mut ohidden = [0.0f32; HIDDEN];
    let mut oout = [0.0f32; OUTPUTS];

    for (agent, policy) in policies.iter().enumerate() {
        for m in 0..maps {
            let world_seed = mix64(
                seed ^ (m as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    ^ (agent as u64).wrapping_mul(0x94D0_49BB_1331_11EB),
            );
            let mut world = World::new(world_seed, TANKS, 0, 9999);
            world.round_duration = seconds + 5.0;
            world.round_time = seconds + 5.0;
            let steps = (seconds / TRAIN_DT) as usize;
            for _ in 0..steps {
                if world.tanks[0].alive {
                    world.observe_tank(0, &mut obs);
                    world.tanks[0].control = policy.act_deterministic(&obs);
                } else {
                    world.tanks[0].control = Control::IDLE;
                }
                for idx in 1..TANKS {
                    if !world.tanks[idx].alive {
                        world.tanks[idx].control = Control::IDLE;
                        continue;
                    }
                    if idx <= SCRIPTED_OPPONENTS {
                        world.tanks[idx].control = scripted_control(&world, idx);
                    } else {
                        let brain =
                            &opponents[(idx - 1 - SCRIPTED_OPPONENTS).min(opponents.len() - 1)];
                        world.observe_tank(idx, &mut oobs);
                        brain.forward(&oobs, &mut ohidden, &mut oout);
                        world.tanks[idx].control = Control::from_outputs(&oout);
                    }
                }
                world.step_control();
                if world.tanks[0].alive {
                    let mut best = f32::MAX;
                    for (j, o) in world.tanks.iter().enumerate() {
                        if j == 0 || !o.alive {
                            continue;
                        }
                        best = best.min((o.pos - world.tanks[0].pos).len());
                    }
                    if best < f32::MAX {
                        stats.distance_sum += best;
                        stats.distance_n += 1.0;
                    }
                    let (threat, dodging) = dodge_probe(&world, &world.tanks[0]);
                    if threat {
                        stats.threat_steps += 1.0;
                        if dodging {
                            stats.dodge_steps += 1.0;
                        }
                    }
                }
            }
            let t = &world.tanks[0];
            let sc = 14.0 * t.kills as f32 + 0.12 * t.dmg_dealt
                - 6.0 * t.deaths as f32
                - 0.030 * t.dmg_taken
                + 0.3 * t.hits as f32
                - 0.01 * t.shots as f32;
            per_agent[agent] += sc;
            stats.kills += t.kills as f32;
            stats.deaths += t.deaths as f32;
            stats.shots += t.shots as f32;
            stats.hits += t.hits as f32;
            stats.dmg_dealt += t.dmg_dealt;
            stats.dmg_taken += t.dmg_taken;
            stats.evades += t.evades as f32;
            stats.games += 1.0;
        }
    }
    for v in per_agent.iter_mut() {
        *v /= maps as f32;
    }
    (per_agent, stats)
}

fn save_pack(policies: &[Policy], fitness: &[f32], iterations: u32, score: f32, path: &Path) {
    let mut order: Vec<usize> = (0..policies.len()).collect();
    order.sort_by(|a, b| {
        fitness[*b]
            .partial_cmp(&fitness[*a])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let pack = BrainPack {
        meta: BrainMeta {
            version: 2,
            generations: iterations,
            population: policies.len(),
            params: tanksim::PARAMS,
            inputs: INPUTS,
            hidden: HIDDEN,
            outputs: OUTPUTS,
            note: format!(
                "League PPO self-play, {iterations} iterations, 8 independent policies, behavior-clone warm start, shaped evasion/distance rewards. Mean eval score {score:.1}."
            ),
        },
        fitness: order.iter().map(|i| fitness[*i]).collect(),
        brains: order.iter().map(|i| policies[*i].brain.clone()).collect(),
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(path, serde_json::to_string(&pack).unwrap()).expect("write weights");
}

fn write_report(
    path: &Path,
    iter: u32,
    best_iter: u32,
    best_score: f32,
    history: &[serde_json::Value],
    planned_iters: u32,
    league_size: usize,
) {
    let _ = fs::write(
        path,
        serde_json::to_string_pretty(&serde_json::json!({
            "algorithm": "league PPO self-play with behavior-clone warm start",
            "iterations_done": iter,
            "planned_iterations": planned_iters,
            "best_iteration": best_iter,
            "best_score": best_score,
            "obs": INPUTS,
            "hidden": HIDDEN,
            "agents": AGENTS,
            "league_size": league_size,
            "history": history,
        }))
        .unwrap(),
    );
}

fn behavior_clone(rng: &mut Rng) -> Brain {
    let mut data: Vec<([f32; INPUTS], [f32; OUTPUTS])> = Vec::with_capacity(120_000);
    let mut obs = [0.0f32; INPUTS];
    for m in 0..8u64 {
        let seed = mix64(0xBC_2025 ^ m.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut world = World::new(seed, 10, 0, 9999);
        world.round_duration = 1_000.0;
        world.round_time = 1_000.0;
        for _ in 0..(45.0 / TRAIN_DT) as usize {
            for i in 0..world.tanks.len() {
                if world.tanks[i].alive {
                    world.observe_tank(i, &mut obs);
                    let c = scripted_control(&world, i);
                    data.push((
                        obs,
                        [
                            c.throttle,
                            c.steer,
                            c.turret,
                            if c.fire { 0.9 } else { -0.9 },
                        ],
                    ));
                }
                world.tanks[i].control = scripted_control(&world, i);
            }
            world.step_control();
            world.clear_events();
        }
    }

    let mut brain = Brain::random(rng);
    let (mse0, _) = clone_metrics(&brain, &data);
    let mut pg = Grads::new();
    let mut opt = PolicyOpt::new();
    let mut order: Vec<usize> = (0..data.len()).collect();
    for _epoch in 0..40 {
        rng.shuffle(&mut order);
        for chunk in order.chunks(64) {
            pg.zero();
            for &idx in chunk {
                let (x, target) = &data[idx];
                let mut h = [0.0f32; HIDDEN];
                let mut h2 = [0.0f32; HIDDEN];
                let mut out = [0.0f32; OUTPUTS];
                brain.forward_layers(x, &mut h, &mut h2, &mut out);
                let mut dout = [0.0f32; OUTPUTS];
                for j in 0..OUTPUTS {
                    dout[j] = (out[j] - target[j]) * 2.0 / OUTPUTS as f32;
                }
                backprop_brain(&brain, x, &h, &h2, &out, &dout, &mut pg);
            }
            let scale = 1.0 / chunk.len() as f32;
            opt.w1.step(&mut brain.w1, &pg.gw1, scale, 3e-3);
            opt.b1.step(&mut brain.b1, &pg.gb1, scale, 3e-3);
            opt.w2.step(&mut brain.w2, &pg.gw2, scale, 3e-3);
            opt.b2.step(&mut brain.b2, &pg.gb2, scale, 3e-3);
            opt.w3.step(&mut brain.w3, &pg.gw3, scale, 3e-3);
            opt.b3.step(&mut brain.b3, &pg.gb3, scale, 3e-3);
        }
    }
    let (mse1, fire_acc) = clone_metrics(&brain, &data);
    println!(
        "behavior clone: mse {:.4} -> {:.4} | fire agreement {:.1}% | samples {}",
        mse0,
        mse1,
        fire_acc * 100.0,
        data.len()
    );
    brain
}

fn clone_metrics(brain: &Brain, data: &[([f32; INPUTS], [f32; OUTPUTS])]) -> (f32, f32) {
    let mut hidden = [0.0f32; HIDDEN];
    let mut out = [0.0f32; OUTPUTS];
    let mut se = 0.0f32;
    let mut count = 0usize;
    let mut fire_ok = 0usize;
    let step = (data.len() / 4096).max(1);
    for (k, (x, target)) in data.iter().enumerate() {
        if k % step != 0 {
            continue;
        }
        brain.forward(x, &mut hidden, &mut out);
        for j in 0..OUTPUTS {
            let d = out[j] - target[j];
            se += d * d;
        }
        if (target[3] > 0.0) == (out[3] > 0.35) {
            fire_ok += 1;
        }
        count += 1;
    }
    if count == 0 {
        return (0.0, 0.0);
    }
    (se / (count * OUTPUTS) as f32, fire_ok as f32 / count as f32)
}

#[inline]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// Diagnostic: measure the tactical scripted teacher itself.
pub fn teacher_eval(seed: u64) {
    let mut kills = 0.0f32;
    let mut deaths = 0.0f32;
    let mut dmg = 0.0f32;
    let mut shots = 0.0f32;
    let mut hits = 0.0f32;
    let mut threat = 0.0f32;
    let mut dodge = 0.0f32;
    let mut dist = 0.0f32;
    let mut dist_n = 0.0f32;
    let mut evades = 0.0f32;
    for m in 0..3u64 {
        let ws = mix64(seed ^ m.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut world = World::new(ws, TANKS, 0, 9999);
        world.round_duration = 1_000.0;
        world.round_time = 1_000.0;
        for _ in 0..(45.0 / TRAIN_DT) as usize {
            for i in 0..TANKS {
                world.tanks[i].control = scripted_control(&world, i);
            }
            world.step_control();
            for i in 0..TANKS {
                if !world.tanks[i].alive {
                    continue;
                }
                let (th, dg) = dodge_probe(&world, &world.tanks[i]);
                if th {
                    threat += 1.0;
                    if dg {
                        dodge += 1.0;
                    }
                }
                let mut best = f32::MAX;
                for (j, o) in world.tanks.iter().enumerate() {
                    if j == i || !o.alive {
                        continue;
                    }
                    best = best.min((o.pos - world.tanks[i].pos).len());
                }
                if best < f32::MAX {
                    dist += best;
                    dist_n += 1.0;
                }
            }
        }
        for t in world.tanks.iter() {
            kills += t.kills as f32;
            deaths += t.deaths as f32;
            dmg += t.dmg_dealt;
            shots += t.shots as f32;
            hits += t.hits as f32;
            evades += t.evades as f32;
        }
    }
    let games = 3.0 * TANKS as f32;
    println!(
        "teacher: k {:.1} d {:.1} dmg {:.0} acc {:.0}% dist {:.0} dodge {:.0}% ev {:.1}",
        kills / games,
        deaths / games,
        dmg / games,
        if shots > 0.0 {
            hits / shots * 100.0
        } else {
            0.0
        },
        dist / dist_n.max(1.0),
        if threat > 0.0 {
            dodge / threat * 100.0
        } else {
            0.0
        },
        evades / games
    );
}
