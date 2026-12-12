//! Reproducible combat benchmark for candidate and legacy checkpoints.
//!
//! Every neural unit is evaluated as focal tank 0 on the same map seeds. The
//! opposition is a fixed mixture of tactical teachers and snapshot brains;
//! no candidate weights are used to choose the evaluation maps.

use std::path::PathBuf;
use tanksim::nn::{Brain, BrainPack, HIDDEN, INPUTS, OUTPUTS};
use tanksim::*;

const GAMES_PER_CANDIDATE: usize = 24;
const SECONDS: f32 = 60.0;

#[derive(Clone)]
struct Legacy {
    w1: Vec<f32>,
    b1: Vec<f32>,
    w2: Vec<f32>,
    b2: Vec<f32>,
}

impl BrainController {
    fn load(path: &PathBuf) -> Option<Vec<BrainController>> {
        let text = std::fs::read_to_string(path).ok()?;
        let value: serde_json::Value = serde_json::from_str(&text).ok()?;
        let brains = value.get("brains")?.as_array()?;
        let first = brains.first()?;
        if first.get("w3").is_some() {
            let pack: BrainPack = serde_json::from_value(value).ok()?;
            return Some(pack.brains.into_iter().map(BrainController::Modern).collect());
        }
        let mut out = Vec::new();
        for b in brains {
            let arr = |key: &str| {
                b.get(key)
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_f64().map(|x| x as f32))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            };
            out.push(BrainController::Legacy(Legacy {
                w1: arr("w1"),
                b1: arr("b1"),
                w2: arr("w2"),
                b2: arr("b2"),
            }));
        }
        Some(out)
    }
}

impl Legacy {
    fn forward(&self, x: &[f32], out: &mut [f32; OUTPUTS]) {
        let mut h = [0.0f32; 96];
        for j in 0..96 {
            let mut sum = self.b1[j];
            for i in 0..52 {
                sum += self.w1[j * 52 + i] * x[i];
            }
            h[j] = sum.tanh();
        }
        for j in 0..4 {
            let mut sum = self.b2[j];
            for i in 0..96 {
                sum += self.w2[j * 96 + i] * h[i];
            }
            out[j] = sum.tanh();
        }
    }

    fn observe(world: &World, tank: &Tank, out: &mut [f32; INPUTS]) {
        out.fill(0.0);
        out[0] = tank.hp / 100.0;
        out[1] = (tank.cooldown / FIRE_COOLDOWN).clamp(0.0, 1.0);
        let fwd = tank.vel.dot(Vec2::from_angle(tank.body_ang));
        out[2] = (fwd / MAX_SPEED).clamp(-1.0, 1.0);
        out[3] = tank.body_ang.sin();
        out[4] = tank.body_ang.cos();
        let tr = wrap_pi(tank.turret_ang - tank.body_ang);
        out[5] = tr.sin();
        out[6] = tr.cos();
        for (i, off) in [0.0f32, 0.7853982, 1.5707964, 2.3561945, 3.1415927, -2.3561945, -1.5707964, -0.7853982].iter().enumerate() {
            let dir = Vec2::from_angle(tank.body_ang + off);
            let d = world.arena.ray(tank.pos, dir, 300.0);
            out[7 + i] = 1.0 - (d / 300.0).clamp(0.0, 1.0);
        }
        let mut nearest: Vec<(f32, usize)> = world
            .tanks
            .iter()
            .enumerate()
            .filter(|(i, t)| *i != tank.id && t.alive)
            .map(|(i, t)| ((t.pos - tank.pos).len(), i))
            .collect();
        nearest.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for slot in 0..3 {
            let base = 15 + slot * 6;
            let Some((dist, idx)) = nearest.get(slot) else {
                out[base + 2] = 1.0;
                continue;
            };
            let other = &world.tanks[*idx];
            let to = other.pos - tank.pos;
            let dir = to.normalized();
            let bearing = wrap_pi(to.angle() - tank.turret_ang);
            let rv = other.vel - tank.vel;
            out[base] = bearing.sin();
            out[base + 1] = bearing.cos();
            out[base + 2] = (dist / 700.0).clamp(0.0, 1.0);
            out[base + 3] = (rv.dot(dir) / 500.0).clamp(-1.0, 1.0);
            out[base + 4] = (rv.dot(dir.perp()) / 500.0).clamp(-1.0, 1.0);
            out[base + 5] = other.hp / 100.0;
        }
        let mut bullets: Vec<(f32, usize, f32)> = world
            .bullets
            .iter()
            .enumerate()
            .filter(|(_, b)| b.owner != tank.id)
            .filter_map(|(i, b)| {
                let to = tank.pos - b.pos;
                let speed = b.vel.len().max(1.0);
                let dir = b.vel / speed;
                let along = to.dot(dir);
                let closing = b.vel.dot(to.normalized());
                let tti = along / speed;
                (closing > 20.0 && along > 0.0 && tti <= 0.9)
                    .then_some((tti, i, to.dot(dir.perp())))
            })
            .collect();
        bullets.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for slot in 0..2 {
            let base = 33 + slot * 6;
            let Some((_, bi, lateral)) = bullets.get(slot) else {
                out[base + 2] = 1.0;
                continue;
            };
            let b = &world.bullets[*bi];
            let to = tank.pos - b.pos;
            let speed = b.vel.len().max(1.0);
            let dir = b.vel / speed;
            let bearing = wrap_pi(to.angle() - tank.body_ang);
            out[base] = bearing.sin();
            out[base + 1] = bearing.cos();
            out[base + 2] = (to.len() / 520.0).clamp(0.0, 1.0);
            out[base + 3] = speed / BULLET_SPEED;
            out[base + 4] = (lateral / 100.0).clamp(-1.0, 1.0);
            out[base + 5] = (to.dot(dir) / speed / 0.9).clamp(0.0, 1.0);
        }
        if let Some((dist, idx)) = nearest.first() {
            let other = &world.tanks[*idx];
            let to_us = tank.pos - other.pos;
            let aim = wrap_pi(to_us.angle() - other.turret_ang);
            out[45] = aim.cos().max(0.0);
            out[46] = 1.0 - (other.cooldown / FIRE_COOLDOWN).clamp(0.0, 1.0);
            let dir = to_us / dist.max(0.001);
            let los = world.arena.ray(tank.pos + dir * 18.0, dir, *dist);
            out[47] = if los > *dist - 22.0 { 1.0 } else { 0.0 };
        }
        out[48] = 1.0 - (tank.pos.x / 450.0).clamp(0.0, 1.0);
        out[49] = 1.0 - ((WORLD_W - tank.pos.x) / 450.0).clamp(0.0, 1.0);
        out[50] = 1.0 - (tank.pos.y / 450.0).clamp(0.0, 1.0);
        out[51] = 1.0 - ((WORLD_H - tank.pos.y) / 450.0).clamp(0.0, 1.0);
    }
}

#[derive(Clone)]
enum BrainController {
    Modern(Brain),
    Legacy(Legacy),
}

impl BrainController {
    fn act(&self, world: &World, id: usize, h: &mut [f32; HIDDEN], h2: &mut [f32; HIDDEN], out: &mut [f32; OUTPUTS]) -> Control {
        let mut obs = [0.0; INPUTS];
        match self {
            Self::Modern(brain) => {
                world.observe_tank(id, &mut obs);
                brain.forward_layers(&obs, h, h2, out);
            }
            Self::Legacy(brain) => {
                Legacy::observe(world, &world.tanks[id], &mut obs);
                brain.forward(&obs[..52], out);
            }
        }
        Control::from_outputs(out)
    }
}

#[derive(Default, Clone)]
struct Metrics {
    games: f32,
    kills: f32,
    deaths: f32,
    damage: f32,
    taken: f32,
    shots: f32,
    hits: f32,
    evades: f32,
    threat_steps: f32,
    dodge_steps: f32,
    distance: f32,
    distance_n: f32,
    score: f32,
    wins: f32,
}

fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn run_candidate(path: &PathBuf, opponents: &[BrainController], seed: u64) -> Metrics {
    let candidate = BrainController::load(path).unwrap_or_else(|| panic!("invalid checkpoint {}", path.display()));
    let mut all = Metrics::default();
    for game in 0..GAMES_PER_CANDIDATE {
        // Eight candidates rotate through the focal slot? Here each loaded
        // brain is evaluated as focal across independent maps.
        let brain = &candidate[game % candidate.len()];
        let ws = mix64(seed ^ game as u64 * 0x9E37_79B9_7F4A_7C15);
        let mut world = World::new(ws, 8, 0, 9999);
        world.round_time = SECONDS + 2.0;
        world.round_duration = SECONDS + 2.0;
        let mut h = [0.0; HIDDEN];
        let mut h2 = [0.0; HIDDEN];
        let mut out = [0.0; OUTPUTS];
        let mut oh = [0.0; HIDDEN];
        let mut oh2 = [0.0; HIDDEN];
        let mut oo = [0.0; OUTPUTS];
        let damage_taken_before = world.tanks[0].dmg_taken;
        let deaths_before = world.tanks[0].deaths;
        for _ in 0..(SECONDS / TRAIN_DT) as usize {
            if world.tanks[0].alive {
                world.tanks[0].control = brain.act(&world, 0, &mut h, &mut h2, &mut out);
            } else {
                world.tanks[0].control = Control::IDLE;
            }
            for idx in 1..world.tanks.len() {
                if !world.tanks[idx].alive {
                    world.tanks[idx].control = Control::IDLE;
                } else if idx <= 3 {
                    world.tanks[idx].control = scripted_control(&world, idx);
                } else {
                    world.tanks[idx].control = opponents[(idx - 4) % opponents.len()].act(
                        &world,
                        idx,
                        &mut oh,
                        &mut oh2,
                        &mut oo,
                    );
                }
            }
            world.step_control();
            if world.tanks[0].alive {
                let t = &world.tanks[0];
                let mut best = f32::MAX;
                for o in world.tanks.iter().skip(1).filter(|t| t.alive) {
                    best = best.min((o.pos - t.pos).len());
                }
                if best < f32::MAX {
                    all.distance += best;
                    all.distance_n += 1.0;
                }
                let mut threat = false;
                let mut dodge = false;
                for b in world.bullets.iter().filter(|b| b.owner != 0) {
                    let to = t.pos - b.pos;
                    let speed = b.vel.len().max(1.0);
                    let dir = b.vel / speed;
                    let along = to.dot(dir);
                    let tti = along / speed;
                    let lateral = to.dot(dir.perp());
                    if b.vel.dot(to.normalized()) > 20.0
                        && (0.0..1.05).contains(&tti)
                        && lateral.abs() < 105.0
                    {
                        threat = true;
                        let sign = if lateral.abs() > 1.0 { lateral.signum() } else { 1.0 };
                        if t.vel.dot(dir.perp() * sign) / MAX_SPEED > 0.10 {
                            dodge = true;
                        }
                    }
                }
                if threat {
                    all.threat_steps += 1.0;
                    if dodge {
                        all.dodge_steps += 1.0;
                    }
                }
            }
            world.clear_events();
        }
        let t = &world.tanks[0];
        let damage_taken = t.dmg_taken - damage_taken_before;
        let deaths = t.deaths - deaths_before;
        let score = 14.0 * t.kills as f32 + 0.12 * t.dmg_dealt
            - 6.0 * deaths as f32 - 0.030 * damage_taken
            + 0.3 * t.hits as f32 - 0.01 * t.shots as f32;
        all.score += score;
        all.kills += t.kills as f32;
        all.deaths += deaths as f32;
        all.damage += t.dmg_dealt;
        all.taken += damage_taken;
        all.shots += t.shots as f32;
        all.hits += t.hits as f32;
        all.evades += t.evades as f32;
        all.wins += if t.kills > t.deaths * 2 { 1.0 } else { 0.0 };
        all.games += 1.0;
    }
    all
}

fn print_metrics(name: &str, m: &Metrics) {
    let g = m.games.max(1.0);
    println!(
        "{name:<18} score {:>8.2} | K {:>5.2} D {:>5.2} | dmg {:>6.1} taken {:>6.1} | acc {:>5.1}% | dodge {:>5.1}% | evades {:>4.1} | dist {:>4.0} | K/D {:>4.2}",
        m.score / g,
        m.kills / g,
        m.deaths / g,
        m.damage / g,
        m.taken / g,
        100.0 * m.hits / m.shots.max(1.0),
        100.0 * m.dodge_steps / m.threat_steps.max(1.0),
        m.evades / g,
        m.distance / m.distance_n.max(1.0),
        m.kills / m.deaths.max(1.0),
    );
}

/// Isolated survival probe: one neural tank, one scripted sniper and no
/// distractions. Walls are removed so the result measures projectile evasion
/// rather than luck at breaking line of sight.
fn run_dodge_probe(path: &PathBuf, seed: u64) {
    let candidate = BrainController::load(path)
        .unwrap_or_else(|| panic!("invalid checkpoint {}", path.display()));
    let mut hits = 0.0f32;
    let mut shots = 0.0f32;
    let mut evades = 0.0f32;
    let mut alive_steps = 0.0f32;
    let mut threat_steps = 0.0f32;
    let mut dodge_steps = 0.0f32;
    let episodes = 12;
    for episode in 0..episodes as u64 {
        let mut world = World::new(mix64(seed ^ episode * 71), 2, 0, 9999);
        world.arena.tiles.fill(Tile::Empty);
        world.tanks[0].pos = Vec2::new(680.0, 432.0);
        world.tanks[0].body_ang = 0.0;
        world.tanks[0].turret_ang = 0.0;
        world.tanks[0].shield = 0.0;
        world.tanks[1].pos = Vec2::new(180.0, 432.0);
        world.tanks[1].body_ang = 0.0;
        world.tanks[1].turret_ang = 0.0;
        world.tanks[1].shield = 0.0;
        let brain = &candidate[episode as usize % candidate.len()];
        let mut h = [0.0; HIDDEN];
        let mut h2 = [0.0; HIDDEN];
        let mut out = [0.0; OUTPUTS];
        for _ in 0..(30.0 / TRAIN_DT) as usize {
            if world.tanks[0].alive {
                world.tanks[0].control = brain.act(&world, 0, &mut h, &mut h2, &mut out);
                alive_steps += 1.0;
            } else {
                // Keep measuring post-death time? Stop this episode early.
                break;
            }
            world.tanks[1].control = scripted_control(&world, 1);
            world.step_control();
            let t = &world.tanks[0];
            for b in world.bullets.iter().filter(|b| b.owner != 0) {
                let to = t.pos - b.pos;
                let speed = b.vel.len().max(1.0);
                let dir = b.vel / speed;
                let along = to.dot(dir);
                let tti = along / speed;
                let lateral = to.dot(dir.perp());
                if b.vel.dot(to.normalized()) > 20.0
                    && (0.0..1.05).contains(&tti)
                    && lateral.abs() < 105.0
                {
                    threat_steps += 1.0;
                    let sign = if lateral.abs() > 1.0 { lateral.signum() } else { 1.0 };
                    if t.vel.dot(dir.perp() * sign) / MAX_SPEED > 0.10 {
                        dodge_steps += 1.0;
                    }
                }
            }
            world.clear_events();
        }
        let t = &world.tanks[0];
        hits += t.dmg_taken / 26.0;
        evades += t.evades as f32;
        shots += world.tanks[1].shots as f32;
    }
    println!(
        "DODGE {:<13} hits {:>5.1}/{} shots | evades {:>5.1} | active dodge {:>5.1}% | alive {:.1}s/360s",
        path.file_name().unwrap().to_string_lossy(),
        hits,
        shots,
        evades / episodes as f32,
        100.0 * dodge_steps / threat_steps.max(1.0),
        alive_steps * TRAIN_DT,
    );
}

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut seed = 0xB3C4_2026u64;
    let mut opponent_path = root.join("assets/weights.json");
    let mut paths = Vec::new();
    let mut dodge_only = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => {
                seed = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(seed);
                i += 2;
            }
            "--dodge-only" => {
                dodge_only = true;
                i += 1;
            }
            "--opponents" => {
                if let Some(path) = args.get(i + 1) {
                    opponent_path = PathBuf::from(path);
                }
                i += 2;
            }
            other => {
                paths.push(PathBuf::from(other));
                i += 1;
            }
        }
    }
    if paths.is_empty() {
        paths.push(root.join("assets/weights.json"));
    }
    let opponents = BrainController::load(&opponent_path).unwrap_or_default();
    if dodge_only {
        for path in paths {
            run_dodge_probe(&path, seed);
        }
        return;
    }
    println!("fixed maps: {GAMES_PER_CANDIDATE} x {SECONDS:.0}s | 3 teachers + 4 neural opponents | seed {seed}");
    for path in paths {
        let m = run_candidate(&path, &opponents, seed);
        print_metrics(&path.file_name().unwrap().to_string_lossy(), &m);
    }
}
