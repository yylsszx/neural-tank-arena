use macroquad::audio::{load_sound_from_bytes, play_sound, PlaySoundParams, Sound};
use macroquad::prelude::get_time;

#[derive(Clone, Copy)]
pub enum SfxKind {
    Shot = 0,
    Hit = 1,
    Boom = 2,
    Spawn = 3,
    Ui = 4,
    Brick = 5,
    Shield = 6,
}

pub struct Sfx {
    shot: Sound,
    hit: Sound,
    boom: Sound,
    spawn: Sound,
    ui: Sound,
    brick: Sound,
    shield: Sound,
    pub enabled: bool,
    last: [f32; 7],
}

impl Sfx {
    pub async fn load() -> Option<Self> {
        let shot = load_sound_from_bytes(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/sfx/shot.wav"
        )))
        .await
        .ok()?;
        let hit = load_sound_from_bytes(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/sfx/hit.wav"
        )))
        .await
        .ok()?;
        let boom = load_sound_from_bytes(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/sfx/boom.wav"
        )))
        .await
        .ok()?;
        let spawn = load_sound_from_bytes(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/sfx/spawn.wav"
        )))
        .await
        .ok()?;
        let ui = load_sound_from_bytes(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/sfx/ui.wav"
        )))
        .await
        .ok()?;
        let brick = load_sound_from_bytes(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/sfx/brick.wav"
        )))
        .await
        .ok()?;
        let shield = load_sound_from_bytes(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/sfx/shield.wav"
        )))
        .await
        .ok()?;
        Some(Self {
            shot,
            hit,
            boom,
            spawn,
            ui,
            brick,
            shield,
            enabled: true,
            last: [-1.0; 7],
        })
    }

    pub fn play(&mut self, kind: SfxKind, volume: f32) {
        if !self.enabled {
            return;
        }
        let idx = kind as usize;
        let now = get_time() as f32;
        let min_gap = match kind {
            SfxKind::Shot => 0.045,
            SfxKind::Hit => 0.045,
            SfxKind::Brick => 0.03,
            SfxKind::Boom => 0.06,
            _ => 0.02,
        };
        if now - self.last[idx] < min_gap {
            return;
        }
        self.last[idx] = now;
        let sound = match kind {
            SfxKind::Shot => &self.shot,
            SfxKind::Hit => &self.hit,
            SfxKind::Boom => &self.boom,
            SfxKind::Spawn => &self.spawn,
            SfxKind::Ui => &self.ui,
            SfxKind::Brick => &self.brick,
            SfxKind::Shield => &self.shield,
        };
        play_sound(
            sound,
            PlaySoundParams {
                looped: false,
                volume: volume.clamp(0.0, 1.0),
            },
        );
    }
}
