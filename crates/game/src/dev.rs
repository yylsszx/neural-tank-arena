//! Deck/dev state — pure data + the AUTO quality governor. All geometry,
//! drawing and hit-testing live in `hud::deck`; this module only owns
//! state so the two can never disagree.

use macroquad::prelude::*;
use tanksim::Tuning;

/// Which `Tuning` field a slider edits.
#[derive(Clone, Copy, PartialEq)]
pub enum Tun {
    MaxSpeed,
    BulletDamage,
    BulletSpeed,
    FireCooldown,
    TurretRate,
    TurnRate,
    TankHp,
    DashBoost,
    EmpRadius,
    RespawnDelay,
}

impl Tun {
    /// Bilingual label: (CN, EN).
    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Tun::MaxSpeed => ("极速", "MAX SPD"),
            Tun::BulletDamage => ("弹伤", "SHELL DMG"),
            Tun::BulletSpeed => ("弹速", "SHELL SPD"),
            Tun::FireCooldown => ("装填", "RELOAD"),
            Tun::TurretRate => ("炮速", "TURRET"),
            Tun::TurnRate => ("转向", "TURN"),
            Tun::TankHp => ("车甲", "HULL HP"),
            Tun::DashBoost => ("冲刺", "DASH"),
            Tun::EmpRadius => ("雷圈", "EMP R"),
            Tun::RespawnDelay => ("重生", "RESPAWN"),
        }
    }
    pub fn range(self) -> (f32, f32) {
        match self {
            Tun::MaxSpeed => (100.0, 280.0),
            Tun::BulletDamage => (8.0, 40.0),
            Tun::BulletSpeed => (300.0, 900.0),
            Tun::FireCooldown => (0.2, 1.2),
            Tun::TurretRate => (1.0, 8.0),
            Tun::TurnRate => (1.0, 5.0),
            Tun::TankHp => (60.0, 220.0),
            Tun::DashBoost => (1.2, 3.0),
            Tun::EmpRadius => (40.0, 160.0),
            Tun::RespawnDelay => (1.5, 8.0),
        }
    }
    pub fn get(self, t: &Tuning) -> f32 {
        match self {
            Tun::MaxSpeed => t.max_speed,
            Tun::BulletDamage => t.bullet_damage,
            Tun::BulletSpeed => t.bullet_speed,
            Tun::FireCooldown => t.fire_cooldown,
            Tun::TurretRate => t.turret_rate,
            Tun::TurnRate => t.turn_rate,
            Tun::TankHp => t.tank_hp,
            Tun::DashBoost => t.dash_boost,
            Tun::EmpRadius => t.emp_radius,
            Tun::RespawnDelay => t.respawn_delay,
        }
    }
    pub fn set(self, t: &mut Tuning, v: f32) {
        match self {
            Tun::MaxSpeed => t.max_speed = v,
            Tun::BulletDamage => t.bullet_damage = v,
            Tun::BulletSpeed => t.bullet_speed = v,
            Tun::FireCooldown => t.fire_cooldown = v,
            Tun::TurretRate => t.turret_rate = v,
            Tun::TurnRate => t.turn_rate = v,
            Tun::TankHp => t.tank_hp = v,
            Tun::DashBoost => t.dash_boost = v,
            Tun::EmpRadius => t.emp_radius = v,
            Tun::RespawnDelay => t.respawn_delay = v,
        }
    }
}

pub const SLIDERS: [Tun; 10] = [
    Tun::MaxSpeed,
    Tun::BulletDamage,
    Tun::BulletSpeed,
    Tun::FireCooldown,
    Tun::TurretRate,
    Tun::TurnRate,
    Tun::TankHp,
    Tun::DashBoost,
    Tun::EmpRadius,
    Tun::RespawnDelay,
];

/// FX quality tier. AUTO resolves to High / Balanced / Lite from the
/// measured framerate; manual picks are sticky.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quality {
    Auto,
    High,
    Balanced,
    Lite,
}

impl Quality {
    /// Bilingual tier label: (CN, EN).
    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Quality::Auto => ("自适", "AUTO"),
            Quality::High => ("高", "HIGH"),
            Quality::Balanced => ("中", "BALANCED"),
            Quality::Lite => ("简", "LITE"),
        }
    }
}

/// How the human drives their tank: the v7 answer to "操控能力很烂".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DriveMode {
    /// 易驾 — WASD/arrows name a direction; the hull turns to face it and
    /// rolls. Feels like pointing, not wrestling a skid-steer.
    Easy,
    /// 经典 — classic tank pedals: W/S throttle, A/D steer.
    Classic,
}

impl DriveMode {
    pub fn toggle(self) -> Self {
        match self {
            DriveMode::Easy => DriveMode::Classic,
            DriveMode::Classic => DriveMode::Easy,
        }
    }
}

pub struct DevState {
    /// Control deck open flag.
    pub open: bool,
    /// Eased open animation 0..1 (the deck slides in).
    pub open_t: f32,
    /// Active deck tab: 0 SIM, 1 VIEW, 2 UNITS, 3 TUNE, 4 EVO, 5 WARDEN.
    pub tab: u8,
    pub show_all_vision: bool,
    pub show_observations: bool,
    pub show_grid: bool,
    pub slowmo: bool,
    /// Live browser evolution master switch.
    pub evolve_enabled: bool,
    /// Generation counter carried across matches/sessions.
    pub evolve_start_gen: u32,
    /// FX quality selection (AUTO adapts to the measured framerate).
    pub quality: Quality,
    /// Resolved quality tier: 0 high, 1 balanced, 2 lite.
    pub resolved: u8,
    /// Whether the FPS / load meter is drawn in the footer.
    pub show_fps: bool,
    /// Slider currently being dragged.
    pub sel_slider: Option<u8>,
    /// Human drive mode (easy / classic) — easy by default.
    pub drive: DriveMode,
    /// AUTO governor cooldown (seconds between tier changes).
    auto_timer: f32,
}

impl DevState {
    pub fn new() -> Self {
        Self {
            open: false,
            open_t: 0.0,
            tab: 0,
            show_all_vision: false,
            show_observations: false,
            show_grid: false,
            slowmo: true,
            evolve_enabled: false,
            evolve_start_gen: 0,
            quality: Quality::Auto,
            resolved: 0,
            show_fps: true,
            sel_slider: None,
            drive: DriveMode::Easy,
            auto_timer: 0.0,
        }
    }

    /// AUTO quality governor: drop FX / evolution load when the framerate
    /// sags, climb back when there is headroom (1.2s hysteresis so it never
    /// oscillates visibly). The visible battle always wins.
    pub fn auto_step(&mut self, dt: f32, fps: f32) {
        if self.quality != Quality::Auto {
            self.resolved = match self.quality {
                Quality::High => 0,
                Quality::Balanced => 1,
                Quality::Lite => 2,
                Quality::Auto => self.resolved,
            };
            return;
        }
        self.auto_timer -= dt;
        if self.auto_timer > 0.0 {
            return;
        }
        self.auto_timer = 1.2;
        if fps > 0.0 && fps < 42.0 {
            self.resolved = (self.resolved + 1).min(2);
        } else if fps > 56.0 && self.resolved > 0 {
            self.resolved -= 1;
        }
    }

    /// (density, particle cap) for the resolved tier.
    pub fn fx(&self) -> (f32, usize) {
        match self.resolved {
            0 => (1.0, 2600),
            1 => (0.55, 1400),
            _ => (0.28, 600),
        }
    }
}
