pub mod arena;
pub mod baseline;
pub mod evolve;
pub mod math;
pub mod nn;
pub mod rng;
pub mod sensors;
pub mod tank;
pub mod world;

pub use arena::{
    spawn_points, Arena, MapKind, Tile, TileHit, GRASS_SIGHT, MAP_H, MAP_W, MAP_KIND_COUNT,
    RUBBLE_HP, TILE, WORLD_H, WORLD_W,
};
pub use baseline::scripted_control;
pub use math::{wrap_pi, Vec2};
pub use nn::{Brain, BrainMeta, BrainPack, HIDDEN, INPUTS, OUTPUTS, PARAMS};
pub use rng::{mix64, Rng};
pub use sensors::{enemy_sight, Sight, BULLET_TTI, BULLET_VIEW, FOVEA_HALF, PERIPH_HALF, VIEW_RANGE};
pub use tank::{
    hp_cap, Control, Role, Tank, Tuning, ACCEL, BULLET_DAMAGE, BULLET_LIFE, BULLET_SPEED, BRAKE,
    DASH_BOOST, DASH_CD, DASH_TIME, EMP_CD, EMP_RADIUS, EMP_TIME, FIRE_COOLDOWN, HIT_MEM,
    MAX_SPEED, REPAIR_AMOUNT, REPAIR_CD, REPAIR_TIME, RESPAWN_DELAY, SEEN_MEM, SHIELD_CD,
    SHIELD_DAMP, SHIELD_TIME, SKILL_COUNT, SKILL_TRIGGER, SMOKE_CD, SMOKE_LIFE, SMOKE_RADIUS,
    SPAWN_SHIELD, TANK_HP, TANK_RADIUS, TURN_RATE, TURRET_RATE, WARDEN_ARMOR, WARDEN_BULLET_SPEED,
    WARDEN_EMP_RADIUS, WARDEN_EMP_TIME, WARDEN_FIRE_CD, WARDEN_HP, WARDEN_RESPAWN, WARDEN_SHELL_DMG,
    WARDEN_SPEED,
};
pub use world::{Bullet, Event, RoundEndReason, RoundResult, SmokeCloud, World, ROUND_LENGTH};

/// Simulation tick used by the game.
pub const TICK: f32 = 1.0 / 60.0;
/// Coarser tick used by the headless trainer (same physics, fewer forwards).
pub const TRAIN_DT: f32 = 1.0 / 30.0;
