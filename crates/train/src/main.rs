use std::fs;
use std::path::PathBuf;
use std::time::Instant;
use tanksim::*;

const POP: usize = 8;
const SCRIPTED: usize = 2;
const MATCH_SECONDS: f32 = 45.0;

#[derive(Default, Clone, Copy)]
struct GenStats {
    kills: f32,
    deaths: f32,
    shots: f32,
    hits: f32,
    damage: f32,
}

struct Args {
    gens: u32,
    matches_per_map: u32,
    seed: u64,
}

fn parse_args() -> Args {
    let mut a = Args {
        gens: 140,
        matches_per_map: 3,
        seed: 0x5EED_2025_C0FFEE,
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        match k.as_str() {
            "--gens" => a.gens = it.next().and_then(|v| v.parse().ok()).unwrap_or(a.gens),
            "--matches" => {
                a.matches_per_map = it.next().and_then(|v| v.parse().ok()).unwrap_or(a.matches_per_map)
            }
            "--seed" => a.seed = it.next().and_then(|v| v.parse().ok()).unwrap_or(a.seed),
            _ => {}
        }
    }
    a
}

fn main() {
    let args = parse_args();
    println!("=== NEURAL TANK ARENA :: EVOLUTION LAB ===");
    println!(
        "population {} | params/brain {} | generations {} | matches/gen {}",
        POP,
        PARAMS,
        args.gens,
        args.matches_per_map * 3
    );
    let mut rng = Rng::new(args.seed);

    // Warm start: behavior-clone the scripted sparring policy, then let
    // evolution diversify and refine eight mutants of that competent baseline.
    println!("collecting scripted demonstrations ...");
    let demos = collect_demos(args.seed ^ 0xD00D_F00D);
    println!("demo samples: {}", demos.len());
    let (base, mse0, mse1, fire_acc) = behavior_clone(&demos, &mut rng);
    println!(
        "behavior clone: mse {:.4} -> {:.4} | fire agreement {:.1}%",
        mse0,
        mse1,
        fire_acc * 100.0
    );
    let mut pop: Vec<Brain> = Vec::with_capacity(POP);
    pop.push(base.clone());
    while pop.len() < POP {
        let mut b = base.clone();
        b.mutate(&mut rng, 0.045, 0.22);
        pop.push(b);
    }
    let mut fitness = vec![0.0f32; POP];
    let mut history = Vec::new();
    let mut best_ever = f32::MIN;
    let mut best_mean = f32::MIN;
    let mut best_pop = pop.clone();
    let mut best_fit = fitness.clone();
    let mut best_gen = 0u32;
    let started = Instant::now();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let weights_path = root.join("assets/weights.json");
    let report_path = root.join("assets/train_report.json");

    for gen in 0..args.gens {
        let t0 = Instant::now();
        let (fit, stats) = evaluate(&pop, gen, args.seed, args.matches_per_map);
        fitness = fit;
        let mean = fitness.iter().sum::<f32>() / POP as f32;
        let best = fitness.iter().cloned().fold(f32::MIN, f32::max);
        best_ever = best_ever.max(best);
        if mean > best_mean {
            best_mean = mean;
            best_gen = gen + 1;
            best_pop = pop.clone();
            best_fit = fitness.clone();
        }
        let matches = (args.matches_per_map * 3) as f32;
        let per = GenStats {
            kills: stats.kills / matches / POP as f32,
            deaths: stats.deaths / matches / POP as f32,
            shots: stats.shots / matches / POP as f32,
            hits: stats.hits / matches / POP as f32,
            damage: stats.damage / matches / POP as f32,
        };
        let acc = if per.shots > 0.1 { per.hits / per.shots } else { 0.0 };
        println!(
            "gen {:>3}/{} | best {:>7.1} mean {:>7.1} | k {:>4.1} d {:>4.1} dmg {:>6.0} acc {:.0}% | {:.1}s",
            gen + 1,
            args.gens,
            best,
            mean,
            per.kills,
            per.deaths,
            per.damage,
            acc * 100.0,
            t0.elapsed().as_secs_f32()
        );
        history.push(serde_json::json!({
            "generation": gen + 1,
            "best": best,
            "mean": mean,
            "kills": per.kills,
            "deaths": per.deaths,
            "damage": per.damage,
            "accuracy": acc,
        }));

        // Evolve.
        let mut order: Vec<usize> = (0..POP).collect();
        order.sort_by(|a, b| fitness[*b].partial_cmp(&fitness[*a]).unwrap_or(std::cmp::Ordering::Equal));
        let mut next: Vec<Brain> = Vec::with_capacity(POP);
        next.push(pop[order[0]].clone());
        next.push(pop[order[1]].clone());
        let t = gen as f32 / args.gens.max(1) as f32;
        let sigma = 0.09 * (1.0 - t).powf(1.15) + 0.014;
        let rate = 0.16 * (1.0 - t) + 0.05;
        while next.len() < POP {
            let p1 = tournament(&order, &fitness, &mut rng, 6);
            let p2 = tournament(&order, &fitness, &mut rng, 6);
            if p1 == p2 {
                continue;
            }
            let mut child = Brain::crossover(&pop[p1], &pop[p2], &mut rng);
            child.mutate(&mut rng, sigma, rate);
            next.push(child);
        }
        pop = next;

        if (gen + 1) % 10 == 0 || gen + 1 == args.gens {
            save_pack(&best_pop, &best_fit, args.gens, best_gen, &weights_path);
            let _ = fs::write(
                &report_path,
                serde_json::to_string_pretty(&serde_json::json!({
                    "generations": gen + 1,
                    "best_mean_generation": best_gen,
                    "best_mean": best_mean,
                    "best_ever": best_ever,
                    "clone": {
                        "mse_before": mse0,
                        "mse_after": mse1,
                        "fire_agreement": fire_acc,
                    },
                    "history": history,
                }))
                .unwrap(),
            );
            println!("    checkpoint -> {}", weights_path.display());
        }
    }

    save_pack(&best_pop, &best_fit, args.gens, best_gen, &weights_path);
    println!(
        "done in {:.1}s, best ever {:.1}, best mean {:.1} @ gen {}, weights: {}",
        started.elapsed().as_secs_f32(),
        best_ever,
        best_mean,
        best_gen,
        weights_path.display()
    );
}

fn collect_demos(seed: u64) -> Vec<([f32; INPUTS], [f32; OUTPUTS])> {
    let mut data = Vec::with_capacity(90_000);
    let mut obs = [0.0f32; INPUTS];
    for m in 0..6u64 {
        let mut world = World::new(mix64(seed ^ m.wrapping_mul(0x9E37_79B9)), 10, 0, 999);
        world.round_duration = 60.0;
        world.round_time = 60.0;
        let steps = (40.0 / TRAIN_DT) as usize;
        for _ in 0..steps {
            for i in 0..world.tanks.len() {
                let ctrl = scripted_control(&world, i);
                if world.tanks[i].alive {
                    world.observe_tank(i, &mut obs);
                    data.push((
                        obs,
                        [
                            ctrl.throttle,
                            ctrl.steer,
                            ctrl.turret,
                            if ctrl.fire { 0.9 } else { -0.9 },
                        ],
                    ));
                }
                world.tanks[i].control = ctrl;
            }
            world.step(TRAIN_DT);
            world.clear_events();
        }
    }
    data
}

fn behavior_clone(
    data: &[([f32; INPUTS], [f32; OUTPUTS])],
    rng: &mut Rng,
) -> (Brain, f32, f32, f32) {
    let mut brain = Brain::random(rng);
    let (mse0, _) = clone_metrics(&brain, data);
    let mut gw1 = vec![0.0f32; INPUTS * HIDDEN];
    let mut gb1 = vec![0.0f32; HIDDEN];
    let mut gw2 = vec![0.0f32; HIDDEN * OUTPUTS];
    let mut gb2 = vec![0.0f32; OUTPUTS];
    let mut m1 = vec![0.0f32; INPUTS * HIDDEN];
    let mut v1 = vec![0.0f32; INPUTS * HIDDEN];
    let mut mb1 = vec![0.0f32; HIDDEN];
    let mut vb1 = vec![0.0f32; HIDDEN];
    let mut m2 = vec![0.0f32; HIDDEN * OUTPUTS];
    let mut v2 = vec![0.0f32; HIDDEN * OUTPUTS];
    let mut mb2 = vec![0.0f32; OUTPUTS];
    let mut vb2 = vec![0.0f32; OUTPUTS];
    let mut idx: Vec<usize> = (0..data.len()).collect();
    let epochs = 9;
    let bs = 64usize;
    let lr = 0.0035;
    let mut t = 0u32;
    let mut hidden = [0.0f32; HIDDEN];
    let mut out = [0.0f32; OUTPUTS];
    let mut dz2 = [0.0f32; OUTPUTS];

    for _epoch in 0..epochs {
        rng.shuffle(&mut idx);
        for chunk in idx.chunks(bs) {
            gw1.fill(0.0);
            gb1.fill(0.0);
            gw2.fill(0.0);
            gb2.fill(0.0);
            for &k in chunk {
                let (x, target) = &data[k];
                brain.forward(x, &mut hidden, &mut out);
                for j in 0..OUTPUTS {
                    let o = out[j];
                    dz2[j] = (o - target[j]) * (1.0 - o * o);
                    gb2[j] += dz2[j];
                    for h in 0..HIDDEN {
                        gw2[j * HIDDEN + h] += dz2[j] * hidden[h];
                    }
                }
                for h in 0..HIDDEN {
                    let mut da = 0.0f32;
                    for j in 0..OUTPUTS {
                        da += brain.w2[j * HIDDEN + h] * dz2[j];
                    }
                    let dz1 = da * (1.0 - hidden[h] * hidden[h]);
                    gb1[h] += dz1;
                    for i in 0..INPUTS {
                        gw1[h * INPUTS + i] += dz1 * x[i];
                    }
                }
            }
            let scale = 1.0 / chunk.len() as f32;
            t += 1;
            adam(&mut brain.w1, &gw1, &mut m1, &mut v1, scale, t, lr);
            adam(&mut brain.b1, &gb1, &mut mb1, &mut vb1, scale, t, lr);
            adam(&mut brain.w2, &gw2, &mut m2, &mut v2, scale, t, lr);
            adam(&mut brain.b2, &gb2, &mut mb2, &mut vb2, scale, t, lr);
        }
    }
    let (mse1, fire_acc) = clone_metrics(&brain, data);
    (brain, mse0, mse1, fire_acc)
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
        let want = target[3] > 0.0;
        let got = out[3] > 0.35;
        if want == got {
            fire_ok += 1;
        }
        count += 1;
    }
    if count == 0 {
        return (0.0, 0.0);
    }
    (
        se / (count * OUTPUTS) as f32,
        fire_ok as f32 / count as f32,
    )
}

fn adam(
    param: &mut [f32],
    grad: &[f32],
    m: &mut [f32],
    v: &mut [f32],
    scale: f32,
    t: u32,
    lr: f32,
) {
    let beta1 = 0.9f32;
    let beta2 = 0.999f32;
    let eps = 1e-8f32;
    let c1 = 1.0 - beta1.powi(t as i32);
    let c2 = 1.0 - beta2.powi(t as i32);
    for i in 0..param.len() {
        let g = grad[i] * scale;
        m[i] = beta1 * m[i] + (1.0 - beta1) * g;
        v[i] = beta2 * v[i] + (1.0 - beta2) * g * g;
        let mh = m[i] / c1;
        let vh = v[i] / c2;
        param[i] = (param[i] - lr * mh / (vh.sqrt() + eps)).clamp(-6.0, 6.0);
    }
}

fn tournament(order: &[usize], fit: &[f32], rng: &mut Rng, top: usize) -> usize {
    let a = order[rng.range_usize(0, top.min(order.len()))];
    let b = order[rng.range_usize(0, top.min(order.len()))];
    if fit[a] >= fit[b] {
        a
    } else {
        b
    }
}

fn save_pack(pop: &[Brain], fitness: &[f32], gens: u32, best_gen: u32, path: &std::path::Path) {
    let mut order: Vec<usize> = (0..pop.len()).collect();
    order.sort_by(|a, b| fitness[*b].partial_cmp(&fitness[*a]).unwrap_or(std::cmp::Ordering::Equal));
    let pack = BrainPack {
        meta: BrainMeta {
            version: 1,
            generations: gens,
            population: pop.len(),
            params: PARAMS,
            inputs: INPUTS,
            hidden: HIDDEN,
            outputs: OUTPUTS,
            note: format!(
                "Behavior-cloning warm start + {gens} generations of neuroevolution self-play (best mean population @ gen {best_gen}). Each genome is one independent tank brain."
            ),
        },
        fitness: order.iter().map(|i| fitness[*i]).collect(),
        brains: order.iter().map(|i| pop[*i].clone()).collect(),
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(path, serde_json::to_string(&pack).unwrap()).expect("write weights");
}

fn evaluate(pop: &[Brain], gen: u32, seed: u64, matches_per_map: u32) -> (Vec<f32>, GenStats) {
    let mut fit = vec![0.0f32; POP];
    let mut stats = GenStats::default();
    let mut obs = [0.0f32; INPUTS];
    let mut hidden = [0.0f32; HIDDEN];
    let mut out = [0.0f32; OUTPUTS];

    for map_i in 0..3u64 {
        for rep in 0..matches_per_map {
            let world_seed = mix64(
                seed ^ (gen as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    ^ (map_i.wrapping_mul(0xD1B5_4A32) ^ (rep as u64).wrapping_mul(0x94D0_49BB)),
            );
            let mut world = World::new(world_seed, POP + SCRIPTED, POP, 99);
            world.round_duration = MATCH_SECONDS + 5.0;
            world.round_time = MATCH_SECONDS + 5.0;
            let dt = TRAIN_DT;
            let steps = (MATCH_SECONDS / dt) as usize;

            for _ in 0..steps {
                if world.round_over.is_some() {
                    break;
                }
                for i in 0..world.tanks.len() {
                    let alive = world.tanks[i].alive;
                    let brain = world.tanks[i].brain;
                    let control = if let Some(b) = brain {
                        if alive {
                            world.observe_tank(i, &mut obs);
                            pop[b].forward(&obs, &mut hidden, &mut out);
                            Control::from_outputs(&out)
                        } else {
                            Control::IDLE
                        }
                    } else {
                        scripted_control(&world, i)
                    };
                    world.tanks[i].control = control;
                }

                // Dense shaping: look toward the nearest visible enemy, stay alive.
                for i in 0..POP {
                    let t = &world.tanks[i];
                    if !t.alive {
                        continue;
                    }
                    let mut best_aim = 0.0f32;
                    for (j, o) in world.tanks.iter().enumerate() {
                        if j == i || !o.alive {
                            continue;
                        }
                        let d = (o.pos - t.pos).len();
                        if d > 560.0 {
                            continue;
                        }
                        let err = wrap_pi((o.pos - t.pos).angle() - t.turret_ang);
                        best_aim = best_aim.max(err.cos().max(0.0));
                    }
                    fit[i] += 0.0005 + 0.0032 * best_aim;
                }

                world.step(dt);
                world.clear_events();
            }

            for i in 0..POP {
                let t = &world.tanks[i];
                fit[i] += 14.0 * t.kills as f32
                    - 9.0 * t.deaths as f32
                    + 0.10 * t.dmg_dealt
                    - 0.03 * t.dmg_taken
                    - 0.006 * t.shots as f32
                    + 0.04 * t.hits as f32;
                stats.kills += t.kills as f32;
                stats.deaths += t.deaths as f32;
                stats.shots += t.shots as f32;
                stats.hits += t.hits as f32;
                stats.damage += t.dmg_dealt;
            }
        }
    }
    (fit, stats)
}
