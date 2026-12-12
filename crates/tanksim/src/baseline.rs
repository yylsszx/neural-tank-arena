use crate::arena::{WORLD_H, WORLD_W};
use crate::math::{wrap_pi, Vec2};
use crate::tank::{Control, Tank, BULLET_SPEED, FIRE_COOLDOWN, MAX_SPEED};
use crate::world::World;

/// A hand-coded tactical sparring partner used only while training. It aims
/// with lead, holds a preferred engagement band, circle-strafes, breaks
/// perpendicular to incoming shells, uses walls for clearance and retreats
/// when badly damaged. The shipped game contains only neural tanks.
pub fn scripted_control(world: &World, id: usize) -> Control {
    let tank: &Tank = &world.tanks[id];
    if !tank.alive {
        return Control::IDLE;
    }
    let arena = &world.arena;
    let mut nearest: Option<usize> = None;
    let mut nearest_d = f32::MAX;
    for (i, other) in world.tanks.iter().enumerate() {
        if i == id || !other.alive {
            continue;
        }
        let d = (other.pos - tank.pos).len();
        if d < nearest_d {
            nearest_d = d;
            nearest = Some(i);
        }
    }
    let Some(eid) = nearest else {
        return Control {
            throttle: 0.0,
            steer: 0.45,
            turret: 0.3,
            fire: false,
        };
    };
    let enemy = &world.tanks[eid];
    let to = enemy.pos - tank.pos;
    let dist = to.len().max(0.001);
    let bearing = wrap_pi(to.angle() - tank.body_ang);

    // Turret: lead the target and fire when the shot line is clear.
    let travel = dist / BULLET_SPEED;
    let aim = enemy.pos + enemy.vel * (travel * 0.85);
    let aim_err = wrap_pi((aim - tank.pos).angle() - tank.turret_ang);
    let turret = (aim_err * 2.8).clamp(-1.0, 1.0);
    let line_clear = {
        let d = arena.ray(
            tank.pos + Vec2::from_angle(tank.turret_ang) * 20.0,
            Vec2::from_angle(tank.turret_ang),
            dist,
        );
        d > dist - 18.0
    };
    let fire = aim_err.abs() < 0.06 && dist < 640.0 && dist > 40.0 && line_clear;

    // The most urgent incoming shell, if any. Movement intent is assembled
    // below, after immediate projectile evasion has had first priority.
    let threat = nearest_threat(world, tank);
    let exposed = if nearest_d < 610.0 {
        let to_enemy = to * (1.0 / dist);
        arena.ray(tank.pos + to_enemy * 18.0, to_enemy, dist - 18.0) > dist - 40.0
    } else {
        false
    };
    let enemy_aim = wrap_pi((tank.pos - enemy.pos).angle() - enemy.turret_ang);
    let aimed = exposed && enemy_aim.abs() < 0.24;
    let incoming = threat.is_some();
    let danger = aimed || incoming || (exposed && enemy.cooldown < 0.16);

    let mut throttle;
    let mut steer;
    let mut desired: Option<f32> = None;
    let mut urgency = 0.0f32;

    // Break line of sight under aimed fire when no shell requires an
    // immediate perpendicular dodge. Candidate cover is tested by raycast.
    if danger && threat.is_none() {
        let mut best_cover: Option<(f32, Vec2)> = None;
        for k in 0..16 {
            let angle = tank.body_ang + k as f32 * std::f32::consts::TAU / 16.0;
            let dir = Vec2::from_angle(angle);
            let reach = arena.ray(tank.pos, dir, 310.0);
            if reach < 55.0 {
                continue;
            }
            let safe = reach.min(220.0);
            let probe = tank.pos + dir * safe;
            let probe_to_enemy = enemy.pos - probe;
            let pd = probe_to_enemy.len().max(0.001);
            let pdir = probe_to_enemy / pd;
            let visible = arena.ray(probe + pdir * 18.0, pdir, pd - 18.0) > pd - 38.0;
            let cover_score = if visible { -90.0 } else { 150.0 + safe * 0.35 }
                - (1.0 - dir.dot(to * (1.0 / dist))) * 18.0;
            if best_cover
                .map(|(score, _)| cover_score > score)
                .unwrap_or(true)
            {
                best_cover = Some((cover_score, dir));
            }
        }
        if let Some((score, dir)) = best_cover {
            if score > 70.0 {
                desired = Some(dir.angle());
                urgency = 0.85;
            }
        }
    }

    if let Some((tti, lateral, bdir, bdist)) = threat {
        if tti < 0.85 && lateral.abs() < 80.0 && bdist < 500.0 {
            let perp = bdir.perp();
            let sign = if lateral.abs() > 4.0 {
                lateral.signum()
            } else if bearing >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let esc = perp * sign;
            desired = Some(esc.angle());
            urgency = (1.0 - tti / 0.85).clamp(0.0, 1.0) * (1.0 - lateral.abs() / 80.0);
        }
    }

    if desired.is_none() {
        if tank.hp < 42.0 {
            // Disengage at low health but keep the gun on target.
            desired =
                Some((tank.pos - enemy.pos).angle() + if bearing >= 0.0 { 0.35 } else { -0.35 });
            urgency = 0.35;
        } else if dist > 430.0 {
            desired = Some(to.angle());
        } else if dist < 165.0 {
            desired =
                Some((tank.pos - enemy.pos).angle() + if bearing >= 0.0 { 0.6 } else { -0.6 });
            urgency = 0.4;
        } else {
            // Circle-strafe: orbit the enemy while reloading. Switch orbit
            // direction by unit so the pack does not collapse onto one line.
            let side = if bearing >= 0.0 { 1.0 } else { -1.0 };
            let mut heading = to.angle() + side * 1.18;
            let enemy_aim = wrap_pi((tank.pos - enemy.pos).angle() - enemy.turret_ang);
            let aimed = enemy_aim.abs() < 0.16 && enemy.cooldown < 0.12;
            if aimed {
                heading += side * 0.35;
                urgency = 0.35;
            }
            // Stop-and-shoot: settle the hull when the gun is loaded and nearly
            // on target, but keep orbiting hard while reloading or under aim.
            if tank.cooldown > 0.12 {
                urgency = urgency.max(0.45);
            } else if aim_err.abs() < 0.10 && !aimed {
                urgency = urgency.min(0.10);
            }
            desired = Some(heading);
        }
    }

    if let Some(want) = desired {
        let err = wrap_pi(want - tank.body_ang);
        steer = (err * 2.6).clamp(-1.0, 1.0);
        let align = err.cos().max(0.0);
        let base = if urgency < 0.12 {
            0.34
        } else if urgency < 0.42 {
            0.62
        } else {
            1.0
        };
        throttle = base * (0.45 + 0.55 * align);
        if urgency > 0.75 {
            throttle = 1.0;
        }
        // Hard wall/edge avoidance: find the side with more clearance.
        // Only the eight body-frame rays exposed to the policy are used here.
        let fwd = arena.ray(tank.pos, Vec2::from_angle(tank.body_ang), 240.0);
        if fwd < 95.0 {
            let left = arena.ray(tank.pos, Vec2::from_angle(tank.body_ang - 0.7853982), 240.0)
                + arena.ray(tank.pos, Vec2::from_angle(tank.body_ang - 1.5707964), 240.0);
            let right = arena.ray(tank.pos, Vec2::from_angle(tank.body_ang + 0.7853982), 240.0)
                + arena.ray(tank.pos, Vec2::from_angle(tank.body_ang + 1.5707964), 240.0);
            steer = if left > right { 1.0 } else { -1.0 };
            throttle = if fwd < 48.0 { -0.5 } else { 0.45 };
        }
        let margin = 105.0;
        if tank.pos.x < margin
            || tank.pos.y < margin
            || tank.pos.x > WORLD_W - margin
            || tank.pos.y > WORLD_H - margin
        {
            let center = Vec2::new(WORLD_W * 0.5, WORLD_H * 0.5);
            let e = wrap_pi((center - tank.pos).angle() - tank.body_ang);
            steer = (steer * 0.2 + e.clamp(-1.0, 1.0) * 1.8).clamp(-1.0, 1.0);
            throttle = throttle.max(0.55);
        }
    } else {
        steer = (bearing * 2.0).clamp(-1.0, 1.0);
        throttle = if dist > 340.0 { 0.9 } else { 0.3 };
    }

    // If we are about to fire at close range, settle slightly.
    if fire && dist < 280.0 && urgency < 0.2 {
        throttle *= 0.7;
    }

    let _ = FIRE_COOLDOWN;
    let _ = MAX_SPEED;
    Control {
        throttle: throttle.clamp(-1.0, 1.0),
        steer: steer.clamp(-1.0, 1.0),
        turret,
        fire,
    }
}

/// Returns (time-to-impact, signed lateral miss distance, bullet direction,
/// distance) for the most urgent inbound shell.
fn nearest_threat(world: &World, tank: &Tank) -> Option<(f32, f32, Vec2, f32)> {
    let mut best: Option<(f32, f32, Vec2, f32)> = None;
    for b in world.bullets.iter() {
        if b.owner == tank.id {
            continue;
        }
        let to_tank = tank.pos - b.pos;
        let dist = to_tank.len();
        if dist > 500.0 || dist < 1.0 {
            continue;
        }
        let speed = b.vel.len().max(1.0);
        let dir = b.vel * (1.0 / speed);
        if b.vel.dot(to_tank.normalized()) <= 30.0 {
            continue;
        }
        let tti = to_tank.dot(dir) / speed;
        if tti <= 0.0 || tti > 0.9 {
            continue;
        }
        let lateral = to_tank.dot(dir.perp());
        if best.map(|(t, _, _, _)| tti < t).unwrap_or(true) {
            best = Some((tti, lateral, dir, dist));
        }
    }
    best
}
