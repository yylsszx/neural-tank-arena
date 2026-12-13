use crate::arena::{Tile, WORLD_H, WORLD_W};
use crate::math::{wrap_pi, Vec2};
use crate::sensors::{enemy_sight, Sight, BULLET_VIEW};
use crate::tank::{Control, Tank, BULLET_SPEED, FIRE_COOLDOWN, MAX_SPEED, SKILL_COUNT};
use crate::world::World;

/// A hand-coded tactical sparring partner used only while training, and as
/// the "TACTICAL" / "HYBRID" driver brain in the shipped game. It aims
/// with lead, holds a preferred engagement band, circle-strafes, breaks
/// perpendicular to incoming shells, keeps out of water and off hard cover,
/// retreats into tall grass when badly hurt, and lurks in grass ambushes
/// when healthy and unseen. It also times the five combat skills: dashes
/// out of shell lines, shields against aimed loaded guns, repairs when
/// disengaged, smokes when pressed at low health and EMPs crowds. Like
/// the neural policy it only reacts to enemies it can actually see
/// (turret cone + occlusion, grass and smoke included) and shells that are
/// perceived within the cone.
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
        if enemy_sight(
            arena,
            &world.smokes,
            world.tuning.smoke_radius,
            tank,
            other,
        ) == Sight::Blind
        {
            continue;
        }
        let d = (other.pos - tank.pos).len();
        if d < nearest_d {
            nearest_d = d;
            nearest = Some(i);
        }
    }
    let self_in_grass = matches!(
        arena.get((tank.pos.x / 32.0) as i32, (tank.pos.y / 32.0) as i32),
        Tile::Grass,
    );
    let Some(eid) = nearest else {
        // Nothing visible. Hidden and healthy? Sit in the meadow and wait for
        // someone to walk into the kill zone (ambush discipline).
        if self_in_grass && tank.hp > 55.0 {
            return Control {
                throttle: 0.0,
                steer: 0.0,
                turret: 0.55,
                fire: false,
                skills: [false; SKILL_COUNT],
            };
        }
        // Otherwise scan with hull and turret while drifting towards the
        // arena centre so contacts get re-acquired quickly.
        let center = Vec2::new(WORLD_W * 0.5, WORLD_H * 0.5);
        let to_c = center - tank.pos;
        let want = wrap_pi(to_c.angle() + (id as f32 * 0.6).sin() * 0.35);
        let err = wrap_pi(want - tank.body_ang);
        let steer = (err * 2.2).clamp(-1.0, 1.0);
        let turret = 0.85;
        let fwd = arena.ray_tank(tank.pos, Vec2::from_angle(tank.body_ang), 200.0);
        let throttle = if fwd < 70.0 { -0.45 } else { 0.55 };
        return Control {
            throttle,
            steer,
            turret,
            fire: false,
            skills: [false; SKILL_COUNT],
        };
    };
    let enemy = &world.tanks[eid];
    let to = enemy.pos - tank.pos;
    let dist = to.len().max(0.001);
    let bearing = wrap_pi(to.angle() - tank.body_ang);

    // Is the contact's gun pointed at us and loaded? (used by skill timing)
    let enemy_aim_at_me = wrap_pi((tank.pos - enemy.pos).angle() - enemy.turret_ang);
    let aimed_at = enemy_aim_at_me.abs() < 0.20 && enemy.cooldown < 0.25 && dist < 560.0;

    // Turret: lead the target and fire when the shot line is clear.
    let travel = dist / BULLET_SPEED;
    let aim = enemy.pos + enemy.vel * (travel * 0.85);
    let aim_err = wrap_pi((aim - tank.pos).angle() - tank.turret_ang);
    let turret = (aim_err * 2.8).clamp(-1.0, 1.0);
    let line_clear = {
        let d = arena.ray_bullet(
            tank.pos + Vec2::from_angle(tank.turret_ang) * 20.0,
            Vec2::from_angle(tank.turret_ang),
            dist,
        );
        d > dist - 18.0
    };
    let fire = aim_err.abs() < 0.06 && dist < 640.0 && dist > 40.0 && line_clear;

    // The most urgent incoming shell, if any.
    let threat = nearest_threat(world, tank);
    let mut throttle;
    let mut steer;
    let mut desired: Option<f32> = None;
    let mut urgency = 0.0f32;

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
        // Hard wall/edge avoidance: find the side with more clearance. Water
        // counts as an obstacle for hulls, grass does not.
        let fwd = arena.ray_tank(tank.pos, Vec2::from_angle(tank.body_ang), 240.0);
        if fwd < 95.0 {
            let left = arena.ray_tank(tank.pos, Vec2::from_angle(tank.body_ang - 0.7853982), 240.0)
                + arena.ray_tank(tank.pos, Vec2::from_angle(tank.body_ang - 1.5707964), 240.0);
            let right = arena.ray_tank(tank.pos, Vec2::from_angle(tank.body_ang + 0.7853982), 240.0)
                + arena.ray_tank(tank.pos, Vec2::from_angle(tank.body_ang + 1.5707964), 240.0);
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

    // --- terrain tactics ----------------------------------------------------
    // Ambush: healthy, hull hidden in tall grass and the contact is still
    // far - slow down, stay in the meadow, keep the gun on the approach.
    if self_in_grass && tank.hp > 60.0 && dist > 420.0 {
        throttle = throttle.min(0.18);
    }
    // Retreat into cover: when badly hurt and a grass patch is nearby, bias
    // the escape direction towards it.
    if tank.hp < 40.0 {
        if let Some(g) = nearest_grass(arena, tank.pos, 560.0) {
            let e = wrap_pi((g - tank.pos).angle() - tank.body_ang);
            steer = (steer * 0.3 + e.clamp(-1.0, 1.0) * 1.7).clamp(-1.0, 1.0);
        }
    }

    let _ = FIRE_COOLDOWN;
    let _ = MAX_SPEED;
    let skills = tactical_skills(world, id, threat, dist, aimed_at);
    Control {
        throttle: throttle.clamp(-1.0, 1.0),
        steer: steer.clamp(-1.0, 1.0),
        turret,
        fire,
        skills,
    }
}

/// Skill triggers for the tactical brain: dash out of shell lines, shield
/// aimed shots, repair when disengaged and hurt, smoke when pressed, EMP
/// close crowds. Inputs are the tank's own state plus the context the
/// movement brain already computed (nearest perceived shell threat,
/// distance to the contact, whether an aimed loaded gun is tracking us).
fn tactical_skills(
    world: &World,
    id: usize,
    threat: Option<(f32, f32, Vec2, f32)>,
    dist: f32,
    aimed_at: bool,
) -> [bool; SKILL_COUNT] {
    let t: &Tank = &world.tanks[id];
    let mut s = [false; SKILL_COUNT];
    if !t.alive {
        return s;
    }
    let hp_frac = t.hp / crate::tank::hp_cap(t.role);
    // DASH: a shell is about to land on the hull, or we are low and rushed.
    if t.skill_cd[0] <= 0.0 {
        if let Some((tti, lateral, _, bdist)) = threat {
            if tti < 0.55 && lateral.abs() < 60.0 && bdist < 440.0 {
                s[0] = true;
            }
        }
        if hp_frac < 0.28 && dist < 320.0 {
            s[0] = true;
        }
    }
    // SHIELD: an aimed, loaded gun at fighting range.
    if t.skill_cd[1] <= 0.0 && aimed_at && dist < 520.0 {
        s[1] = true;
    }
    // REPAIR: hurt, and either disengaged or nobody has a bead on us.
    if t.skill_cd[2] <= 0.0 && hp_frac < 0.45 && (dist > 430.0 || !aimed_at) {
        s[2] = true;
    }
    // SMOKE: being pressed at low health, regardless of who is aiming.
    if t.skill_cd[3] <= 0.0 && hp_frac < 0.55 && dist < 480.0 {
        s[3] = true;
    }
    // EMP: crowd control at close quarters (freeze, then finish).
    if t.skill_cd[4] <= 0.0 && dist < 200.0 {
        s[4] = true;
    }
    s
}

/// Centre of the nearest grass tile group within `radius` of `from`.
fn nearest_grass(arena: &crate::arena::Arena, from: Vec2, radius: f32) -> Option<Vec2> {
    let tx = (from.x / 32.0) as i32;
    let ty = (from.y / 32.0) as i32;
    let span = (radius / 32.0) as i32;
    let mut best: Option<(f32, Vec2)> = None;
    for dy in -span..=span {
        for dx in -span..=span {
            let x = tx + dx;
            let y = ty + dy;
            if x <= 0 || y <= 0 || x >= crate::arena::MAP_W as i32 - 1 || y >= crate::arena::MAP_H as i32 - 1 {
                continue;
            }
            if arena.get(x, y) != Tile::Grass {
                continue;
            }
            let p = Vec2::new((x as f32 + 0.5) * 32.0, (y as f32 + 0.5) * 32.0);
            let d = p.dist(from);
            if best.map(|(bd, _)| d < bd).unwrap_or(true) {
                best = Some((d, p));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Returns (time-to-impact, signed lateral miss distance, bullet direction,
/// distance) for the most urgent *perceived* inbound shell. Perception uses
/// the same cone + occlusion rules as the policy's sensors.
fn nearest_threat(world: &World, tank: &Tank) -> Option<(f32, f32, Vec2, f32)> {
    let mut best: Option<(f32, f32, Vec2, f32)> = None;
    for b in world.bullets.iter() {
        if b.owner == tank.id {
            continue;
        }
        let to_tank = tank.pos - b.pos;
        let dist = to_tank.len();
        if dist > BULLET_VIEW || dist < 1.0 {
            continue;
        }
        let bearing = wrap_pi(to_tank.angle() - tank.turret_ang).abs();
        if bearing > crate::sensors::PERIPH_HALF {
            continue;
        }
        if world.los_blocked(b.pos, tank.pos) {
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
