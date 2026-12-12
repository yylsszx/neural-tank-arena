use crate::arena::{Arena, Tile, WORLD_H, WORLD_W};
use crate::math::{clamp01, wrap_pi, Vec2};
use crate::nn::INPUTS;
use crate::tank::{Tank, BULLET_SPEED, FIRE_COOLDOWN, MAX_SPEED, SEEN_MEM, SKILL_COUNT};
use crate::world::{Bullet, SmokeCloud};

/// Maximum range at which another tank can be seen at all. The bigger v4
/// battleground needs a proportionally deeper sensor horizon.
pub const VIEW_RANGE: f32 = 840.0;
/// Half-angle (radians, turret frame) of the high-acuity fovea cone.
pub const FOVEA_HALF: f32 = 70.0_f32.to_radians();
/// Half-angle (radians, turret frame) of the peripheral cone.
pub const PERIPH_HALF: f32 = 140.0_f32.to_radians();
/// Range at which incoming shells are perceived (they must also be inside the
/// peripheral cone and not occluded).
pub const BULLET_VIEW: f32 = 760.0;
/// Time-to-impact horizon for shell perception.
pub const BULLET_TTI: f32 = 1.25;
/// Wall-proximity ray length (bigger arenas -> longer feelers).
const RAY_REACH: f32 = 340.0;
/// Number of wall feeler rays fanned around the hull.
const RAY_COUNT: usize = 12;

const WALL_DIRS: [f32; RAY_COUNT] = [
    0.0, 0.5236, 1.0472, 1.5708, 2.0944, 2.6180, 3.1416, -2.6180, -2.0944, -1.5708, -1.0472,
    -0.5236,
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
/// The line of sight runs through the arena-aware blocker in `World`, so
/// walls, smoke and deep grass all gate this the same way.
pub fn enemy_sight(
    arena: &Arena,
    smokes: &[SmokeCloud],
    smoke_radius: f32,
    from: &Tank,
    other: &Tank,
) -> Sight {
    let to = other.pos - from.pos;
    let dist = to.len();
    if dist > VIEW_RANGE || dist < 1.0 {
        return Sight::Blind;
    }
    let bearing = wrap_pi(to.angle() - from.turret_ang).abs();
    if bearing > PERIPH_HALF {
        return Sight::Blind;
    }
    if los_blocked(arena, smokes, smoke_radius, from.pos, other.pos) {
        return Sight::Blind;
    }
    if bearing <= FOVEA_HALF {
        Sight::Fovea
    } else {
        Sight::Periphery
    }
}

/// Terrain/smoke sight-line test, shared by every sensor path.
pub fn los_blocked(
    arena: &Arena,
    smokes: &[SmokeCloud],
    smoke_radius: f32,
    from: Vec2,
    to: Vec2,
) -> bool {
    let delta = to - from;
    let dist = delta.len();
    if dist < 1.0 {
        return false;
    }
    let dir = delta * (1.0 / dist);
    // Walk the line: hard walls block outright; grass blocks only past
    // GRASS_SIGHT of committed travel from both ends.
    let mut t = 6.0f32;
    while t < dist {
        let p = from + dir * t;
        let tile = arena.get((p.x / 32.0) as i32, (p.y / 32.0) as i32);
        if tile.solid() {
            return true;
        }
        if matches!(tile, Tile::Grass)
            && dist > crate::arena::GRASS_SIGHT
            && t > crate::arena::GRASS_SIGHT * 0.5
            && (dist - t) > crate::arena::GRASS_SIGHT * 0.5
        {
            return true;
        }
        t += 8.0;
    }
    if !smokes.is_empty() {
        let step = 26.0;
        let mut t = step;
        while t < dist {
            let p = from + dir * t;
            for s in smokes.iter() {
                if (p - s.pos).len() < smoke_radius {
                    return true;
                }
            }
            t += step;
        }
    }
    false
}

/// Nearest enemy the given tank can currently see (Fovea or Periphery).
/// Shared by the observation builder and by `World::step`, which refreshes
/// the last-seen memory from it.
pub fn nearest_visible_contact(
    arena: &Arena,
    smokes: &[SmokeCloud],
    smoke_radius: f32,
    tanks: &[Tank],
    me: &Tank,
) -> Option<(f32, usize)> {
    let mut best: Option<(f32, usize)> = None;
    for (i, other) in tanks.iter().enumerate() {
        if i == me.id || !other.alive {
            continue;
        }
        if enemy_sight(arena, smokes, smoke_radius, me, other) == Sight::Blind {
            continue;
        }
        let d = (other.pos - me.pos).len();
        if best.map(|(bd, _)| d < bd).unwrap_or(true) {
            best = Some((d, i));
        }
    }
    best
}

/// Whether an incoming shell is perceived at all (cone + occlusion + range).
fn bullet_sight(
    arena: &Arena,
    smokes: &[SmokeCloud],
    smoke_radius: f32,
    tank: &Tank,
    b: &Bullet,
) -> bool {
    let to = tank.pos - b.pos;
    let dist = to.len();
    if dist > BULLET_VIEW || dist < 1.0 {
        return false;
    }
    let bearing = wrap_pi(to.angle() - tank.turret_ang).abs();
    if bearing > PERIPH_HALF {
        return false;
    }
    !los_blocked(arena, smokes, smoke_radius, b.pos, tank.pos)
}

/// Builds the 94-value observation vector for one tank.
///
/// Layout (v4 - adds temporal memory + a fourth enemy slot):
///  0      hp / TANK_HP
///  1      reload progress (0 ready .. 1 just fired)
///  2      signed forward speed / max speed
///  3,4    body heading sin / cos
///  5,6    turret heading relative to body sin / cos
///  7..18  twelve wall proximity rays (every 30 degrees, body frame)
///  19..23 five skill cooldown readouts (1 ready .. 0 just used)
///  24..28 five skill active-effect timers (1 just activated .. 0 expired)
///  29..53 four nearest enemies, 6 values each (vision-gated):
///         sin(bearing), cos(bearing), distance, radial vel, tangential vel, hp
///  53..71 three most urgent perceived inbound shells, 6 values each
///  71     nearest *visible* enemy's aim alignment on us
///  72     nearest visible enemy's reload readiness
///  73     contact flag: at least one enemy currently visible
///  74..77 distance to arena edges (nearness)
///  78..81 previous action: throttle, steer, turret, fire(-1/1)
///  82..87 two last-seen memory slots x3:
///         sin(bearing), cos(bearing), freshness (1 just seen .. 0 forgotten)
///  88,89  damage-direction memory: sin/cos(incoming dir rel body)
///  90     damage-direction memory strength
///  91     self hull hidden in tall grass
///  92,93  enemy slot 0/1 hull hidden in grass (fovea contacts only)
pub fn observe(
    arena: &Arena,
    tanks: &[Tank],
    smokes: &[SmokeCloud],
    bullets: &[Bullet],
    smoke_radius: f32,
    me: &Tank,
    out: &mut [f32; INPUTS],
) {
    let tank: &Tank = me;
    out[0] = (tank.hp / crate::tank::hp_cap(tank.role)).clamp(0.0, 1.0);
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
        let d = arena.ray_tank(tank.pos, dir, RAY_REACH);
        out[7 + i] = 1.0 - (d / RAY_REACH).clamp(0.0, 1.0);
    }

    // Skill cooldowns and active effects.
    for k in 0..SKILL_COUNT {
        out[19 + k] = tank.skill_ready(k);
        let dur = crate::tank::SKILL_TIME[k];
        out[24 + k] = if dur > 0.0 {
            (tank.skill_t[k] / dur).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    let mut nearest: [(f32, usize); 4] = [(f32::MAX, usize::MAX); 4];
    for (i, other) in tanks.iter().enumerate() {
        if i == tank.id || !other.alive {
            continue;
        }
        let d = (other.pos - tank.pos).len();
        if d < nearest[0].0 {
            nearest[3] = nearest[2];
            nearest[2] = nearest[1];
            nearest[1] = nearest[0];
            nearest[0] = (d, i);
        } else if d < nearest[1].0 {
            nearest[3] = nearest[2];
            nearest[2] = nearest[1];
            nearest[1] = (d, i);
        } else if d < nearest[2].0 {
            nearest[3] = nearest[2];
            nearest[2] = (d, i);
        } else if d < nearest[3].0 {
            nearest[3] = (d, i);
        }
    }
    let mut any_visible = false;
    let mut nearest_visible: Option<(f32, usize)> = None;
    let mut hidden_flags = [0.0f32; 2];
    for (slot, (dist, idx)) in nearest.iter().enumerate() {
        let base = 29 + slot * 6;
        if *idx == usize::MAX {
            for k in 0..6 {
                out[base + k] = 0.0;
            }
            out[base + 2] = 1.0;
            continue;
        }
        let other = &tanks[*idx];
        match enemy_sight(arena, smokes, smoke_radius, tank, other) {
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
                any_visible = true;
                if nearest_visible.map(|(bd, _)| *dist < bd).unwrap_or(true) {
                    nearest_visible = Some((*dist, *idx));
                }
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
                out[base + 5] = clamp01(other.hp / crate::tank::hp_cap(other.role));
                any_visible = true;
                if nearest_visible.map(|(bd, _)| *dist < bd).unwrap_or(true) {
                    nearest_visible = Some((*dist, *idx));
                }
                // Fovea resolution is enough to notice a hull parked in a
                // meadow (only for the two closest slots).
                if slot < 2
                    && matches!(
                        arena.get((other.pos.x / 32.0) as i32, (other.pos.y / 32.0) as i32),
                        Tile::Grass
                    )
                {
                    hidden_flags[slot] = 1.0;
                }
            }
        }
    }

    // Most urgent perceived shells (by time to impact), 3 slots.
    let mut threats: [(f32, usize); 3] = [(f32::MAX, usize::MAX); 3];
    for (bi, b) in bullets.iter().enumerate() {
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
        if !bullet_sight(arena, smokes, smoke_radius, tank, b) {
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
        let base = 53 + slot * 6;
        if threats[slot].1 == usize::MAX {
            out[base] = 0.0;
            out[base + 1] = 0.0;
            out[base + 2] = 1.0;
            out[base + 3] = 0.0;
            out[base + 4] = 0.0;
            out[base + 5] = 0.0;
            continue;
        }
        let b = &bullets[threats[slot].1];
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
    if let Some((dist, idx)) = nearest_visible {
        let other = &tanks[idx];
        let to_us = tank.pos - other.pos;
        let aim_err = wrap_pi(to_us.angle() - other.turret_ang);
        out[71] = aim_err.cos().max(0.0);
        out[72] = 1.0 - (other.cooldown / FIRE_COOLDOWN).clamp(0.0, 1.0);
        out[73] = 1.0;
        let _ = dist;
    } else {
        out[71] = 0.0;
        out[72] = 0.0;
        out[73] = if any_visible { 1.0 } else { 0.0 };
    }

    out[74] = 1.0 - (tank.pos.x / 500.0).clamp(0.0, 1.0);
    out[75] = 1.0 - ((WORLD_W - tank.pos.x) / 500.0).clamp(0.0, 1.0);
    out[76] = 1.0 - (tank.pos.y / 500.0).clamp(0.0, 1.0);
    out[77] = 1.0 - ((WORLD_H - tank.pos.y) / 500.0).clamp(0.0, 1.0);

    // --- temporal memory block -------------------------------------------
    // Previous executed action (one tick of inertia).
    out[78] = tank.prev_control.throttle;
    out[79] = tank.prev_control.steer;
    out[80] = tank.prev_control.turret;
    out[81] = if tank.prev_control.fire { 1.0 } else { -1.0 };

    // Refresh the last-seen memory for confirmed contacts. (The actual slot
    // update lives in `World::step`, which owns the mutable borrow; here we
    // only read the current state.)
    for s in 0..2 {
        let base = 82 + s * 3;
        let bearing = wrap_pi(tank.mem_seen_ang[s] - tank.body_ang);
        let fresh = 1.0 - (tank.mem_seen_age[s] / SEEN_MEM).clamp(0.0, 1.0);
        if fresh > 0.02 {
            out[base] = bearing.sin() * fresh;
            out[base + 1] = bearing.cos() * fresh;
            out[base + 2] = fresh;
        } else {
            out[base] = 0.0;
            out[base + 1] = 0.0;
            out[base + 2] = 0.0;
        }
    }

    // Damage-direction memory (where the last shell came from).
    if tank.hit_t > 0.0 {
        let rel = wrap_pi(tank.hit_dir - tank.body_ang);
        out[88] = rel.sin();
        out[89] = rel.cos();
        out[90] = (tank.hit_t / crate::tank::HIT_MEM).clamp(0.0, 1.0);
    } else {
        out[88] = 0.0;
        out[89] = 0.0;
        out[90] = 0.0;
    }

    // Terrain concealment state.
    let self_grass = matches!(
        arena.get((tank.pos.x / 32.0) as i32, (tank.pos.y / 32.0) as i32),
        Tile::Grass
    );
    out[91] = if self_grass { 1.0 } else { 0.0 };
    out[92] = hidden_flags[0];
    out[93] = hidden_flags[1];
}
