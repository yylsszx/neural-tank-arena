use crate::rng::Rng;
use serde::{Deserialize, Serialize};

pub const INPUTS: usize = 106;
pub const HIDDEN: usize = 128;
pub const HIDDEN2: usize = 128;
pub const OUTPUTS: usize = 4;
pub const PARAMS: usize = INPUTS * HIDDEN
    + HIDDEN
    + HIDDEN * HIDDEN2
    + HIDDEN2
    + HIDDEN2 * OUTPUTS
    + OUTPUTS;

/// A three-layer fully-connected policy network: 106 -> 128 -> 128 -> 4.
/// One instance drives exactly one tank.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Brain {
    pub w1: Vec<f32>,
    pub b1: Vec<f32>,
    pub w2: Vec<f32>,
    pub b2: Vec<f32>,
    pub w3: Vec<f32>,
    pub b3: Vec<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BrainMeta {
    pub version: u32,
    pub generations: u32,
    pub population: usize,
    pub params: usize,
    pub inputs: usize,
    pub hidden: usize,
    pub hidden2: usize,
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
        let l2 = (6.0f32 / (HIDDEN + HIDDEN2) as f32).sqrt();
        let l3 = (6.0f32 / (HIDDEN2 + OUTPUTS) as f32).sqrt();
        let mut w1 = Vec::with_capacity(INPUTS * HIDDEN);
        let mut w2 = Vec::with_capacity(HIDDEN * HIDDEN2);
        let mut w3 = Vec::with_capacity(HIDDEN2 * OUTPUTS);
        for _ in 0..INPUTS * HIDDEN {
            w1.push(rng.range(-l1, l1));
        }
        for _ in 0..HIDDEN * HIDDEN2 {
            w2.push(rng.range(-l2, l2));
        }
        for _ in 0..HIDDEN2 * OUTPUTS {
            w3.push(rng.range(-l3, l3));
        }
        Self {
            w1,
            b1: vec![0.0; HIDDEN],
            w2,
            b2: vec![0.0; HIDDEN2],
            w3,
            b3: vec![0.0; OUTPUTS],
        }
    }

    pub fn from_flat(flat: &[f32]) -> Self {
        assert_eq!(flat.len(), PARAMS);
        let mut o = 0;
        let w1 = flat[o..o + INPUTS * HIDDEN].to_vec();
        o += INPUTS * HIDDEN;
        let b1 = flat[o..o + HIDDEN].to_vec();
        o += HIDDEN;
        let w2 = flat[o..o + HIDDEN * HIDDEN2].to_vec();
        o += HIDDEN * HIDDEN2;
        let b2 = flat[o..o + HIDDEN2].to_vec();
        o += HIDDEN2;
        let w3 = flat[o..o + HIDDEN2 * OUTPUTS].to_vec();
        o += HIDDEN2 * OUTPUTS;
        let b3 = flat[o..o + OUTPUTS].to_vec();
        Self {
            w1,
            b1,
            w2,
            b2,
            w3,
            b3,
        }
    }

    pub fn to_flat(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(PARAMS);
        out.extend_from_slice(&self.w1);
        out.extend_from_slice(&self.b1);
        out.extend_from_slice(&self.w2);
        out.extend_from_slice(&self.b2);
        out.extend_from_slice(&self.w3);
        out.extend_from_slice(&self.b3);
        out
    }

    pub fn is_valid(&self) -> bool {
        self.w1.len() == INPUTS * HIDDEN
            && self.b1.len() == HIDDEN
            && self.w2.len() == HIDDEN * HIDDEN2
            && self.b2.len() == HIDDEN2
            && self.w3.len() == HIDDEN2 * OUTPUTS
            && self.b3.len() == OUTPUTS
    }

    #[inline]
    pub fn forward(
        &self,
        input: &[f32],
        h1: &mut [f32],
        h2: &mut [f32],
        out: &mut [f32],
    ) {
        debug_assert_eq!(input.len(), INPUTS);
        debug_assert_eq!(h1.len(), HIDDEN);
        debug_assert_eq!(h2.len(), HIDDEN2);
        debug_assert_eq!(out.len(), OUTPUTS);
        for i in 0..HIDDEN {
            let row = &self.w1[i * INPUTS..(i + 1) * INPUTS];
            let mut sum = self.b1[i];
            for (w, x) in row.iter().zip(input.iter()) {
                sum += w * x;
            }
            h1[i] = sum.tanh();
        }
        for j in 0..HIDDEN2 {
            let row = &self.w2[j * HIDDEN..(j + 1) * HIDDEN];
            let mut sum = self.b2[j];
            for (w, h) in row.iter().zip(h1.iter()) {
                sum += w * h;
            }
            h2[j] = sum.tanh();
        }
        for k in 0..OUTPUTS {
            let row = &self.w3[k * HIDDEN2..(k + 1) * HIDDEN2];
            let mut sum = self.b3[k];
            for (w, h) in row.iter().zip(h2.iter()) {
                sum += w * h;
            }
            out[k] = sum.tanh();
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
        for v in self.w3.iter_mut() {
            apply(v);
        }
        for v in self.b3.iter_mut() {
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
        for i in 0..child.w3.len() {
            child.w3[i] = pick(a.w3[i], b.w3[i], rng);
        }
        for i in 0..child.b3.len() {
            child.b3[i] = pick(a.b3[i], b.b3[i], rng);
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
