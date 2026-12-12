use crate::arena::{Arena, WORLD_H, WORLD_W};
use crate::math::{clamp01, wrap_pi, Vec2};
use crate::nn::INPUTS;
use crate::tank::{Tank, BULLET_SPEED, FIRE_COOLDOWN, MAX_SPEED};
use crate::world::World;

const ENEMY_VIEW: f32 = 760.0;
const BULLET_VIEW: f32 = 620.0;
const BULLET_TTI: f32 = 1.4;
const WALL_DIRS: usize = 24;
const RADAR_DIRS: usize = 16;

pub const ENEMY_BASE: usize = 31;
pub const THREAT_BASE: usize = 67;

/// Local, partially observable battlefield representation (152 values).
///
/// 0..7    hull, reload, motion and turret state
/// 7..31   24 x 15deg wall/cover rays in the hull frame
/// 31..67  six nearest visible enemies x six values relative to turret
/// 67..103 six most urgent inbound shells x six values relative to hull
/// 103..111 nearest-enemy aim/reload/LOS plus four boundary proximities
/// 111..127 16-sector visible-enemy radar (nearest normalized distance)
/// 127..143 16-sector inbound-projectile warning radar
/// 143..152 lateral velocity, emergency dodge cue and situational counters
///
/// There is no global enemy list, HP leak through walls or privileged reward
/// state in this vector. Opponents must be seen or their shells detected.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::nn::{Brain, HIDDEN, OUTPUTS};
    use crate::rng::Rng;
    use crate::world::Bullet;

    fn two_tank_world() -> World {
        let mut world = World::new(19, 2, 0, 999);
        world.arena.tiles.fill(crate::Tile::Empty);
        world.tanks[0].pos = Vec2::new(160.0, 200.0);
        world.tanks[0].body_ang = 0.0;
        world.tanks[0].turret_ang = 0.0;
        world.tanks[1].pos = Vec2::new(400.0, 200.0);
        world.tanks[1].body_ang = std::f32::consts::PI;
        world.tanks[1].turret_ang = std::f32::consts::PI;
        world
    }

    #[test]
    fn vision_is_occluded_and_raycast() {
        let world = two_tank_world();
        let mut out = [0.0; INPUTS];
        observe(&world, &world.tanks[0], &mut out);
        assert_eq!(out[ENEMY_BASE], 0.0, "nearest visible enemy bearing sin");
        assert!(out[ENEMY_BASE + 1] > 0.99, "enemy is ahead");
        assert_eq!(out[105], 1.0, "clear line of sight");
        assert!(out[146] > 0.0, "one enemy is visible");

        let mut blocked = two_tank_world();
        blocked.arena.set(8, 6, crate::Tile::Steel);
        observe(&blocked, &blocked.tanks[0], &mut out);
        assert_eq!(out[105], 0.0, "steel wall blocks enemy vision");
        assert_eq!(out[103], 0.0, "aim cue cannot leak through walls");
        assert_eq!(out[104], 0.0, "reload cue cannot leak through walls");
        assert_eq!(out[ENEMY_BASE + 2], 1.0, "occluded target has no range");
        assert!(out[8..31].iter().any(|v| *v > 0.0), "wall rays see cover");
        assert_eq!(out[146], 0.0, "occluded enemy is absent from vision");
        assert_eq!(out[148], 0.0, "global enemy count must not leak through fog");

        blocked.tanks[1].pos = Vec2::new(1120.0, 200.0);
        observe(&blocked, &blocked.tanks[0], &mut out);
        assert_eq!(out[103], 0.0, "out-of-range aim cue is hidden");
        assert_eq!(out[104], 0.0, "out-of-range reload cue is hidden");
        assert_eq!(out[105], 0.0, "out-of-range LOS cue is hidden");
        assert_eq!(out[148], 0.0, "out-of-range contacts do not reveal count");
    }

    #[test]
    fn projectile_encoding_is_finite_and_encodes_impact() {
        let mut world = two_tank_world();
        let dir = Vec2::new(1.0, 0.0);
        world.bullets.push(Bullet {
            pos: world.tanks[0].pos - dir * 180.0,
            vel: dir * BULLET_SPEED,
            owner: 1,
            life: 1.0,
            closest: [f32::MAX; 16],
            evaded: [false; 16],
        });
        let mut out = [0.0; INPUTS];
        observe(&world, &world.tanks[0], &mut out);
        let base = THREAT_BASE;
        assert!(out[base + 1] > 0.99);
        assert!(out[base + 4].abs() < 0.01, "direct hit lateral miss");
        assert!(out[base + 5] > 0.1 && out[base + 5] < 0.3);
        assert!(out[147] > 0.0, "threat counter");
        assert!(out.iter().all(|v| v.is_finite()));

        let mut rng = Rng::new(3);
        let brain = Brain::random(&mut rng);
        let mut h = [0.0; HIDDEN];
        let mut o = [0.0; OUTPUTS];
        brain.forward(&out, &mut h, &mut o);
    }
}

#[derive(Clone, Copy)]
struct Contact {
    idx: usize,
    dist: f32,
}

#[derive(Clone, Copy)]
struct Threat {
    idx: usize,
    tti: f32,
    urgency: f32,
    lateral: f32,
    dir: Vec2,
}

pub fn observe(world: &World, tank: &Tank, out: &mut [f32; INPUTS]) {
    out.fill(0.0);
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

    for i in 0..WALL_DIRS {
        let offset = i as f32 * std::f32::consts::TAU / WALL_DIRS as f32;
        let dir = Vec2::from_angle(tank.body_ang + offset);
        let d = arena.ray(tank.pos, dir, 440.0);
        out[7 + i] = 1.0 - (d / 440.0).clamp(0.0, 1.0);
    }

    let mut nearest: Option<Contact> = None;
    let mut visible = [Contact {
        idx: usize::MAX,
        dist: f32::MAX,
    }; 6];
    let mut visible_count = 0usize;
    for (i, other) in world.tanks.iter().enumerate() {
        if i == tank.id || !other.alive {
            continue;
        }
        let to = other.pos - tank.pos;
        let dist = to.len();
        if nearest.map(|n| dist < n.dist).unwrap_or(true) {
            nearest = Some(Contact { idx: i, dist });
        }
        if dist > ENEMY_VIEW || dist < 0.001 {
            continue;
        }
        let dir = to * (1.0 / dist);
        let muzzle = tank.pos + dir * 18.0;
        let seen_dist = arena.ray(muzzle, dir, dist - 18.0);
        if seen_dist < dist - 22.0 {
            continue;
        }
        visible_count += 1;
        let mut slot = 6;
        for k in 0..6 {
            if dist < visible[k].dist {
                slot = k;
                break;
            }
        }
        if slot < 6 {
            for k in (slot + 1..6).rev() {
                visible[k] = visible[k - 1];
            }
            visible[slot] = Contact { idx: i, dist };
        }

        // Enemy radar is built only from visibly raycast contacts.
        let bearing = wrap_pi(to.angle() - tank.body_ang);
        let sector = ((bearing + std::f32::consts::PI) / std::f32::consts::TAU
            * RADAR_DIRS as f32)
            .round() as usize
            % RADAR_DIRS;
        let value = 1.0 - clamp01(dist / ENEMY_VIEW);
        out[111 + sector] = out[111 + sector].max(value);
    }

    for slot in 0..6 {
        let base = ENEMY_BASE + slot * 6;
        let contact = visible[slot];
        if contact.idx == usize::MAX {
            out[base + 2] = 1.0;
            continue;
        }
        let other = &world.tanks[contact.idx];
        let to = other.pos - tank.pos;
        let dist = contact.dist;
        let bearing = wrap_pi(to.angle() - tank.turret_ang);
        let dir = to * (1.0 / dist);
        let rel_vel = other.vel - tank.vel;
        out[base] = bearing.sin();
        out[base + 1] = bearing.cos();
        out[base + 2] = clamp01(dist / ENEMY_VIEW);
        out[base + 3] = (rel_vel.dot(dir) / 500.0).clamp(-1.0, 1.0);
        out[base + 4] = (rel_vel.dot(dir.perp()) / 500.0).clamp(-1.0, 1.0);
        out[base + 5] = clamp01(other.hp / 100.0);
    }

    let mut threats = [Threat {
        idx: usize::MAX,
        tti: f32::MAX,
        urgency: 0.0,
        lateral: 0.0,
        dir: Vec2::ZERO,
    }; 6];
    let mut threat_count = 0usize;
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
        if !(0.0..BULLET_TTI).contains(&tti) {
            continue;
        }
        let lateral = to_tank.dot(dir.perp());
        let miss = lateral.abs();
        if miss > 150.0 {
            continue;
        }
        let urgency = (1.0 - tti / BULLET_TTI) * (1.0 - miss / 150.0);
        threat_count += 1;

        let bearing = wrap_pi(to_tank.angle() - tank.body_ang);
        let sector = ((bearing + std::f32::consts::PI) / std::f32::consts::TAU
            * RADAR_DIRS as f32)
            .round() as usize
            % RADAR_DIRS;
        out[127 + sector] = out[127 + sector].max(urgency.clamp(0.0, 1.0));

        let mut slot = 6;
        for k in 0..6 {
            if urgency > threats[k].urgency {
                slot = k;
                break;
            }
        }
        if slot < 6 {
            for k in (slot + 1..6).rev() {
                threats[k] = threats[k - 1];
            }
            threats[slot] = Threat {
                idx: bi,
                tti,
                urgency,
                lateral,
                dir,
            };
        }
    }

    for slot in 0..6 {
        let base = THREAT_BASE + slot * 6;
        let threat = threats[slot];
        if threat.idx == usize::MAX {
            out[base + 2] = 1.0;
            out[base + 5] = 1.0;
            continue;
        }
        let b = &world.bullets[threat.idx];
        let to_tank = tank.pos - b.pos;
        let dist = to_tank.len();
        let speed = b.vel.len().max(1.0);
        let bearing = wrap_pi(to_tank.angle() - tank.body_ang);
        out[base] = bearing.sin();
        out[base + 1] = bearing.cos();
        out[base + 2] = clamp01(dist / BULLET_VIEW);
        out[base + 3] = (speed / BULLET_SPEED).clamp(0.0, 1.0);
        out[base + 4] = (threat.lateral / 120.0).clamp(-1.0, 1.0);
        out[base + 5] = clamp01(threat.tti / BULLET_TTI);
    }

    if let Some(contact) = nearest {
        let other = &world.tanks[contact.idx];
        let to_us = tank.pos - other.pos;
        let aim_err = wrap_pi(to_us.angle() - other.turret_ang);
        out[103] = aim_err.cos().max(0.0);
        out[104] = 1.0 - (other.cooldown / FIRE_COOLDOWN).clamp(0.0, 1.0);
        let dist = contact.dist;
        let dir = to_us * (-1.0 / dist.max(0.001));
        let los = arena.ray(tank.pos + dir * 18.0, dir, dist - 18.0);
        out[105] = if los > dist - 40.0 { 1.0 } else { 0.0 };
        if out[105] == 0.0 {
            // Do not expose aim or reload state for an occluded target.
            out[103] = 0.0;
            out[104] = 0.0;
        }
    }

    out[107] = 1.0 - (tank.pos.x / 450.0).clamp(0.0, 1.0);
    out[108] = 1.0 - ((WORLD_W - tank.pos.x) / 450.0).clamp(0.0, 1.0);
    out[109] = 1.0 - (tank.pos.y / 450.0).clamp(0.0, 1.0);
    out[110] = 1.0 - ((WORLD_H - tank.pos.y) / 450.0).clamp(0.0, 1.0);

    let body_right = Vec2::from_angle(tank.body_ang + std::f32::consts::FRAC_PI_2);
    let right_speed = tank.vel.dot(body_right);
    out[143] = (right_speed / MAX_SPEED).clamp(-1.0, 1.0);
    if threats[0].idx != usize::MAX {
        let t = threats[0];
        out[144] = clamp01(t.tti / BULLET_TTI);
        let perp = t.dir.perp();
        let mut sign = if t.lateral.abs() > 2.0 {
            t.lateral.signum()
        } else if right_speed.abs() > 5.0 {
            right_speed.signum()
        } else {
            // Choose the side with actual room, not a coin flip into a wall.
            let left_clear = arena.ray(tank.pos, -perp, 150.0);
            let right_clear = arena.ray(tank.pos, perp, 150.0);
            if right_clear >= left_clear { 1.0 } else { -1.0 }
        };
        let left_clear = arena.ray(tank.pos, -perp * sign, 130.0);
        let other_clear = arena.ray(tank.pos, perp * -sign, 130.0);
        if left_clear < 48.0 && other_clear > left_clear + 25.0 {
            sign = -sign;
        }
        out[145] = (perp * sign).dot(body_right).clamp(-1.0, 1.0);
    } else {
        out[144] = 1.0;
    }
    out[146] = clamp01(visible_count as f32 / 6.0);
    out[147] = clamp01(threat_count as f32 / 8.0);
    out[148] = clamp01(world.tanks.iter().filter(|t| t.alive && t.id != tank.id).count() as f32 / 7.0);
    // Reserved normalized health urgency makes low-HP retreat easy to learn.
    out[151] = 1.0 - out[0];
}
