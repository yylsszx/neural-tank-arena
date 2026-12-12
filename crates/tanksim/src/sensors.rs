use crate::arena::{Arena, WORLD_H, WORLD_W};
use crate::math::{clamp01, wrap_pi, Vec2};
use crate::nn::INPUTS;
use crate::tank::{Tank, BULLET_SPEED, FIRE_COOLDOWN, MAX_SPEED, SKILL_COUNT};
use crate::world::World;

/// Maximum range at which another tank can be seen at all.
pub const VIEW_RANGE: f32 = 760.0;
/// Half-angle (radians, turret frame) of the high-acuity fovea cone.
pub const FOVEA_HALF: f32 = 70.0_f32.to_radians();
/// Half-angle (radians, turret frame) of the peripheral cone.
pub const PERIPH_HALF: f32 = 140.0_f32.to_radians();
/// Range at which incoming shells are perceived (they must also be inside the
/// peripheral cone and not occluded).
pub const BULLET_VIEW: f32 = 700.0;
/// Time-to-impact horizon for shell perception.
pub const BULLET_TTI: f32 = 1.15;

const WALL_DIRS: [f32; 8] = [
    0.0, 0.7853982, 1.5707964, 2.3561945, 3.1415927, -2.3561945, -1.5707964, -0.7853982,
];

/// Sight level of one tank towards another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sight {
    /// Not perceived: outside both cones, beyond range, or occluded.
    Blind = 0,
    /// Peripheral band: coarse position only, no velocities or health.
    Periphery = 1,
    /// Fovea band: full state readout.
    Fovea = 2,
}

/// Tiered, occlusion-aware vision test from `from`'s turret towards `other`.
pub fn enemy_sight(world: &World, from: &Tank, other: &Tank) -> Sight {
    let to = other.pos - from.pos;
    let dist = to.len();
    if dist > VIEW_RANGE || dist < 1.0 {
        return Sight::Blind;
    }
    let bearing = wrap_pi(to.angle() - from.turret_ang).abs();
    if bearing > PERIPH_HALF {
        return Sight::Blind;
    }
    if world.los_blocked(from.pos, other.pos) {
        return Sight::Blind;
    }
    if bearing <= FOVEA_HALF {
        Sight::Fovea
    } else {
        Sight::Periphery
    }
}

/// Whether an incoming shell is perceived at all (cone + occlusion + range).
fn bullet_sight(world: &World, tank: &Tank, b: &crate::world::Bullet) -> bool {
    let to = tank.pos - b.pos;
    let dist = to.len();
    if dist > BULLET_VIEW || dist < 1.0 {
        return false;
    }
    let bearing = wrap_pi(to.angle() - tank.turret_ang).abs();
    if bearing > PERIPH_HALF {
        return false;
    }
    !world.los_blocked(b.pos, tank.pos)
}

/// Builds the 68-value observation vector for one tank.
///
/// Layout:
///  0      hp / TANK_HP
///  1      reload progress (0 ready .. 1 just fired)
///  2      signed forward speed / max speed
///  3,4    body heading sin / cos
///  5,6    turret heading relative to body sin / cos
///  7..15  eight wall proximity rays (every 45 degrees, body frame)
///  15..20 five skill cooldown readouts (1 ready .. 0 just used)
///  20..25 five skill active-effect timers (1 just activated .. 0 expired)
///  25..43 three nearest enemies, 6 values each (vision-gated):
///         sin(bearing), cos(bearing), distance, radial vel, tangential vel, hp
///         Fovea: full detail. Periphery: bearing plus coarse (120px bins)
///         distance, velocities and hp zeroed. Blind slots are fully zeroed.
///  43..61 three most urgent perceived inbound shells, 6 values each:
///         sin(bearing rel. body), cos(bearing rel. body), distance,
///         closing speed, signed lateral miss distance, time-to-impact
///  61     nearest *visible* enemy's aim alignment on us
///  62     nearest visible enemy's reload readiness
///  63     contact flag: at least one enemy currently visible
///  64..68 distance to arena edges (nearness)
pub fn observe(world: &World, tank: &Tank, out: &mut [f32; INPUTS]) {
    let arena: &Arena = &world.arena;
    out[0] = (tank.hp / crate::tank::TANK_HP).clamp(0.0, 1.0);
    out[1] = clamp01(tank.cooldown / FIRE_COOLDOWN);
    let forward = tank.vel.dot(Vec2::from_angle(tank.body_ang));
    out[2] = (forward / MAX_SPEED).clamp(-1.0, 1.0);
    out[3] = tank.body_ang.sin();
    out[4] = tank.body_ang.cos();
    let turret_rel = wrap_pi(tank.turret_ang - tank.body_ang);
    out[5] = turret_rel.sin();
    out[6] = turret_rel.cos();

    for (i, offset) in WALL_DIRS.iter().enumerate() {
        let dir = Vec2::from_angle(tank.body_ang + offset);
        let d = arena.ray(tank.pos, dir, 300.0);
        out[7 + i] = 1.0 - (d / 300.0).clamp(0.0, 1.0);
    }

    // Skill cooldowns and active effects.
    for k in 0..SKILL_COUNT {
        out[15 + k] = tank.skill_ready(k);
        let dur = crate::tank::SKILL_TIME[k];
        out[20 + k] = if dur > 0.0 {
            (tank.skill_t[k] / dur).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    let mut nearest: [(f32, usize); 3] = [(f32::MAX, usize::MAX); 3];
    for (i, other) in world.tanks.iter().enumerate() {
        if i == tank.id || !other.alive {
            continue;
        }
        let d = (other.pos - tank.pos).len();
        if d < nearest[0].0 {
            nearest[2] = nearest[1];
            nearest[1] = nearest[0];
            nearest[0] = (d, i);
        } else if d < nearest[1].0 {
            nearest[2] = nearest[1];
            nearest[1] = (d, i);
        } else if d < nearest[2].0 {
            nearest[2] = (d, i);
        }
    }
    for (slot, (dist, idx)) in nearest.iter().enumerate() {
        let base = 25 + slot * 6;
        if *idx == usize::MAX {
            for k in 0..6 {
                out[base + k] = 0.0;
            }
            out[base + 2] = 1.0;
            continue;
        }
        let other = &world.tanks[*idx];
        match enemy_sight(world, tank, other) {
            Sight::Blind => {
                for k in 0..6 {
                    out[base + k] = 0.0;
                }
                out[base + 2] = 1.0;
            }
            Sight::Periphery => {
                // Peripheral band: coarse bearing and distance only. Distance
                // is quantised into 120px bins (about one tank length) which
                // reads as a step-graded "somewhere around there" estimate.
                let to = other.pos - tank.pos;
                let bearing = wrap_pi(to.angle() - tank.turret_ang);
                let coarse = ((dist / 120.0).round() * 120.0).min(VIEW_RANGE) / VIEW_RANGE;
                out[base] = bearing.sin();
                out[base + 1] = bearing.cos();
                out[base + 2] = coarse;
                out[base + 3] = 0.0;
                out[base + 4] = 0.0;
                out[base + 5] = 0.0;
            }
            Sight::Fovea => {
                let to = other.pos - tank.pos;
                let bearing = wrap_pi(to.angle() - tank.turret_ang);
                let dir = to.normalized();
                let rel_vel = other.vel - tank.vel;
                let radial = rel_vel.dot(dir);
                let tangential = rel_vel.dot(dir.perp());
                out[base] = bearing.sin();
                out[base + 1] = bearing.cos();
                out[base + 2] = clamp01(*dist / VIEW_RANGE);
                out[base + 3] = (radial / 500.0).clamp(-1.0, 1.0);
                out[base + 4] = (tangential / 500.0).clamp(-1.0, 1.0);
                out[base + 5] = clamp01(other.hp / crate::tank::TANK_HP);
            }
        }
    }

    // Most urgent perceived shells (by time to impact), 3 slots.
    let mut threats: [(f32, usize); 3] = [(f32::MAX, usize::MAX); 3];
    for (bi, b) in world.bullets.iter().enumerate() {
        if b.owner == tank.id {
            continue;
        }
        let to_tank = tank.pos - b.pos;
        let dist = to_tank.len();
        if dist > BULLET_VIEW || dist < 1.0 {
            continue;
        }
        let speed = b.vel.len().max(1.0);
        let dir = b.vel * (1.0 / speed);
        let along = to_tank.dot(dir);
        let closing = b.vel.dot(to_tank.normalized());
        if closing <= 20.0 || along <= 0.0 {
            continue;
        }
        let tti = along / speed;
        if tti > BULLET_TTI {
            continue;
        }
        if !bullet_sight(world, tank, b) {
            continue;
        }
        if tti < threats[0].0 {
            threats[2] = threats[1];
            threats[1] = threats[0];
            threats[0] = (tti, bi);
        } else if tti < threats[1].0 {
            threats[2] = threats[1];
            threats[1] = (tti, bi);
        } else if tti < threats[2].0 {
            threats[2] = (tti, bi);
        }
    }
    for slot in 0..3 {
        let base = 43 + slot * 6;
        if threats[slot].1 == usize::MAX {
            out[base] = 0.0;
            out[base + 1] = 0.0;
            out[base + 2] = 1.0;
            out[base + 3] = 0.0;
            out[base + 4] = 0.0;
            out[base + 5] = 0.0;
            continue;
        }
        let b = &world.bullets[threats[slot].1];
        let to_tank = tank.pos - b.pos;
        let dist = to_tank.len();
        let speed = b.vel.len().max(1.0);
        let dir = b.vel * (1.0 / speed);
        let bearing = wrap_pi(to_tank.angle() - tank.body_ang);
        let lateral = to_tank.dot(dir.perp());
        let tti = to_tank.dot(dir) / speed;
        out[base] = bearing.sin();
        out[base + 1] = bearing.cos();
        out[base + 2] = clamp01(dist / BULLET_VIEW);
        out[base + 3] = (speed / BULLET_SPEED).clamp(0.0, 1.0);
        out[base + 4] = (lateral / 100.0).clamp(-1.0, 1.0);
        out[base + 5] = clamp01(tti / BULLET_TTI);
    }

    // Contact summary over visible enemies.
    let mut visible: Option<(f32, usize)> = None; // (dist, idx)
    for (i, other) in world.tanks.iter().enumerate() {
        if i == tank.id || !other.alive {
            continue;
        }
        if enemy_sight(world, tank, other) == Sight::Blind {
            continue;
        }
        let d = (other.pos - tank.pos).len();
        if visible.map(|(bd, _)| d < bd).unwrap_or(true) {
            visible = Some((d, i));
        }
    }
    if let Some((dist, idx)) = visible {
        let other = &world.tanks[idx];
        let to_us = tank.pos - other.pos;
        let aim_err = wrap_pi(to_us.angle() - other.turret_ang);
        out[61] = aim_err.cos().max(0.0);
        out[62] = 1.0 - (other.cooldown / FIRE_COOLDOWN).clamp(0.0, 1.0);
        out[63] = 1.0;
        let _ = dist;
    } else {
        out[61] = 0.0;
        out[62] = 0.0;
        out[63] = 0.0;
    }

    out[64] = 1.0 - (tank.pos.x / 450.0).clamp(0.0, 1.0);
    out[65] = 1.0 - ((WORLD_W - tank.pos.x) / 450.0).clamp(0.0, 1.0);
    out[66] = 1.0 - (tank.pos.y / 450.0).clamp(0.0, 1.0);
    out[67] = 1.0 - ((WORLD_H - tank.pos.y) / 450.0).clamp(0.0, 1.0);
}
