use crate::math::Vec2;

pub const TANK_RADIUS: f32 = 15.0;
pub const MAX_SPEED: f32 = 168.0;
pub const ACCEL: f32 = 780.0;
pub const BRAKE: f32 = 1500.0;
pub const TURN_RATE: f32 = 2.9;
pub const TURRET_RATE: f32 = 3.9;
pub const FIRE_COOLDOWN: f32 = 0.55;
pub const BULLET_SPEED: f32 = 620.0;
pub const BULLET_DAMAGE: f32 = 26.0;
pub const BULLET_LIFE: f32 = 2.0;
pub const TANK_HP: f32 = 100.0;
pub const RESPAWN_DELAY: f32 = 2.4;
pub const SPAWN_SHIELD: f32 = 1.6;

#[derive(Clone, Copy, Debug, Default)]
pub struct Control {
    pub throttle: f32,
    pub steer: f32,
    pub turret: f32,
    pub fire: bool,
}

impl Control {
    #[inline]
    pub fn from_outputs(out: &[f32]) -> Self {
        Self {
            throttle: out[0].clamp(-1.0, 1.0),
            steer: out[1].clamp(-1.0, 1.0),
            turret: out[2].clamp(-1.0, 1.0),
            fire: out[3] > 0.35,
        }
    }

    pub const IDLE: Control = Control {
        throttle: 0.0,
        steer: 0.0,
        turret: 0.0,
        fire: false,
    };
}

#[derive(Clone, Debug)]
pub struct Tank {
    pub id: usize,
    /// `Some(i)` means the tank is driven by model i; `None` is used by the
    /// scripted sparring partners during training only.
    pub brain: Option<usize>,
    pub pos: Vec2,
    pub vel: Vec2,
    pub body_ang: f32,
    pub turret_ang: f32,
    pub hp: f32,
    pub alive: bool,
    pub respawn_timer: f32,
    pub shield: f32,
    pub cooldown: f32,
    pub kills: u32,
    pub deaths: u32,
    pub shots: u32,
    pub hits: u32,
    pub evades: u32,
    pub dmg_dealt: f32,
    pub dmg_taken: f32,
    pub track_phase: f32,
    pub fire_anim: f32,
    pub control: Control,
    pub spawn_index: usize,
    pub alive_time: f32,
    pub color_index: usize,
}

impl Tank {
    pub fn accuracy(&self) -> f32 {
        if self.shots == 0 {
            0.0
        } else {
            self.hits as f32 / self.shots as f32
        }
    }

    pub fn respawn_bar(&self) -> f32 {
        if self.alive {
            1.0
        } else {
            1.0 - (self.respawn_timer / RESPAWN_DELAY).clamp(0.0, 1.0)
        }
    }
}
