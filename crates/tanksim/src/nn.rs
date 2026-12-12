use crate::rng::Rng;
use serde::{Deserialize, Serialize};

/// Owned, local battlefield perception. This is not a global state feed:
/// directional vision, visible contacts and projectile predictions only.
pub const INPUTS: usize = 152;
pub const HIDDEN: usize = 192;
pub const OUTPUTS: usize = 4;
pub const PARAMS: usize = INPUTS * HIDDEN
    + HIDDEN
    + HIDDEN * HIDDEN
    + HIDDEN
    + HIDDEN * OUTPUTS
    + OUTPUTS;

/// Three-layer policy with a hidden-to-hidden skip path. One instance drives
/// exactly one tank; no weights or hidden activations are shared.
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
        let l2 = (6.0f32 / (HIDDEN + HIDDEN) as f32).sqrt();
        let l3 = (6.0f32 / (HIDDEN + OUTPUTS) as f32).sqrt();
        let mut random_vec = |n: usize, scale: f32| -> Vec<f32> {
            (0..n).map(|_| rng.range(-scale, scale)).collect()
        };
        Self {
            w1: random_vec(INPUTS * HIDDEN, l1),
            b1: vec![0.0; HIDDEN],
            w2: random_vec(HIDDEN * HIDDEN, l2),
            b2: vec![0.0; HIDDEN],
            w3: random_vec(HIDDEN * OUTPUTS, l3),
            b3: vec![0.0; OUTPUTS],
        }
    }

    pub fn from_flat(flat: &[f32]) -> Self {
        assert_eq!(flat.len(), PARAMS);
        let mut o = 0;
        let mut take = |n: usize| {
            let part = flat[o..o + n].to_vec();
            o += n;
            part
        };
        let w1 = take(INPUTS * HIDDEN);
        let b1 = take(HIDDEN);
        let w2 = take(HIDDEN * HIDDEN);
        let b2 = take(HIDDEN);
        let w3 = take(HIDDEN * OUTPUTS);
        let b3 = take(OUTPUTS);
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
            && self.w2.len() == HIDDEN * HIDDEN
            && self.b2.len() == HIDDEN
            && self.w3.len() == HIDDEN * OUTPUTS
            && self.b3.len() == OUTPUTS
    }

    #[inline]
    pub fn forward(&self, input: &[f32], hidden: &mut [f32], out: &mut [f32]) {
        let mut h2 = [0.0f32; HIDDEN];
        self.forward_layers(input, hidden, &mut h2, out);
    }

    #[inline]
    pub fn forward_layers(
        &self,
        input: &[f32],
        h1: &mut [f32],
        h2: &mut [f32],
        out: &mut [f32],
    ) {
        debug_assert_eq!(input.len(), INPUTS);
        debug_assert_eq!(h1.len(), HIDDEN);
        debug_assert_eq!(h2.len(), HIDDEN);
        debug_assert_eq!(out.len(), OUTPUTS);
        for i in 0..HIDDEN {
            let row = &self.w1[i * INPUTS..(i + 1) * INPUTS];
            let mut sum = self.b1[i];
            for (w, x) in row.iter().zip(input.iter()) {
                sum += w * x;
            }
            h1[i] = sum.tanh();
        }
        for i in 0..HIDDEN {
            let row = &self.w2[i * HIDDEN..(i + 1) * HIDDEN];
            let mut sum = self.b2[i];
            for (w, h) in row.iter().zip(h1.iter()) {
                sum += w * h;
            }
            h2[i] = sum.tanh();
        }
        for j in 0..OUTPUTS {
            let row = &self.w3[j * HIDDEN..(j + 1) * HIDDEN];
            let mut sum = self.b3[j];
            for h in 0..HIDDEN {
                // Skip path preserves low-level threat and contact features.
                sum += row[h] * (h1[h] + h2[h]) * 0.5;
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
        for v in self
            .w1
            .iter_mut()
            .chain(self.b1.iter_mut())
            .chain(self.w2.iter_mut())
            .chain(self.b2.iter_mut())
            .chain(self.w3.iter_mut())
            .chain(self.b3.iter_mut())
        {
            apply(v);
        }
    }

    pub fn crossover(a: &Brain, b: &Brain, rng: &mut Rng) -> Brain {
        let pick = |x: f32, y: f32, rng: &mut Rng| if rng.chance(0.5) { x } else { y };
        let mut mixed = a.to_flat();
        let b_flat = b.to_flat();
        for (x, y) in mixed.iter_mut().zip(b_flat.iter()) {
            *x = pick(*x, *y, rng);
        }
        Brain::from_flat(&mixed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_has_expanded_capacity_and_round_trips() {
        let mut rng = Rng::new(7);
        let brain = Brain::random(&mut rng);
        assert!(brain.is_valid());
        assert!(brain.to_flat().len() > 20_000);

        let flat = brain.to_flat();
        let restored = Brain::from_flat(&flat);
        assert!(restored.is_valid());
        assert_eq!(restored.w1, brain.w1);
        assert_eq!(restored.w2, brain.w2);

        let input = vec![0.25; INPUTS];
        let mut h1 = [0.0; HIDDEN];
        let mut out = [0.0; OUTPUTS];
        restored.forward(&input, &mut h1, &mut out);
        assert!(h1.iter().all(|v| v.is_finite()));
        assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
    }
}

#[inline]
pub fn gauss(rng: &mut Rng) -> f32 {
    // Box-Muller, generated lazily from two uniforms.
    let u1 = rng.next_f32().max(1e-6);
    let u2 = rng.next_f32();
    (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
}
