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
/// Spawn protection window (v5: 2.0s, up from 1.6 - cuts spawn-kill abuse
/// without changing trained behaviours materially).
pub const SPAWN_SHIELD: f32 = 2.0;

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

// -- Warden: the arena's autonomous order-keeper ---------------------------
/// Hit points of the Warden hull (it must be a credible, hard target).
pub const WARDEN_HP: f32 = 420.0;
/// Fraction of shell damage the Warden's armour actually takes.
pub const WARDEN_ARMOR: f32 = 0.26;
/// Warden suppression shell damage (suppress, not execute).
pub const WARDEN_SHELL_DMG: f32 = 7.0;
/// Warden rapid suppression-cannon cooldown.
pub const WARDEN_FIRE_CD: f32 = 0.30;
/// Warden shell velocity (cracking fast so suppression lands).
pub const WARDEN_BULLET_SPEED: f32 = 640.0;
/// Warden top speed (a touch faster than brawlers so it *can* enforce).
pub const WARDEN_SPEED: f32 = 205.0;
/// Warden redeploy delay after being put down (seconds).
pub const WARDEN_RESPAWN: f32 = 9.0;
/// Warden heavy EMP: longer freeze than the brawler burst.
pub const WARDEN_EMP_TIME: f32 = 2.1;
pub const WARDEN_EMP_RADIUS: f32 = 300.0;

/// Combat role. Brawlers play the free-for-all; the Warden is a neutral,
/// non-scoring AI order-keeper whose duties are breaking stalemates,
/// camping and pile-ons. It is driven by its own cloud-delivered model.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Brawler,
    Warden,
}

impl Default for Role {
    fn default() -> Self {
        Role::Brawler
    }
}

impl Role {
    #[inline]
    pub fn is_warden(self) -> bool {
        self == Role::Warden
    }
}

/// Full-health reference used to normalise hit points in observations,
/// per role.
#[inline]
pub fn hp_cap(role: Role) -> f32 {
    if role.is_warden() {
        WARDEN_HP
    } else {
        TANK_HP
    }
}

/// Runtime-tunable combat parameters. Defaults mirror the classic constants;
/// the developer panel mutates these live so one can replay "what if" balance
/// questions without rebuilding.
#[derive(Clone, Copy, Debug)]
pub struct Tuning {
    pub max_speed: f32,
    pub accel: f32,
    pub brake: f32,
    pub turn_rate: f32,
    pub turret_rate: f32,
    pub fire_cooldown: f32,
    pub bullet_speed: f32,
    pub bullet_damage: f32,
    pub bullet_life: f32,
    pub tank_hp: f32,
    pub respawn_delay: f32,
    pub spawn_shield: f32,
    pub dash_boost: f32,
    pub shield_damp: f32,
    pub repair_amount: f32,
    pub emp_radius: f32,
    pub emp_time: f32,
    pub smoke_radius: f32,
    pub smoke_life: f32,
    // -- Warden (order-keeper) tuning ---------------------------------------
    /// Master switch: is the Warden fielded at all.
    pub warden_enabled: bool,
    /// Warden enforcement heat: scales speed, fire rate and EMP reach
    /// (0.3 laconic patrol .. 1.5 riot police).
    pub warden_aggression: f32,
    /// Warden hull hit points.
    pub warden_hp: f32,
    /// Fraction of shell damage the Warden armour takes.
    pub warden_armor: f32,
    /// Warden suppression shell damage.
    pub warden_shell_damage: f32,
    /// Warden cannon cooldown before heat scaling.
    pub warden_fire_cooldown: f32,
    /// Warden top speed before heat scaling.
    pub warden_speed: f32,
    /// Warden redeploy delay.
    pub warden_respawn: f32,
    /// Warden heavy EMP freeze / radius.
    pub warden_emp_time: f32,
    pub warden_emp_radius: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            max_speed: MAX_SPEED,
            accel: ACCEL,
            brake: BRAKE,
            turn_rate: TURN_RATE,
            turret_rate: TURRET_RATE,
            fire_cooldown: FIRE_COOLDOWN,
            bullet_speed: BULLET_SPEED,
            bullet_damage: BULLET_DAMAGE,
            bullet_life: BULLET_LIFE,
            tank_hp: TANK_HP,
            respawn_delay: RESPAWN_DELAY,
            spawn_shield: SPAWN_SHIELD,
            dash_boost: DASH_BOOST,
            shield_damp: SHIELD_DAMP,
            repair_amount: REPAIR_AMOUNT,
            emp_radius: EMP_RADIUS,
            emp_time: EMP_TIME,
            smoke_radius: SMOKE_RADIUS,
            smoke_life: SMOKE_LIFE,
            warden_enabled: true,
            warden_aggression: 1.0,
            warden_hp: WARDEN_HP,
            warden_armor: WARDEN_ARMOR,
            warden_shell_damage: WARDEN_SHELL_DMG,
            warden_fire_cooldown: WARDEN_FIRE_CD,
            warden_speed: WARDEN_SPEED,
            warden_respawn: WARDEN_RESPAWN,
            warden_emp_time: WARDEN_EMP_TIME,
            warden_emp_radius: WARDEN_EMP_RADIUS,
        }
    }
}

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

/// Seconds a received hit stays in the damage-direction memory.
pub const HIT_MEM: f32 = 5.0;
/// Seconds a lost sight contact stays in the last-seen memory.
pub const SEEN_MEM: f32 = 8.0;

impl Tank {
    /// Freshly-zeroed temporal memory block (used on spawns and respawns).
    pub fn reset_memory(&mut self) {
        self.prev_control = Control::IDLE;
        self.hit_dir = 0.0;
        self.hit_t = 0.0;
        self.mem_seen_ang = [0.0; 2];
        self.mem_seen_age = [SEEN_MEM; 2];
    }
}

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
    /// Brawler (scores the round) or Warden (neutral order-keeper).
    pub role: Role,
    /// Remaining cooldown per skill (0 = ready).
    pub skill_cd: [f32; SKILL_COUNT],
    /// Remaining active time per skill (dash / shield / repair / smoke / emp-self).
    pub skill_t: [f32; SKILL_COUNT],
    /// EMP stun remaining (applied by enemy EMP bursts).
    pub emp_t: f32,
    /// Times each skill was activated (stats only).
    pub skill_uses: [u32; SKILL_COUNT],

    // --- temporal memory (the policy's "inner state") ------------------------
    /// Control actually executed on the previous tick (action inertia).
    pub prev_control: Control,
    /// Direction the last damaging shell came from (absolute angle).
    pub hit_dir: f32,
    /// Remaining strength of the damage-direction memory (seconds).
    pub hit_t: f32,
    /// Last two confirmed sight contacts (absolute angles), oldest slot first.
    pub mem_seen_ang: [f32; 2],
    /// Age in seconds of those sight contacts; large values mean "stale".
    pub mem_seen_age: [f32; 2],
}

impl Tank {
    #[inline]
    pub fn is_warden(&self) -> bool {
        self.role.is_warden()
    }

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
