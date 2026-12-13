//! Browser-resident continual self-evolution ("live evolution").
//!
//! The shipped weights are a league-PPO checkpoint, but nothing in the client
//! keeps learning. This module turns the running game into its own trainer:
//! a hidden 8-way free-for-all plays out in the background (budgeted per
//! frame so the visible battle never stutters), every tank driven by one of
//! the eight population brains. Fitness is tracked with an EMA per brain;
//! every few evaluation matches a steady elite-GA step mutates the losers
//! and crosses the mid-table, and the visible battle picks up the new
//! brains at the next round boundary. Progress persists to localStorage so
//! the evolution is *continual* across sessions.

use crate::nn::{Brain, BrainPack, INPUTS, HIDDEN, OUTPUTS};
use crate::rng::{mix64, Rng};
use crate::world::World;
use crate::{Control, TICK};

/// Brains per evolving population.
pub const POP: usize = 8;
/// Simulated seconds of one evaluation battle.
pub const MATCH_SECONDS: f32 = 24.0;
/// Evaluation battles per evolution generation.
pub const MATCHES_PER_GEN: u32 = 6;
/// How strongly a fresh match score moves the EMA fitness.
const EMA: f32 = 0.35;
/// Mutation spread for clones of the elite.
const SIGMA_ELITE: f32 = 0.018;
/// Mutation spread for mid-table crossover children.
const SIGMA_MID: f32 = 0.008;

#[allow(clippy::new_without_default)]
pub struct Evolution {
    pub population: Vec<Brain>,
    pub generation: u32,
    pub matches_done: u32,
    pub running: bool,
    world: World,
    fitness: Vec<f32>,
    /// (best, avg) fitness per completed generation - the live chart feed.
    history: Vec<(f32, f32)>,
    ticks_left: usize,
    rng: Rng,
    seed: u64,
}

impl Evolution {
    pub fn new(brains: Vec<Brain>, seed: u64) -> Self {
        assert_eq!(brains.len(), POP, "evolution needs exactly 8 brains");
        let world = World::new(seed, POP, POP, 9999);
        let rng = Rng::new(seed ^ 0xE01A_10C5);
        Self {
            population: brains,
            generation: 0,
            matches_done: 0,
            running: true,
            world,
            fitness: vec![0.0; POP],
            history: Vec::new(),
            ticks_left: (MATCH_SECONDS / TICK) as usize,
            rng,
            seed,
        }
    }

    /// Run up to `budget` simulation ticks of the hidden evaluation match.
    /// Returns true when a full evolution generation (MATCHES_PER_GEN
    /// battles) completed during this call - the caller should then harvest
    /// `population()` and offer it to the live game.
    pub fn advance(&mut self, budget: usize) -> bool {
        let mut generation_done = false;
        let mut spent = 0usize;
        while spent < budget {
            // One hidden battle tick (borrow-split: the population is only
            // read while the hidden world is mutated, so brains never have
            // to be cloned per tick - a clone per tank per tick used to
            // churn ~20MB of allocations every frame and tank the framerate).
            {
                let Self {
                    population, world, ..
                } = self;
                for i in 0..POP {
                    if !world.tanks[i].alive {
                        world.tanks[i].control = Control::IDLE;
                        continue;
                    }
                    let brain = &population[i];
                    let mut obs = [0.0f32; INPUTS];
                    world.observe_tank(i, &mut obs);
                    let mut hidden = [0.0f32; HIDDEN];
                    let mut out = [0.0f32; OUTPUTS];
                    brain.forward(&obs, &mut hidden, &mut out);
                    world.tanks[i].control = Control::from_outputs(&out);
                }
                world.step(TICK);
                world.clear_events();
            }
            self.ticks_left -= 1;
            spent += 1;
            if self.ticks_left == 0 {
                self.score_match();
                self.matches_done += 1;
                if self.matches_done % MATCHES_PER_GEN == 0 {
                    self.evolve_step();
                    generation_done = true;
                }
                self.next_match();
                if generation_done || spent >= budget {
                    break;
                }
            }
        }
        generation_done
    }

    /// Copy out the evolved brains for the live battle (call between rounds).
    pub fn population(&self) -> &[Brain] {
        &self.population
    }

    pub fn fitness(&self) -> &[f32] {
        &self.fitness
    }

    /// (best, avg) fitness per completed generation, for the ladder chart.
    pub fn history(&self) -> &[(f32, f32)] {
        &self.history
    }

    /// Fraction of the current evaluation battle already simulated.
    pub fn match_progress(&self) -> f32 {
        1.0 - self.ticks_left as f32 / (MATCH_SECONDS / TICK) as f32
    }

    fn score_match(&mut self) {
        for i in 0..POP {
            let t = &self.world.tanks[i];
            let score = 14.0 * t.kills as f32 - 6.0 * t.deaths as f32
                + 0.12 * t.dmg_dealt
                - 0.03 * t.dmg_taken
                + 0.3 * t.hits as f32
                - 0.01 * t.shots as f32;
            self.fitness[i] = EMA * score + (1.0 - EMA) * self.fitness[i];
        }
    }

    /// One steady elite-GA step: keep the top two untouched, clone-mutate the
    /// two worst from the elite, cross-and-perturb part of the mid-table.
    fn evolve_step(&mut self) {
        let mut order: Vec<usize> = (0..POP).collect();
        order.sort_by(|&a, &b| {
            self.fitness[b]
                .partial_cmp(&self.fitness[a])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let elite0 = self.population[order[0]].clone();
        let elite1 = self.population[order[1]].clone();
        // Replace the two cellar dwellers with mutated elite clones.
        for &loser in [order[POP - 1], order[POP - 2]].iter() {
            let donor = if self.rng.chance(0.5) { &elite0 } else { &elite1 };
            let mut child = donor.clone();
            child.mutate(&mut self.rng, SIGMA_ELITE, 0.18);
            self.population[loser] = child;
            self.fitness[loser] = self.fitness[loser] * 0.5;
        }
        // Mid-table: occasionally cross with an elite, lightly perturbed.
        for &mid in order[2..POP - 2].iter() {
            if self.rng.chance(0.4) {
                let donor = if self.rng.chance(0.5) { &elite0 } else { &elite1 };
                let mut child = Brain::crossover(&self.population[mid], donor, &mut self.rng);
                child.mutate(&mut self.rng, SIGMA_MID, 0.10);
                self.population[mid] = child;
            }
        }
        self.generation += 1;
        let best = *self.fitness.iter().max_by(|a, b| {
            a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal)
        }).unwrap_or(&0.0);
        let avg = self.fitness.iter().sum::<f32>() / POP as f32;
        self.history.push((best, avg));
        if self.history.len() > 256 {
            self.history.remove(0);
        }
    }

    fn next_match(&mut self) {
        let seed = mix64(
            self.seed
                ^ (self.matches_done as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15),
        );
        self.world = World::new(seed, POP, POP, 9999);
        self.world.round_duration = 1_000_000.0;
        self.world.round_time = 1_000_000.0;
        self.world.clear_events();
        self.ticks_left = (MATCH_SECONDS / TICK) as usize;
    }

    /// Serialize the evolved population (plus provenance) for persistence.
    pub fn pack(&self) -> BrainPack {
        crate::nn::BrainPack {
            meta: crate::nn::BrainMeta {
                version: 4,
                generations: self.generation,
                population: POP,
                params: crate::nn::PARAMS,
                inputs: INPUTS,
                hidden: HIDDEN,
                outputs: OUTPUTS,
                note: format!(
                    "Live browser evolution: elite-GA over {} evaluation battles, generation {}.",
                    self.matches_done, self.generation
                ),
            },
            fitness: self.fitness.clone(),
            brains: self.population.clone(),
        }
    }
}

// ---------------------------------------------------------------------------
// Persistence glue. On wasm this routes through tiny JS imports injected by
// web/index.html (miniquad plugin). On desktop builds it degrades to a file.
// ---------------------------------------------------------------------------

#[cfg(target_arch = "wasm32")]
mod webstore {
    #[link(wasm_import_module = "env")]
    extern "C" {
        pub fn nta_save(ptr: *const u8, len: u32);
        pub fn nta_load(ptr: *mut u8, cap: u32) -> i32;
        pub fn nta_clear();
    }
}

#[allow(dead_code)]
#[allow(dead_code)]
const STORE_KEY_MAX: usize = 4 * 1024 * 1024;
#[allow(dead_code)]
#[allow(static_mut_refs)]
static mut LOAD_BUF: [u8; STORE_KEY_MAX] = [0u8; STORE_KEY_MAX];

/// Persist a serialized brain pack for the next session.
pub fn save_evolved_state(json: &str) {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        webstore::nta_save(json.as_ptr(), json.len() as u32);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = std::fs::write(std::env::temp_dir().join("nta_evolved.json"), json);
    }
}

/// Load a previously persisted brain pack, if any.
#[allow(static_mut_refs)]
pub fn load_evolved_state() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        let len = webstore::nta_load(LOAD_BUF.as_mut_ptr(), LOAD_BUF.len() as u32);
        if len <= 0 {
            return None;
        }
        let slice = std::slice::from_raw_parts(LOAD_BUF.as_ptr(), len as usize);
        String::from_utf8(slice.to_vec()).ok()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::read_to_string(std::env::temp_dir().join("nta_evolved.json")).ok()
    }
}

/// Forget the persisted evolution.
pub fn clear_evolved_state() {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        webstore::nta_clear();
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = std::fs::remove_file(std::env::temp_dir().join("nta_evolved.json"));
    }
}

/// Whether a persisted evolution exists (without pulling the payload).
pub fn evolved_state_exists() -> bool {
    load_evolved_state().is_some()
}
