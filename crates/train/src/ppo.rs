//! Continuous league PPO trainer for the tank arena.
//!
//! Each of the eight tanks owns an independent policy network. Every iteration
//! trains one focal tank against a frozen lineup drawn from a league of past
//! snapshots and the tactical scripted sparring partner. This keeps the
//! learning signal stable (opponents do not move under the policy's feet)
//! while still producing eight distinct, self-play-trained brains.
//!
//! Training is resumable: `--init assets/weights.json` continues a checkpoint.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tanksim::nn::{gauss, Brain, BrainMeta, BrainPack, HIDDEN, INPUTS, OUTPUTS};
use tanksim::*;
use tanksim::{enemy_sight, Sight, Tile};

pub const AGENTS: usize = 8;
const SCRIPTED_OPPONENTS: usize = 2;
const TANKS: usize = AGENTS + SCRIPTED_OPPONENTS;
const LEAGUE_OPPONENTS: usize = TANKS - 1 - SCRIPTED_OPPONENTS;
const FIRE_SCALE: f32 = 3.0;
const SKILL_SCALE: f32 = 2.0;
const SKILL_HEADS: usize = OUTPUTS - 4;
const VH: usize = 48;
const GAMMA: f32 = 0.992;
const LAMBDA: f32 = 0.95;
const CLIP: f32 = 0.15;
const ENT_COEF: f32 = 0.0012;
const VALUE_COEF: f32 = 0.5;
const POLICY_LR: f32 = 3.0e-4;
const VALUE_LR: f32 = 1.2e-3;
const EPOCHS: usize = 3;
const MINIBATCH: usize = 256;
const LOG_STD_MIN: f32 = -2.5;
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
    /// Skill trigger decisions sampled from the five skill heads.
    skills: [bool; SKILL_HEADS],
    logp: f32,
}

#[derive(Clone)]
struct Step {
    obs: [f32; INPUTS],
    act: Action,
    value: f32,
    reward: f32,
    done: bool,
}

#[derive(Clone, Copy)]
struct Snap {
    kills: u32,
    deaths: u32,
    dmg_dealt: f32,
    dmg_taken: f32,
    shots: u32,
    hits: u32,
    hp: f32,
    skill_uses: [u32; 5],
    alive: bool,
}

struct Batch {
    obs: Vec<[f32; INPUTS]>,
    cont: Vec<[f32; 3]>,
    raw: Vec<[f32; 3]>,
    fire: Vec<bool>,
    skills: Vec<[bool; SKILL_HEADS]>,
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
    skill_uses: [f32; 5],
}

pub struct Config {
    pub iters: u32,
    pub steps_per_iter: usize,
    pub eval_every: u32,
    pub seed: u64,
    pub pretrain: bool,
    pub init: Option<PathBuf>,
    /// Warden mode: existing warden model to continue from (else the
    /// transfer start from brawler brain 0 is used).
    pub warden_init: Option<PathBuf>,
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
            log_std: [-1.2; 3],
        }
    }

    fn from_brain(brain: Brain) -> Self {
        Self {
            brain,
            log_std: [-1.2; 3],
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
        for k in 0..SKILL_HEADS {
            let ps = sigmoid(SKILL_SCALE * out[4 + k]).clamp(1e-4, 1.0 - 1e-4);
            act.skills[k] = rng.next_f32() < ps;
            logp += if act.skills[k] { ps.ln() } else { (1.0 - ps).ln() };
        }
        act.logp = logp;
        act
    }

    fn log_prob(&self, obs: &[f32; INPUTS], act: &Action) -> f32 {
        let mut hidden = [0.0f32; HIDDEN];
        let mut out = [0.0f32; OUTPUTS];
        self.brain.forward(obs, &mut hidden, &mut out);
        let mut logp = 0.0f32;
        for j in 0..3 {
            let std = self.log_std[j].exp().max(1e-4);
            let d = (act.raw[j] - out[j]) / std;
            let a = act.cont[j];
            logp += -0.5 * d * d - self.log_std[j] - 0.918_938_5 - (1.0 - a * a).max(1e-6).ln();
        }
        let p = sigmoid(FIRE_SCALE * out[3]).clamp(1e-6, 1.0 - 1e-6);
        logp += if act.fire { p.ln() } else { (1.0 - p).ln() };
        for k in 0..SKILL_HEADS {
            let ps = sigmoid(SKILL_SCALE * out[4 + k]).clamp(1e-6, 1.0 - 1e-6);
            logp += if act.skills[k] { ps.ln() } else { (1.0 - ps).ln() };
        }
        logp
    }

    fn act_deterministic(&self, obs: &[f32; INPUTS]) -> Control {
        let mut hidden = [0.0f32; HIDDEN];
        let mut out = [0.0f32; OUTPUTS];
        self.brain.forward(obs, &mut hidden, &mut out);
        Control::from_outputs(&out)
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
    // Adam state persists across iterations instead of being rebuilt every
    // call (momentum and variance estimates survive between updates).
    let mut opts_p: Vec<PolicyOpt> = (0..AGENTS).map(|_| PolicyOpt::new()).collect();
    let mut opts_v: Vec<CriticOpt> = (0..AGENTS).map(|_| CriticOpt::new()).collect();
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
            "initial score {:.1} | k {:.1} d {:.1} dmg {:.0} dist {:.0} dodge {:.0}% ev {:.1} sk {:.1}/{:.1}/{:.1}/{:.1}/{:.1}",
            score,
            stats.kills / games,
            stats.deaths / games,
            stats.dmg_dealt / games,
            stats.distance_sum / stats.distance_n.max(1.0),
            dodge_pct(&stats),
            stats.evades / games,
            stats.skill_uses[0] / games,
            stats.skill_uses[1] / games,
            stats.skill_uses[2] / games,
            stats.skill_uses[3] / games,
            stats.skill_uses[4] / games
        );
    }

    let started = Instant::now();
    let steps_per_agent = (cfg.steps_per_iter / AGENTS).max(128);

    for iter in 1..=cfg.iters {
        let t0 = Instant::now();
        if iter % 50 == 0 {
            for p in policies.iter_mut() {
                for s in p.log_std.iter_mut() {
                    *s = (*s - 0.025).max(LOG_STD_MIN);
                }
            }
        }

        let mut batches: Vec<Vec<Step>> = (0..AGENTS).map(|_| Vec::new()).collect();
        for i in 0..AGENTS {
            let lineup = sample_lineup(&league, &mut rng);
            let seed = mix64(
                cfg.seed
                    ^ (iter as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    ^ (i as u64).wrapping_mul(0xD1B5_4A32_1F3B_5C7D),
            );
            collect_focal(
                &policies[i],
                &critics[i],
                &mut batches[i],
                &mut rng,
                &lineup,
                seed,
                steps_per_agent,
            );
        }
        for i in 0..AGENTS {
            let batch = build_batch(&batches[i]);
            train_policy(
                &mut policies[i],
                &mut critics[i],
                &mut opts_p[i],
                &mut opts_v[i],
                &batch,
                iter as u64 + i as u64,
            );
        }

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
                "iter {:>4}/{} | score {:>8.1} | k {:>4.1} d {:>4.1} dmg {:>6.0} taken {:>5.0} acc {:.0}% dist {:.0} dodge {:.0}% ev {:.1} sk {:.1}/{:.1}/{:.1}/{:.1}/{:.1} | {:.1}s",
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
                stats.skill_uses[0] / games,
                stats.skill_uses[1] / games,
                stats.skill_uses[2] / games,
                stats.skill_uses[3] / games,
                stats.skill_uses[4] / games,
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

fn collect_focal(
    policy: &Policy,
    critic: &Critic,
    batch: &mut Vec<Step>,
    rng: &mut Rng,
    opponents: &[Brain],
    seed: u64,
    steps: usize,
) {
    let mut world = World::new(seed, TANKS, 0, 9999);
    world.round_duration = 1_000.0;
    world.round_time = 1_000.0;
    let mut obs = [0.0f32; INPUTS];
    let mut oobs = [0.0f32; INPUTS];
    let mut ohidden = [0.0f32; HIDDEN];
    let mut oout = [0.0f32; OUTPUTS];
    let mut vhidden = [0.0f32; VH];

    for _step in 0..steps {
        let focal = &world.tanks[0];
        let before = Snap {
            kills: focal.kills,
            deaths: focal.deaths,
            dmg_dealt: focal.dmg_dealt,
            dmg_taken: focal.dmg_taken,
            shots: focal.shots,
            hits: focal.hits,
            hp: focal.hp,
            skill_uses: focal.skill_uses,
            alive: focal.alive,
        };
        let mut act = Action::default();
        let mut value = 0.0f32;
        if focal.alive {
            world.observe_tank(0, &mut obs);
            act = policy.sample(&obs, rng);
            value = critic.forward(&obs, &mut vhidden);
            world.tanks[0].control = Control {
                throttle: act.cont[0],
                steer: act.cont[1],
                turret: act.cont[2],
                fire: act.fire,
                skills: act.skills,
            };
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
                let brain = &opponents[(idx - 1 - SCRIPTED_OPPONENTS).min(opponents.len() - 1)];
                world.observe_tank(idx, &mut oobs);
                brain.forward(&oobs, &mut ohidden, &mut oout);
                world.tanks[idx].control = Control::from_outputs(&oout);
            }
        }

        world.step(TRAIN_DT);
        if before.alive {
            let after = &world.tanks[0];
            let died = after.deaths > before.deaths;
            let mut reward = 0.0025;
            let dmg_dealt = after.dmg_dealt - before.dmg_dealt;
            let hits = after.hits - before.hits;
            reward += 0.060 * dmg_dealt;
            reward -= 0.030 * (after.dmg_taken - before.dmg_taken);
            reward += 14.0 * (after.kills - before.kills) as f32;
            reward += 0.35 * hits as f32;
            reward -= 0.006 * (after.shots - before.shots) as f32;
            // --- tactical bonuses (v4) ------------------------------------
            // Flank strike: damage landed on a target whose turret is not
            // pointed back at us is worth extra (attack the unprepared).
            if dmg_dealt > 0.0 || hits > 0 {
                if let Some((_, eid)) = nearest_visible(&world, after) {
                    let enemy = &world.tanks[eid];
                    let aim_on_us =
                        wrap_pi((after.pos - enemy.pos).angle() - enemy.turret_ang).abs();
                    if aim_on_us > 1.05 {
                        reward += 0.012 * dmg_dealt;
                    }
                }
                // Ambush: scoring hits from inside tall grass.
                if matches!(
                    world
                        .arena
                        .get((after.pos.x / 32.0) as i32, (after.pos.y / 32.0) as i32),
                    Tile::Grass,
                ) {
                    reward += 0.10 * hits as f32;
                }
                // Counter-battery: hitting back while our damage-direction
                // memory is still hot (recently shot by someone).
                if after.hit_t > 0.0 {
                    reward += 0.12 * hits as f32;
                }
            }
            if died {
                reward -= 6.0;
            } else {
                reward += shaping(&world, after, 0);
                let ev = world
                    .events
                    .iter()
                    .filter(|e| matches!(e, Event::Evade { tank: 0, .. }))
                    .count();
                reward += 0.2 * ev as f32;

                // --- neural skill shaping ---
                // Repair: credit actual healing (it only heals, never overheals).
                let heal = (after.hp - before.hp).max(0.0);
                reward += 0.05 * heal;
                // Energy shield: credit damage actually soaked this step.
                let dmg_in = (after.dmg_taken - before.dmg_taken).max(0.0);
                if after.skill_t[1] > 0.0 && dmg_in > 0.0 {
                    reward += 0.04 * dmg_in;
                }
                // Dash while a shell is about to land: bonus per threat step.
                let (threat, _dodging) = dodge_probe(&world, after);
                if after.skill_t[0] > 0.0 && threat {
                    reward += 0.02;
                }
                // One-time activation shaping.
                for k in 0..5 {
                    if after.skill_uses[k] > before.skill_uses[k] {
                        // Mild cost so skills are spent, not ritual-spammed.
                        reward -= 0.02;
                        match k {
                            2 => {
                                // Repair at high health is a waste, when hurt it is smart.
                                if before.hp < 90.0 {
                                    reward += 0.05;
                                } else {
                                    reward -= 0.03;
                                }
                            }
                            3 => {
                                // Smoke popped under an inbound threat.
                                if threat {
                                    reward += 0.05;
                                }
                            }
                            4 => {
                                // EMP: credit how many enemies actually got frozen.
                                let n = world
                                    .tanks
                                    .iter()
                                    .filter(|t| t.id != 0 && t.alive && t.emp_t > 0.0)
                                    .count();
                                reward += 0.06 * n as f32;
                            }
                            _ => {}
                        }
                    }
                }
                // Concealment discipline: sitting in tall grass while an
                // enemy is watching but *not* aiming at us earns a trickle.
                // (Small enough that it cannot beat actually fighting.)
                if matches!(
                    world.arena.get((after.pos.x / 32.0) as i32, (after.pos.y / 32.0) as i32),
                    Tile::Grass,
                ) {
                    if let Some((_, eid)) = nearest_visible(&world, after) {
                        let enemy = &world.tanks[eid];
                        let aim_on_us =
                            wrap_pi((after.pos - enemy.pos).angle() - enemy.turret_ang).abs();
                        if aim_on_us > 0.6 {
                            reward += 0.0008;
                        }
                    }
                }
            }
            batch.push(Step {
                obs,
                act,
                value,
                reward,
                done: died,
            });
        }
        world.clear_events();
    }
    if let Some(last) = batch.last_mut() {
        last.done = true;
    }
}

/// Nearest enemy the focal tank can currently see (any sight level).
fn nearest_visible(world: &World, tank: &Tank) -> Option<(f32, usize)> {
    let mut best: Option<(f32, usize)> = None;
    for (j, other) in world.tanks.iter().enumerate() {
        if j == tank.id || !other.alive {
            continue;
        }
        if enemy_sight(
            &world.arena,
            &world.smokes,
            world.tuning.smoke_radius,
            tank,
            other,
        ) == Sight::Blind
        {
            continue;
        }
        let d = (other.pos - tank.pos).len();
        if best.map(|(bd, _)| d < bd).unwrap_or(true) {
            best = Some((d, j));
        }
    }
    best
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
        if !(0.0..0.7).contains(&tti) {
            continue;
        }
        let lateral = to_tank.dot(dir.perp());
        let miss = lateral.abs();
        if miss < 70.0 {
            let urgency = (1.0 - miss / 70.0) * (1.0 - tti / 0.7);
            r -= 0.006 * urgency;
            let sign = if lateral.abs() > 1.0 {
                lateral.signum()
            } else if tank.vel.dot(dir.perp()) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let escape = dir.perp() * sign;
            r += 0.010 * (tank.vel.dot(escape) / MAX_SPEED).clamp(0.0, 1.0) * urgency;
        }
    }
    r
}

fn build_batch(steps: &[Step]) -> Batch {
    let mut b = Batch {
        obs: Vec::with_capacity(steps.len()),
        cont: Vec::with_capacity(steps.len()),
        raw: Vec::with_capacity(steps.len()),
        fire: Vec::with_capacity(steps.len()),
        skills: Vec::with_capacity(steps.len()),
        old_logp: Vec::with_capacity(steps.len()),
        adv: vec![0.0; steps.len()],
        ret: vec![0.0; steps.len()],
    };
    for s in steps {
        b.obs.push(s.obs);
        b.cont.push(s.act.cont);
        b.raw.push(s.act.raw);
        b.fire.push(s.act.fire);
        b.skills.push(s.act.skills);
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
    log_std: [f32; 3],
}

impl Grads {
    fn new() -> Self {
        Self {
            gw1: vec![0.0; INPUTS * HIDDEN],
            gb1: vec![0.0; HIDDEN],
            gw2: vec![0.0; HIDDEN * OUTPUTS],
            gb2: vec![0.0; OUTPUTS],
            log_std: [0.0; 3],
        }
    }
    fn zero(&mut self) {
        self.gw1.iter_mut().for_each(|v| *v = 0.0);
        self.gb1.iter_mut().for_each(|v| *v = 0.0);
        self.gw2.iter_mut().for_each(|v| *v = 0.0);
        self.gb2.iter_mut().for_each(|v| *v = 0.0);
        self.log_std = [0.0; 3];
    }
    fn norm(&self) -> f32 {
        self.gw1
            .iter()
            .chain(self.gb1.iter())
            .chain(self.gw2.iter())
            .chain(self.gb2.iter())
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
    log_std: Adam,
}
impl PolicyOpt {
    fn new() -> Self {
        Self {
            w1: Adam::new(INPUTS * HIDDEN),
            b1: Adam::new(HIDDEN),
            w2: Adam::new(HIDDEN * OUTPUTS),
            b2: Adam::new(OUTPUTS),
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
    opt_p: &mut PolicyOpt,
    opt_v: &mut CriticOpt,
    batch: &Batch,
    seed: u64,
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
                    skills: batch.skills[idx],
                    logp: 0.0,
                };
                let adv = batch.adv[idx];

                let mut h = [0.0f32; HIDDEN];
                let mut out = [0.0f32; OUTPUTS];
                policy.brain.forward(obs, &mut h, &mut out);
                let logp = policy.log_prob(obs, &act);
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
                let p = sigmoid(FIRE_SCALE * out[3]);
                let fire = if act.fire { 1.0 } else { 0.0 };
                let z = FIRE_SCALE * out[3];
                dout[3] = dlogp * FIRE_SCALE * (fire - p)
                    - ENT_COEF * (FIRE_SCALE * p * (1.0 - p) * (-z));
                for k in 0..SKILL_HEADS {
                    let ps = sigmoid(SKILL_SCALE * out[4 + k]);
                    let used = if act.skills[k] { 1.0 } else { 0.0 };
                    let zk = SKILL_SCALE * out[4 + k];
                    dout[4 + k] = dlogp * SKILL_SCALE * (used - ps)
                        - ENT_COEF * (SKILL_SCALE * ps * (1.0 - ps) * (-zk));
                }

                backprop_brain(&policy.brain, obs, &h, &out, &dout, &mut pg);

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
    hidden: &[f32; HIDDEN],
    out: &[f32; OUTPUTS],
    dout: &[f32; OUTPUTS],
    g: &mut Grads,
) {
    let mut dz2 = [0.0f32; OUTPUTS];
    for j in 0..OUTPUTS {
        dz2[j] = dout[j] * (1.0 - out[j] * out[j]);
        g.gb2[j] += dz2[j];
        for h in 0..HIDDEN {
            g.gw2[j * HIDDEN + h] += dz2[j] * hidden[h];
        }
    }
    for h in 0..HIDDEN {
        let mut acc = 0.0;
        for j in 0..OUTPUTS {
            acc += brain.w2[j * HIDDEN + h] * dz2[j];
        }
        let dz1 = acc * (1.0 - hidden[h] * hidden[h]);
        g.gb1[h] += dz1;
        for i in 0..INPUTS {
            g.gw1[h * INPUTS + i] += dz1 * x[i];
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
                world.step(TRAIN_DT);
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
            for k in 0..5 {
                stats.skill_uses[k] += t.skill_uses[k] as f32;
            }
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
            version: 4,
            generations: iterations,
            population: policies.len(),
            params: tanksim::PARAMS,
            inputs: INPUTS,
            hidden: HIDDEN,
            outputs: OUTPUTS,
            note: format!(
                "League PPO v3: tiered cone vision (70/140 deg, occlusion), 5 neural skills (dash/shield/repair/smoke/EMP), rebalanced TTK. {iterations} iterations, 8 independent policies, behavior-clone warm start, shaped evasion/skill rewards. Mean eval score {score:.1}."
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
                    // Skill heads are imitated as "off": the scripted teacher
                    // never uses them, so PPO discovers skill usage on its own.
                    data.push((
                        obs,
                        [
                            c.throttle,
                            c.steer,
                            c.turret,
                            if c.fire { 0.9 } else { -0.9 },
                            -0.9,
                            -0.9,
                            -0.9,
                            -0.9,
                            -0.9,
                        ],
                    ));
                }
                world.tanks[i].control = scripted_control(&world, i);
            }
            world.step(TRAIN_DT);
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
                let mut out = [0.0f32; OUTPUTS];
                brain.forward(x, &mut h, &mut out);
                let mut dout = [0.0f32; OUTPUTS];
                for j in 0..OUTPUTS {
                    dout[j] = (out[j] - target[j]) * 2.0 / OUTPUTS as f32;
                }
                backprop_brain(&brain, x, &h, &out, &dout, &mut pg);
            }
            let scale = 1.0 / chunk.len() as f32;
            opt.w1.step(&mut brain.w1, &pg.gw1, scale, 3e-3);
            opt.b1.step(&mut brain.b1, &pg.gb1, scale, 3e-3);
            opt.w2.step(&mut brain.w2, &pg.gw2, scale, 3e-3);
            opt.b2.step(&mut brain.b2, &pg.gb2, scale, 3e-3);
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
            world.step(TRAIN_DT);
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

// ---------------------------------------------------------------------------
// Warden (order-keeper) training.
//
// One policy network learns to POLICE a frozen brawler lineup: stay mobile,
// shadow the current kill leader, suppress with rapid low-damage shells and
// a long-freeze EMP, and keep the brawler kill-spread flat - without
// harvesting the weak. The network shape is identical to the brawler brains
// (94 -> 144 -> 9), so the exported model is hot-swappable in the browser
// with any other Brain pack and runs in microseconds per decision.
// ---------------------------------------------------------------------------

/// Length of one training episode (seconds of simulated policing).
const WARDEN_EPISODE_SECONDS: f32 = 36.0;

#[derive(Default, Clone)]
struct WardenEval {
    leader_kills: f32,
    other_kills: f32,
    deaths: f32,
    dmg: f32,
    emp: f32,
    alive_steps: f32,
    games: f32,
}

pub fn train_warden(cfg: &Config) {
    println!("=== NEURAL TANK ARENA :: WARDEN ORDER-KEEPER PPO ===");
    // Frozen brawler lineup: the shipped league checkpoint.
    let brawl_path = cfg
        .init
        .clone()
        .unwrap_or_else(|| PathBuf::from("assets/weights.json"));
    let brawlers: Vec<Brain> = fs::read_to_string(&brawl_path)
        .ok()
        .and_then(|t| serde_json::from_str::<BrainPack>(&t).ok())
        .map(|p| p.brains)
        .unwrap_or_default();
    assert!(
        brawlers.len() >= 8 && brawlers[0].is_valid(),
        "warden training needs 8 valid brawler brains in {} (pass --init assets/weights.json)",
        brawl_path.display()
    );
    println!(
        "frozen lineup: {} brawler brains from {}",
        brawlers.len(),
        brawl_path.display()
    );
    println!(
        "obs {} | hidden {} | outputs {} | iters {} | steps/iter {}",
        INPUTS,
        HIDDEN,
        OUTPUTS,
        cfg.iters,
        cfg.steps_per_iter
    );

    let mut rng = Rng::new(cfg.seed ^ 0xABD0_9ACE);
    // Start point: an existing warden model when given (--winit), else a
    // transfer start from a brawler brain (a brawler already knows how to
    // drive, aim and dodge; PPO repurposes those skills for policing).
    let mut policy = if let Some(path) = &cfg.warden_init {
        let pack: BrainPack = fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .expect("--winit must be a valid warden BrainPack JSON");
        assert!(
            pack.brains[0].is_valid(),
            "--winit model shape mismatch: {} -> {} -> {}",
            pack.meta.inputs,
            pack.meta.hidden,
            pack.meta.outputs
        );
        println!("resumed warden model from {} (iter {})", path.display(), pack.meta.generations);
        Policy::from_brain(pack.brains[0].clone())
    } else {
        Policy::from_brain(brawlers[0].clone())
    };
    policy.log_std = [-1.4; 3];
    let mut critic = Critic::new(&mut rng);
    let mut opt_p = PolicyOpt::new();
    let mut opt_v = CriticOpt::new();

    let mut best_score = f32::MIN;
    let mut best_iter = 0u32;
    let mut history = Vec::new();
    let started = Instant::now();

    for iter in 1..=cfg.iters {
        let t0 = Instant::now();
        if iter % 50 == 0 {
            for s in policy.log_std.iter_mut() {
                *s = (*s - 0.025).max(LOG_STD_MIN);
            }
        }
        let mut batch: Vec<Step> = Vec::with_capacity(cfg.steps_per_iter);
        let mut seed = mix64(cfg.seed ^ (iter as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        while batch.len() < cfg.steps_per_iter {
            seed = mix64(seed ^ 0xD1B5_4A32_1F3B_5C7D);
            collect_warden(&policy, &critic, &mut batch, &mut rng, &brawlers, seed);
        }
        let b = build_batch(&batch);
        train_policy(&mut policy, &mut critic, &mut opt_p, &mut opt_v, &b, iter as u64);

        if iter % cfg.eval_every == 0 || iter == cfg.iters {
            let (score, st) = eval_warden(&policy, &brawlers, cfg.seed ^ 0x5EED ^ (iter as u64));
            println!(
                "iter {:>4}/{} | score {:>7.1} | leader-kills {:>4.1} other {:>4.1} | down {:>4.1} | dmg {:>6.0} | emp {:>4.1} | uptime {:>3.0}% | {:.1}s",
                iter,
                cfg.iters,
                score,
                st.leader_kills / st.games.max(1.0),
                st.other_kills / st.games.max(1.0),
                st.deaths / st.games.max(1.0),
                st.dmg / st.games.max(1.0),
                st.emp / st.games.max(1.0),
                st.alive_steps / ((45.0 / TRAIN_DT) * st.games.max(1.0)) * 100.0,
                t0.elapsed().as_secs_f32()
            );
            history.push(serde_json::json!({
                "iteration": iter,
                "score": score,
                "leader_kills": st.leader_kills / st.games.max(1.0),
                "other_kills": st.other_kills / st.games.max(1.0),
                "deaths": st.deaths / st.games.max(1.0),
                "damage": st.dmg / st.games.max(1.0),
            }));
            if score > best_score {
                best_score = score;
                best_iter = iter;
                save_warden_pack(&policy.brain, score, iter, &cfg.weights_path);
                println!("    new best warden -> {}", cfg.weights_path.display());
            }
            write_warden_report(
                &cfg.report_path,
                iter,
                best_iter,
                best_score,
                &history,
                cfg.iters,
            );
        }
    }
    println!(
        "warden done in {:.1}s | best score {:.1} @ iter {} | model {}",
        started.elapsed().as_secs_f32(),
        best_score,
        best_iter,
        cfg.weights_path.display()
    );
}

fn collect_warden(
    policy: &Policy,
    critic: &Critic,
    batch: &mut Vec<Step>,
    rng: &mut Rng,
    brawlers: &[Brain],
    seed: u64,
) {
    let mut world = World::new(seed, 8, 0, 9999);
    world.round_duration = 1_000_000.0;
    world.round_time = 1_000_000.0;
    let wi = world.spawn_warden();
    let mut obs = [0.0f32; INPUTS];
    let mut oobs = [0.0f32; INPUTS];
    let mut ohidden = [0.0f32; HIDDEN];
    let mut oout = [0.0f32; OUTPUTS];
    let mut vhidden = [0.0f32; VH];
    let steps = (WARDEN_EPISODE_SECONDS / TRAIN_DT) as usize;

    for _step in 0..steps {
        let before = Snap {
            kills: world.tanks[wi].kills,
            deaths: world.tanks[wi].deaths,
            dmg_dealt: world.tanks[wi].dmg_dealt,
            dmg_taken: world.tanks[wi].dmg_taken,
            shots: world.tanks[wi].shots,
            hits: world.tanks[wi].hits,
            hp: world.tanks[wi].hp,
            skill_uses: world.tanks[wi].skill_uses,
            alive: world.tanks[wi].alive,
        };
        let mut act = Action::default();
        let mut value = 0.0f32;
        if world.tanks[wi].alive {
            world.observe_tank(wi, &mut obs);
            act = policy.sample(&obs, rng);
            value = critic.forward(&obs, &mut vhidden);
            world.tanks[wi].control = Control {
                throttle: act.cont[0],
                steer: act.cont[1],
                turret: act.cont[2],
                fire: act.fire,
                skills: act.skills,
            };
        } else {
            world.tanks[wi].control = Control::IDLE;
        }
        // The frozen brawler lineup plays its own free-for-all.
        for idx in 0..8 {
            if !world.tanks[idx].alive {
                world.tanks[idx].control = Control::IDLE;
                continue;
            }
            let brain = &brawlers[idx % brawlers.len()];
            world.observe_tank(idx, &mut oobs);
            brain.forward(&oobs, &mut ohidden, &mut oout);
            world.tanks[idx].control = Control::from_outputs(&oout);
        }

        world.step(TRAIN_DT);
        if before.alive {
            let after = &world.tanks[wi];
            let died = after.deaths > before.deaths;
            let dmg_dealt = after.dmg_dealt - before.dmg_dealt;
            let hits = after.hits - before.hits;
            // --- order-keeping reward ------------------------------------
            // The Warden's job is POLICING: suppress (not farm) whoever is
            // closest, shadow the kill leader, and keep the spread flat.
            let mut reward = 0.0022; // baseline duty pay
            let leader_now = world.kill_leader().map(|(l, _)| l);
            // Suppression pays best when aimed at the most wanted.
            let leader_focus = if let (Some(l), Some((_, eid))) = (leader_now, nearest_visible(&world, after)) {
                l == eid
            } else {
                false
            };
            reward += if leader_focus {
                0.075 * dmg_dealt
            } else {
                0.012 * dmg_dealt
            };
            reward += if leader_focus { 0.5 } else { 0.05 } * hits as f32;
            reward -= 0.06 * (after.dmg_taken - before.dmg_taken); // stay credible
            // Patrol: an order-keeper that stands still cannot police.
            let speed = after.vel.len();
            reward += if speed > 80.0 {
                0.0015
            } else if speed < 20.0 {
                -0.0012
            } else {
                0.0
            };
            // Shadow the most wanted: proximity to the current kill leader.
            if let Some((leader_id, lead)) = world.kill_leader() {
                if lead >= 1 && world.tanks[leader_id].alive {
                    let d = (world.tanks[leader_id].pos - after.pos).len();
                    if d < 520.0 {
                        reward += 0.0035 * (1.0 - d / 520.0);
                    }
                }
            }
            // Kill discipline: removing the snowballer is the job, harvesting
            // the weak is punished hard.
            {
                let leader = world.kill_leader().map(|(l, _)| l).unwrap_or(usize::MAX);
                for e in world.events.iter() {
                    if let Event::Kill { killer, victim, .. } = e {
                        if *killer == wi {
                            if *victim == leader {
                                reward += 2.0;
                            } else {
                                reward -= 3.0;
                            }
                        }
                    }
                }
            }
            // Skill shaping: EMP freezing many brawlers is the signature move.
            for k in 0..5 {
                if after.skill_uses[k] > before.skill_uses[k] {
                    reward -= 0.02;
                    if k == 4 {
                        let n = world
                            .tanks
                            .iter()
                            .filter(|t| t.id != wi && t.alive && t.emp_t > 0.0)
                            .count();
                        reward += 0.10 * n as f32;
                    }
                    if k == 2 {
                        if before.hp < 300.0 {
                            reward += 0.05;
                        } else {
                            reward -= 0.03;
                        }
                    }
                    if k == 1 {
                        let dmg_in = (after.dmg_taken - before.dmg_taken).max(0.0);
                        reward += 0.03 * dmg_in;
                    }
                }
            }
            if died {
                reward -= 5.0;
            }
            // Fairness terminal: flatter brawler kill spreads = better order.
            if _step == steps - 1 {
                let kills: Vec<f32> = world
                    .tanks
                    .iter()
                    .filter(|t| !t.is_warden())
                    .map(|t| t.kills as f32)
                    .collect();
                let mean = kills.iter().sum::<f32>() / kills.len().max(1) as f32;
                let var = kills
                    .iter()
                    .map(|k| (k - mean) * (k - mean))
                    .sum::<f32>()
                    / kills.len().max(1) as f32;
                reward -= 1.5 * var.sqrt() / (mean + 1.0);
            }
            batch.push(Step {
                obs,
                act,
                value,
                reward,
                done: died || _step == steps - 1,
            });
        }
        world.clear_events();
    }
}

fn eval_warden(policy: &Policy, brawlers: &[Brain], seed: u64) -> (f32, WardenEval) {
    let mut stats = WardenEval::default();
    let mut obs = [0.0f32; INPUTS];
    let mut oobs = [0.0f32; INPUTS];
    let mut ohidden = [0.0f32; HIDDEN];
    let mut oout = [0.0f32; OUTPUTS];
    let seconds = 45.0f32;
    let mut total_score = 0.0f32;

    for m in 0..2u64 {
        let ws = mix64(seed ^ m.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut world = World::new(ws, 8, 0, 9999);
        world.round_duration = 1_000_000.0;
        world.round_time = 1_000_000.0;
        let wi = world.spawn_warden();
        let mut leader_kills = 0.0f32;
        let mut other_kills = 0.0f32;
        let mut alive_steps = 0.0f32;
        for _ in 0..(seconds / TRAIN_DT) as usize {
            if world.tanks[wi].alive {
                world.observe_tank(wi, &mut obs);
                world.tanks[wi].control = policy.act_deterministic(&obs);
                alive_steps += 1.0;
            } else {
                world.tanks[wi].control = Control::IDLE;
            }
            for idx in 0..8 {
                if !world.tanks[idx].alive {
                    world.tanks[idx].control = Control::IDLE;
                    continue;
                }
                let brain = &brawlers[idx % brawlers.len()];
                world.observe_tank(idx, &mut oobs);
                brain.forward(&oobs, &mut ohidden, &mut oout);
                world.tanks[idx].control = Control::from_outputs(&oout);
            }
            world.step(TRAIN_DT);
            let leader = world.kill_leader().map(|(l, _)| l).unwrap_or(usize::MAX);
            for e in world.events.iter() {
                if let Event::Kill { killer, victim, .. } = e {
                    if *killer == wi {
                        if *victim == leader {
                            leader_kills += 1.0;
                        } else {
                            other_kills += 1.0;
                        }
                    }
                }
            }
            world.clear_events();
        }
        let t = &world.tanks[wi];
        // Fairness: how flat is the brawler kill spread at the end.
        let kills: Vec<f32> = world
            .tanks
            .iter()
            .filter(|x| !x.is_warden())
            .map(|x| x.kills as f32)
            .collect();
        let mean = kills.iter().sum::<f32>() / kills.len().max(1) as f32;
        let var = kills
            .iter()
            .map(|k| (k - mean) * (k - mean))
            .sum::<f32>()
            / kills.len().max(1) as f32;
        let spread = var.sqrt() / (mean + 0.5);
        let score = 6.0 * leader_kills - 4.0 * other_kills - 5.0 * t.deaths as f32
            + 0.05 * t.dmg_dealt
            + 0.35 * t.skill_uses[4] as f32
            + 8.0 * (alive_steps / (seconds / TRAIN_DT))
            - 6.0 * spread;
        total_score += score;
        stats.leader_kills += leader_kills;
        stats.other_kills += other_kills;
        stats.deaths += t.deaths as f32;
        stats.dmg += t.dmg_dealt;
        stats.emp += t.skill_uses[4] as f32;
        stats.alive_steps += alive_steps;
        stats.games += 1.0;
    }
    (total_score / 2.0, stats)
}

fn save_warden_pack(brain: &Brain, score: f32, iterations: u32, path: &Path) {
    let pack = BrainPack {
        meta: BrainMeta {
            version: 5,
            generations: iterations,
            population: 1,
            params: tanksim::PARAMS,
            inputs: INPUTS,
            hidden: HIDDEN,
            outputs: OUTPUTS,
            note: format!(
                "Warden order-keeper policy: small non-LLM model (94-144-9 MLP, ~13k params), {iterations} iterations of order-keeping PPO against the frozen brawler league. Cloud-downloadable and hot-swappable. Eval score {score:.1}."
            ),
        },
        fitness: vec![score],
        brains: vec![brain.clone()],
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(path, serde_json::to_string(&pack).unwrap()).expect("write warden model");
}

fn write_warden_report(
    path: &Path,
    iter: u32,
    best_iter: u32,
    best_score: f32,
    history: &[serde_json::Value],
    planned: u32,
) {
    let _ = fs::write(
        path,
        serde_json::to_string_pretty(&serde_json::json!({
            "algorithm": "warden order-keeper PPO (single policy vs frozen brawler league)",
            "iterations_done": iter,
            "planned_iterations": planned,
            "best_iteration": best_iter,
            "best_score": best_score,
            "obs": INPUTS,
            "hidden": HIDDEN,
            "history": history,
        }))
        .unwrap(),
    );
}
