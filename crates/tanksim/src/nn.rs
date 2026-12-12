use crate::rng::Rng;
use serde::{Deserialize, Serialize};

pub const INPUTS: usize = 94;
pub const HIDDEN: usize = 144;
pub const OUTPUTS: usize = 9;
pub const PARAMS: usize = INPUTS * HIDDEN + HIDDEN + HIDDEN * OUTPUTS + OUTPUTS;

/// A deliberately tiny fully-connected policy network: 94 -> 144 -> 9.
/// One instance drives exactly one tank. Outputs are throttle, steer, turret,
/// fire plus one gate per combat skill (dash/shield/repair/smoke/EMP). The
/// input block carries temporal memory (previous action, last-seen contacts,
/// damage direction) so the feed-forward net can still plan like a
/// recurrent one.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Brain {
    pub w1: Vec<f32>,
    pub b1: Vec<f32>,
    pub w2: Vec<f32>,
    pub b2: Vec<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BrainMeta {
    pub version: u32,
    pub generations: u32,
    pub population: usize,
    pub params: usize,
    pub inputs: usize,
    pub hidden: usize,
    pub outputs: usize,
    pub note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BrainPack {
    pub meta: BrainMeta,
    pub fitness: Vec<f32>,
    pub brains: Vec<Brain>,
}

impl Brain {
    pub fn random(rng: &mut Rng) -> Self {
        let l1 = (6.0f32 / (INPUTS + HIDDEN) as f32).sqrt();
        let l2 = (6.0f32 / (HIDDEN + OUTPUTS) as f32).sqrt();
        let mut w1 = Vec::with_capacity(INPUTS * HIDDEN);
        let mut w2 = Vec::with_capacity(HIDDEN * OUTPUTS);
        for _ in 0..INPUTS * HIDDEN {
            w1.push(rng.range(-l1, l1));
        }
        for _ in 0..HIDDEN * OUTPUTS {
            w2.push(rng.range(-l2, l2));
        }
        Self {
            w1,
            b1: vec![0.0; HIDDEN],
            w2,
            b2: vec![0.0; OUTPUTS],
        }
    }

    pub fn from_flat(flat: &[f32]) -> Self {
        assert_eq!(flat.len(), PARAMS);
        let mut o = 0;
        let w1 = flat[o..o + INPUTS * HIDDEN].to_vec();
        o += INPUTS * HIDDEN;
        let b1 = flat[o..o + HIDDEN].to_vec();
        o += HIDDEN;
        let w2 = flat[o..o + HIDDEN * OUTPUTS].to_vec();
        o += HIDDEN * OUTPUTS;
        let b2 = flat[o..o + OUTPUTS].to_vec();
        Self { w1, b1, w2, b2 }
    }

    pub fn to_flat(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(PARAMS);
        out.extend_from_slice(&self.w1);
        out.extend_from_slice(&self.b1);
        out.extend_from_slice(&self.w2);
        out.extend_from_slice(&self.b2);
        out
    }

    pub fn is_valid(&self) -> bool {
        self.w1.len() == INPUTS * HIDDEN
            && self.b1.len() == HIDDEN
            && self.w2.len() == HIDDEN * OUTPUTS
            && self.b2.len() == OUTPUTS
    }

    #[inline]
    pub fn forward(&self, input: &[f32], hidden: &mut [f32], out: &mut [f32]) {
        debug_assert_eq!(input.len(), INPUTS);
        debug_assert_eq!(hidden.len(), HIDDEN);
        debug_assert_eq!(out.len(), OUTPUTS);
        for i in 0..HIDDEN {
            let row = &self.w1[i * INPUTS..(i + 1) * INPUTS];
            let mut sum = self.b1[i];
            for (w, x) in row.iter().zip(input.iter()) {
                sum += w * x;
            }
            hidden[i] = sum.tanh();
        }
        for j in 0..OUTPUTS {
            let row = &self.w2[j * HIDDEN..(j + 1) * HIDDEN];
            let mut sum = self.b2[j];
            for (w, h) in row.iter().zip(hidden.iter()) {
                sum += w * h;
            }
            out[j] = sum.tanh();
        }
    }

    pub fn mutate(&mut self, rng: &mut Rng, sigma: f32, rate: f32) {
        let mut apply = |v: &mut f32| {
            if rng.next_f32() < rate {
                *v += gauss(rng) * sigma;
                *v = v.clamp(-4.0, 4.0);
            }
        };
        for v in self.w1.iter_mut() {
            apply(v);
        }
        for v in self.b1.iter_mut() {
            apply(v);
        }
        for v in self.w2.iter_mut() {
            apply(v);
        }
        for v in self.b2.iter_mut() {
            apply(v);
        }
    }

    pub fn crossover(a: &Brain, b: &Brain, rng: &mut Rng) -> Brain {
        let pick = |x: f32, y: f32, rng: &mut Rng| if rng.chance(0.5) { x } else { y };
        let mut child = a.clone();
        for i in 0..child.w1.len() {
            child.w1[i] = pick(a.w1[i], b.w1[i], rng);
        }
        for i in 0..child.b1.len() {
            child.b1[i] = pick(a.b1[i], b.b1[i], rng);
        }
        for i in 0..child.w2.len() {
            child.w2[i] = pick(a.w2[i], b.w2[i], rng);
        }
        for i in 0..child.b2.len() {
            child.b2[i] = pick(a.b2[i], b.b2[i], rng);
        }
        child
    }
}

#[inline]
pub fn gauss(rng: &mut Rng) -> f32 {
    // Box-Muller, generated lazily from two uniforms.
    let u1 = rng.next_f32().max(1e-6);
    let u2 = rng.next_f32();
    (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
}
