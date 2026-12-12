use crate::math::Vec2;

pub const TANK_RADIUS: f32 = 15.0;
pub const MAX_SPEED: f32 = 185.0;
pub const ACCEL: f32 = 880.0;
pub const BRAKE: f32 = 1600.0;
pub const TURN_RATE: f32 = 2.9;
pub const TURRET_RATE: f32 = 3.9;
pub const FIRE_COOLDOWN: f32 = 0.62;
pub const BULLET_SPEED: f32 = 550.0;
pub const BULLET_DAMAGE: f32 = 21.0;
pub const BULLET_LIFE: f32 = 2.0;
pub const TANK_HP: f32 = 120.0;
pub const RESPAWN_DELAY: f32 = 2.4;
pub const SPAWN_SHIELD: f32 = 1.6;

/// Number of network-driven combat skills (dash, shield, repair, smoke, EMP).
pub const SKILL_COUNT: usize = 5;

// -- Skill: dash ------------------------------------------------------------
pub const DASH_CD: f32 = 7.0;
pub const DASH_TIME: f32 = 0.55;
pub const DASH_BOOST: f32 = 1.9;

// -- Skill: energy shield ----------------------------------------------------
pub const SHIELD_CD: f32 = 11.0;
pub const SHIELD_TIME: f32 = 1.4;
/// Damage multiplier while the energy shield is active (35% reduction).
pub const SHIELD_DAMP: f32 = 0.35;

// -- Skill: field repair -----------------------------------------------------
pub const REPAIR_CD: f32 = 20.0;
pub const REPAIR_TIME: f32 = 1.6;
pub const REPAIR_AMOUNT: f32 = 30.0;

// -- Skill: smoke screen -----------------------------------------------------
pub const SMOKE_CD: f32 = 15.0;
pub const SMOKE_LIFE: f32 = 4.5;
pub const SMOKE_RADIUS: f32 = 110.0;

// -- Skill: EMP burst --------------------------------------------------------
pub const EMP_CD: f32 = 18.0;
pub const EMP_TIME: f32 = 1.0;
pub const EMP_RADIUS: f32 = 240.0;

/// Skill index -> (cooldown, duration) used for HUD readouts.
pub const SKILL_CD: [f32; SKILL_COUNT] = [DASH_CD, SHIELD_CD, REPAIR_CD, SMOKE_CD, EMP_CD];
pub const SKILL_TIME: [f32; SKILL_COUNT] = [DASH_TIME, SHIELD_TIME, REPAIR_TIME, SMOKE_LIFE, EMP_TIME];

#[derive(Clone, Copy, Debug, Default)]
pub struct Control {
    pub throttle: f32,
    pub steer: f32,
    pub turret: f32,
    pub fire: bool,
    /// Skill trigger flags, indices follow SKILL_* order:
    /// 0 dash, 1 shield, 2 repair, 3 smoke, 4 EMP.
    pub skills: [bool; SKILL_COUNT],
}

/// Raw output threshold for a skill head to count as "use" (sigmoid(2*x) > 0.77).
pub const SKILL_TRIGGER: f32 = 0.6;

impl Control {
    #[inline]
    pub fn from_outputs(out: &[f32]) -> Self {
        let mut skills = [false; SKILL_COUNT];
        for k in 0..SKILL_COUNT {
            skills[k] = out[4 + k] > SKILL_TRIGGER;
        }
        Self {
            throttle: out[0].clamp(-1.0, 1.0),
            steer: out[1].clamp(-1.0, 1.0),
            turret: out[2].clamp(-1.0, 1.0),
            fire: out[3] > 0.35,
            skills,
        }
    }

    pub const IDLE: Control = Control {
        throttle: 0.0,
        steer: 0.0,
        turret: 0.0,
        fire: false,
        skills: [false; SKILL_COUNT],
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
    /// Remaining cooldown per skill (0 = ready).
    pub skill_cd: [f32; SKILL_COUNT],
    /// Remaining active time per skill (dash / shield / repair / smoke / emp-self).
    pub skill_t: [f32; SKILL_COUNT],
    /// EMP stun remaining (applied by enemy EMP bursts).
    pub emp_t: f32,
    /// Times each skill was activated (stats only).
    pub skill_uses: [u32; SKILL_COUNT],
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

    /// 1.0 = skill ready, 0.0 = just activated (for sensors and HUD).
    pub fn skill_ready(&self, k: usize) -> f32 {
        let cd = SKILL_CD[k];
        if cd <= 0.0 {
            return 1.0;
        }
        1.0 - (self.skill_cd[k] / cd).clamp(0.0, 1.0)
    }
}
