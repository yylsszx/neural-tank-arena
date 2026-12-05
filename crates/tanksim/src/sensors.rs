use crate::arena::{Arena, WORLD_H, WORLD_W};
use crate::math::{clamp01, wrap_pi, Vec2};
use crate::nn::INPUTS;
use crate::tank::{Tank, BULLET_SPEED, MAX_SPEED};
use crate::world::World;

/// Builds the 37-value observation vector for one tank.
///
/// Layout:
///  0      hp / 100
///  1      reload progress (0 ready .. 1 just fired)
///  2      signed forward speed / max speed
///  3,4    body heading sin / cos
///  5,6    turret heading relative to body sin / cos
///  7..11  wall proximity (front, left, back, right)
///  11..29 three nearest enemies, 6 values each:
///         sin(bearing), cos(bearing), distance, radial vel, tangential vel, hp
///  29..33 nearest incoming bullet: sin(bearing), cos(bearing), distance, closing speed
///  33..37 distance to arena edges (nearness)
pub fn observe(world: &World, tank: &Tank, out: &mut [f32; INPUTS]) {
    let arena: &Arena = &world.arena;
    out[0] = (tank.hp / 100.0).clamp(0.0, 1.0);
    out[1] = clamp01(tank.cooldown / crate::tank::FIRE_COOLDOWN);
    let forward = tank.vel.dot(Vec2::from_angle(tank.body_ang));
    out[2] = (forward / MAX_SPEED).clamp(-1.0, 1.0);
    out[3] = tank.body_ang.sin();
    out[4] = tank.body_ang.cos();
    let turret_rel = wrap_pi(tank.turret_ang - tank.body_ang);
    out[5] = turret_rel.sin();
    out[6] = turret_rel.cos();

    // Wall proximity rays in the body frame.
    for (i, offset) in [0.0f32, 1.5707964, 3.1415927, -1.5707964].iter().enumerate() {
        let dir = Vec2::from_angle(tank.body_ang + offset);
        let d = arena.ray(tank.pos, dir, 300.0);
        out[7 + i] = 1.0 - (d / 300.0).clamp(0.0, 1.0);
    }

    // Three nearest enemies.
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
        let base = 11 + slot * 6;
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

    // Nearest inbound bullet.
    let mut best: Option<(f32, Vec2, f32)> = None;
    for b in world.bullets.iter() {
        if b.owner == tank.id {
            continue;
        }
        let to_tank = tank.pos - b.pos;
        let dist = to_tank.len();
        if dist > 480.0 || dist < 1.0 {
            continue;
        }
        let closing = b.vel.dot(to_tank.normalized());
        if closing <= 20.0 {
            continue;
        }
        let tti = dist / closing;
        if best.map(|(t, _, _)| tti < t).unwrap_or(true) {
            best = Some((tti, to_tank, closing));
        }
    }
    if let Some((_, to_tank, closing)) = best {
        let dist = to_tank.len();
        let bearing = wrap_pi(to_tank.angle() - tank.body_ang);
        out[29] = bearing.sin();
        out[30] = bearing.cos();
        out[31] = clamp01(dist / 480.0);
        out[32] = (closing / BULLET_SPEED).clamp(0.0, 1.0);
    } else {
        out[29] = 0.0;
        out[30] = 0.0;
        out[31] = 1.0;
        out[32] = 0.0;
    }

    out[33] = 1.0 - (tank.pos.x / 450.0).clamp(0.0, 1.0);
    out[34] = 1.0 - ((WORLD_W - tank.pos.x) / 450.0).clamp(0.0, 1.0);
    out[35] = 1.0 - (tank.pos.y / 450.0).clamp(0.0, 1.0);
    out[36] = 1.0 - ((WORLD_H - tank.pos.y) / 450.0).clamp(0.0, 1.0);
}
