//! Season ladder: a persistent Elo table across rounds, plus per-unit
//! wins/streaks/K/D history. Updated when a round ends, stored in
//! localStorage through a small JS key-value bridge (desktop: files).

use macroquad::prelude::Color;
use serde::{Deserialize, Serialize};
use tanksim::Tank;

/// Entries in the ladder (one per brawler callsign).
pub const LADDER_N: usize = 8;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LadderEntry {
    pub elo: f32,
    pub wins: u32,
    pub rounds: u32,
    pub kills: u32,
    pub deaths: u32,
    pub streak: i32,
    pub best_streak: i32,
    /// Elo after each finished round (capped for the chart).
    pub elo_hist: Vec<f32>,
}

impl Default for LadderEntry {
    fn default() -> Self {
        Self {
            elo: 1000.0,
            wins: 0,
            rounds: 0,
            kills: 0,
            deaths: 0,
            streak: 0,
            best_streak: 0,
            elo_hist: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Ladder {
    pub entries: Vec<LadderEntry>,
    pub rounds: u32,
}

impl Ladder {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            entries: vec![LadderEntry::default(); LADDER_N],
            rounds: 0,
        }
    }

    /// Rank of each unit inside this round (kills desc, then damage dealt).
    fn round_ranks(tanks: &[Tank]) -> Vec<usize> {
        let mut order: Vec<usize> = (0..LADDER_N).collect();
        order.sort_by(|&a, &b| {
            let ta = tanks.get(a);
            let tb = tanks.get(b);
            let ka = ta.map(|t| t.kills).unwrap_or(0);
            let kb = tb.map(|t| t.kills).unwrap_or(0);
            let da = ta.map(|t| t.dmg_dealt).unwrap_or(0.0);
            let db = tb.map(|t| t.dmg_dealt).unwrap_or(0.0);
            ka.cmp(&kb).then(da.total_cmp(&db)).reverse()
        });
        let mut ranks = vec![0usize; LADDER_N];
        for (pos, &i) in order.iter().enumerate() {
            ranks[i] = pos;
        }
        ranks
    }

    /// Record a finished round: pairwise Elo over round ranks, streaks and
    /// cumulative stats. Called at RoundEnd with the round's tank table.
    pub fn record_round(&mut self, tanks: &[Tank]) {
        if self.entries.len() != LADDER_N {
            self.entries = vec![LadderEntry::default(); LADDER_N];
        }
        let ranks = Self::round_ranks(tanks);
        // Pairwise expected-vs-actual from final ranks (rank i beats rank j
        // for i < j). K=24 keeps a round worth roughly ±10-30 Elo.
        let k = 24.0f32;
        let mut deltas = vec![0.0f32; LADDER_N];
        for i in 0..LADDER_N {
            for j in (i + 1)..LADDER_N {
                let (ri, rj) = (ranks[i], ranks[j]);
                let score = if ri < rj {
                    1.0
                } else if ri > rj {
                    0.0
                } else {
                    0.5
                };
                let exp = 1.0 / (1.0
                    + 10f32.powf((self.entries[j].elo - self.entries[i].elo) / 400.0));
                let d = k * (score - exp);
                deltas[i] += d;
                deltas[j] -= d;
            }
        }
        let winner = (0..LADDER_N).min_by(|&a, &b| ranks[a].cmp(&ranks[b]));
        for i in 0..LADDER_N {
            let t = tanks.get(i);
            let e = &mut self.entries[i];
            e.elo = (e.elo + deltas[i]).clamp(600.0, 2200.0);
            e.rounds += 1;
            if Some(i) == winner {
                e.wins += 1;
                e.streak = (e.streak.max(0) + 1).min(99);
            } else {
                e.streak = (e.streak.min(0) - 1).max(-99);
            }
            e.best_streak = e.best_streak.max(e.streak);
            e.kills += t.map(|t| t.kills).unwrap_or(0);
            e.deaths += t.map(|t| t.deaths).unwrap_or(0);
            e.elo_hist.push(e.elo);
            if e.elo_hist.len() > 64 {
                e.elo_hist.remove(0);
            }
        }
        self.rounds += 1;
        self.save();
    }

    /// Sorted standings (index, entry) by Elo desc.
    pub fn standings(&self) -> Vec<(usize, &LadderEntry)> {
        let mut order: Vec<(usize, &LadderEntry)> =
            self.entries.iter().enumerate().collect();
        order.sort_by(|a, b| b.1.elo.total_cmp(&a.1.elo));
        order
    }

    pub fn tier_color(&self, i: usize) -> Color {
        crate::theme::tier_col(crate::i18n::tier_index(self.entries[i].elo))
    }

    // -- persistence ----------------------------------------------------------
    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string(self) {
            kv_store("ladder", &json);
        }
    }

    pub fn load() -> Option<Self> {
        let text = kv_load("ladder")?;
        let parsed: Result<Self, _> = serde_json::from_str(&text);
        parsed.ok().filter(|l| l.entries.len() == LADDER_N)
    }

    pub fn clear_storage() {
        kv_clear("ladder");
    }
}

// ---------------------------------------------------------------------------
// Tiny key-value bridge to the page (localStorage on web, files on desktop).
// Separate from the evolution store so both can persist side by side.
// ---------------------------------------------------------------------------
#[cfg(target_arch = "wasm32")]
mod kvbridge {
    #[link(wasm_import_module = "env")]
    extern "C" {
        pub fn nta_kv_save(kp: *const u8, kl: u32, vp: *const u8, vl: u32);
        pub fn nta_kv_load(kp: *const u8, kl: u32, vp: *mut u8, cap: u32) -> i32;
        pub fn nta_kv_clear(kp: *const u8, kl: u32);
    }
}

#[cfg(target_arch = "wasm32")]
const KV_CAP: usize = 128 * 1024;
#[cfg(target_arch = "wasm32")]
#[allow(static_mut_refs)]
static mut KV_BUF: [u8; KV_CAP] = [0u8; KV_CAP];

pub fn kv_store(key: &str, value: &str) {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        kvbridge::nta_kv_save(
            key.as_ptr(),
            key.len() as u32,
            value.as_ptr(),
            value.len() as u32,
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = std::fs::write(
            std::env::temp_dir().join(format!("nta_kv_{}.txt", key)),
            value,
        );
    }
}

pub fn kv_load(key: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        let len = kvbridge::nta_kv_load(key.as_ptr(), key.len() as u32, KV_BUF.as_mut_ptr(), KV_CAP as u32);
        if len <= 0 {
            return None;
        }
        let slice = std::slice::from_raw_parts(KV_BUF.as_ptr(), len as usize);
        String::from_utf8(slice.to_vec()).ok()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::read_to_string(std::env::temp_dir().join(format!("nta_kv_{}.txt", key))).ok()
    }
}

pub fn kv_clear(key: &str) {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        kvbridge::nta_kv_clear(key.as_ptr(), key.len() as u32);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = std::fs::remove_file(std::env::temp_dir().join(format!("nta_kv_{}.txt", key)));
    }
}

/// Remember the UI language across sessions ("en" / "zh").
pub fn save_lang(code: &str) {
    kv_store("lang", code);
}
