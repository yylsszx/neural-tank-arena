use crate::arena::{Arena, WORLD_H, WORLD_W};
use crate::math::{clamp01, wrap_pi, Vec2};
use crate::nn::INPUTS;
use crate::tank::{Tank, BULLET_SPEED, FIRE_COOLDOWN, MAX_SPEED};
use crate::world::World;

const BULLET_VIEW: f32 = 520.0;
const BULLET_TTI: f32 = 0.9;
const WALL_DIRS: [f32; 8] = [
    0.0, 0.7853982, 1.5707964, 2.3561945, 3.1415927, -2.3561945, -1.5707964, -0.7853982,
];

/// Egocentric visual grid: 9 sectors x 3 range bands x 2 channels
/// (enemy hull, hostile shell). Everything in the grid is line-of-sight
/// checked, so a tank only perceives what it could actually see.
const GRID_SECTORS: usize = 9;
const GRID_BANDS: usize = 3;
const GRID_CHANNELS: usize = 2;
const GRID_BASE: usize = 52;
const GRID_BAND_EDGES: [f32; 4] = [0.0, 200.0, 420.0, 700.0];

/// Builds the 106-value observation vector for one tank.
///
/// Layout:
///  0      hp / 100
///  1      reload progress (0 ready .. 1 just fired)
///  2      signed forward speed / max speed
///  3,4    body heading sin / cos
///  5,6    turret heading relative to body sin / cos
///  7..15  eight wall proximity rays (every 45 degrees, body frame)
///  15..33 three nearest *visible* enemies, 6 values each:
///         sin(bearing), cos(bearing), distance, radial vel, tangential vel, hp
///  33..45 two most urgent inbound bullets, 6 values each:
///         sin(bearing rel. body), cos(bearing rel. body), distance,
///         closing speed, signed lateral miss distance, time-to-impact
///  45,46  nearest visible enemy's aim alignment on us, its reload readiness
///  47     line of sight to nearest visible enemy is clear
///  48..52 distance to arena edges (nearness)
///  52..106 egocentric vision grid (9 sectors x 3 bands x 2 channels):
///         per cell, enemy hull presence then hostile shell presence,
///         graded by distance inside the band, zero when occluded.
pub fn observe(world: &World, tank: &Tank, out: &mut [f32; INPUTS]) {
    let arena: &Arena = &world.arena;
    out[0] = (tank.hp / 100.0).clamp(0.0, 1.0);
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

    let mut nearest: [(f32, usize); 3] = [(f32::MAX, usize::MAX); 3];
    for (i, other) in world.tanks.iter().enumerate() {
        if i == tank.id || !other.alive {
            continue;
        }
        let to = other.pos - tank.pos;
        let d = to.len();
        if d < 1.0 {
            continue;
        }
        // Perception is line-of-sight limited: hulls behind cover are unseen.
        if arena.ray(tank.pos, to * (1.0 / d), d) < d - 18.0 {
            continue;
        }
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
        let base = 15 + slot * 6;
        if *idx == usize::MAX {
            for k in 0..6 {
                out[base + k] = 0.0;
            }
            out[base + 2] = 1.0;
            out[base + 5] = 0.0;
            continue;
        }
        let other = &world.tanks[*idx];
        let to = other.pos - tank.pos;
        let bearing = wrap_pi(to.angle() - tank.turret_ang);
        let dir = to.normalized();
        let rel_vel = other.vel - tank.vel;
        let radial = rel_vel.dot(dir);
        let tangential = rel_vel.dot(dir.perp());
        out[base] = bearing.sin();
        out[base + 1] = bearing.cos();
        out[base + 2] = clamp01(dist / 700.0);
        out[base + 3] = (radial / 500.0).clamp(-1.0, 1.0);
        out[base + 4] = (tangential / 500.0).clamp(-1.0, 1.0);
        out[base + 5] = clamp01(other.hp / 100.0);
    }

    let mut threats: [(f32, usize); 2] = [(f32::MAX, usize::MAX); 2];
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
        if tti < threats[0].0 {
            threats[1] = threats[0];
            threats[0] = (tti, bi);
        } else if tti < threats[1].0 {
            threats[1] = (tti, bi);
        }
    }
    for slot in 0..2 {
        let base = 33 + slot * 6;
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

    if nearest[0].1 != usize::MAX {
        let other = &world.tanks[nearest[0].1];
        let to_us = tank.pos - other.pos;
        let aim_err = wrap_pi(to_us.angle() - other.turret_ang);
        out[45] = aim_err.cos().max(0.0);
        out[46] = 1.0 - (other.cooldown / FIRE_COOLDOWN).clamp(0.0, 1.0);
        out[47] = 1.0;
    } else {
        out[45] = 0.0;
        out[46] = 0.0;
        out[47] = 0.0;
    }

    out[48] = 1.0 - (tank.pos.x / 450.0).clamp(0.0, 1.0);
    out[49] = 1.0 - ((WORLD_W - tank.pos.x) / 450.0).clamp(0.0, 1.0);
    out[50] = 1.0 - (tank.pos.y / 450.0).clamp(0.0, 1.0);
    out[51] = 1.0 - ((WORLD_H - tank.pos.y) / 450.0).clamp(0.0, 1.0);

    for v in out[GRID_BASE..].iter_mut() {
        *v = 0.0;
    }
    for (i, other) in world.tanks.iter().enumerate() {
        if i == tank.id || !other.alive {
            continue;
        }
        let to = other.pos - tank.pos;
        let d = to.len();
        if d < 1.0 || d > GRID_BAND_EDGES[GRID_BANDS] {
            continue;
        }
        if arena.ray(tank.pos, to * (1.0 / d), d) < d - 18.0 {
            continue;
        }
        mark_grid(out, tank, to.angle(), d, 0);
    }
    for b in world.bullets.iter() {
        if b.owner == tank.id {
            continue;
        }
        let to = b.pos - tank.pos;
        let d = to.len();
        if d < 1.0 || d > GRID_BAND_EDGES[GRID_BANDS] {
            continue;
        }
        if arena.ray(tank.pos, to * (1.0 / d), d) < d - 18.0 {
            continue;
        }
        mark_grid(out, tank, to.angle(), d, 1);
    }
}

/// Writes one perceived entity into the egocentric vision grid, keeping the
/// strongest hit per cell so multiple contacts collapse into one signal.
fn mark_grid(out: &mut [f32; INPUTS], tank: &Tank, world_angle: f32, dist: f32, channel: usize) {
    let bearing = wrap_pi(world_angle - tank.body_ang);
    let sector_w = std::f32::consts::TAU / GRID_SECTORS as f32;
    let sector = (((bearing + std::f32::consts::PI) / sector_w).floor() as isize)
        .clamp(0, GRID_SECTORS as isize - 1) as usize;
    let mut band = GRID_BANDS - 1;
    for b in 0..GRID_BANDS {
        if dist < GRID_BAND_EDGES[b + 1] {
            band = b;
            break;
        }
    }
    let lo = GRID_BAND_EDGES[band];
    let hi = GRID_BAND_EDGES[band + 1];
    let near = 1.0 - ((dist - lo) / (hi - lo)).clamp(0.0, 1.0);
    let value = 0.25 + 0.75 * near;
    let idx = GRID_BASE + (sector * GRID_BANDS + band) * GRID_CHANNELS + channel;
    if value > out[idx] {
        out[idx] = value;
    }
}
