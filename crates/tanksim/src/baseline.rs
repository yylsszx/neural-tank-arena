use crate::math::{wrap_pi, Vec2};
use crate::tank::{
    Control, Tank, BULLET_SPEED, BULLET_DAMAGE, MAX_SPEED,
};
use crate::world::World;

/// A small hand-coded sparring partner used only while training the neural
/// population. It is deliberately competent: it tracks with lead, keeps range,
/// and avoids walls. The shipped game contains only neural tanks.
pub fn scripted_control(world: &World, id: usize) -> Control {
    let tank: &Tank = &world.tanks[id];
    if !tank.alive {
        return Control::IDLE;
    }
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
            steer: 0.4,
            turret: 0.3,
            fire: false,
        };
    };
    let enemy = &world.tanks[eid];
    let to = enemy.pos - tank.pos;
    let dist = to.len().max(0.001);

    // Aim with simple linear lead.
    let travel = dist / BULLET_SPEED;
    let aim = enemy.pos + enemy.vel * (travel * 0.8);
    let desired = (aim - tank.pos).angle();
    let aim_err = wrap_pi(desired - tank.turret_ang);
    let turret = (aim_err * 2.7).clamp(-1.0, 1.0);
    let fire = aim_err.abs() < 0.075 && dist < 660.0 && dist > 45.0;

    let bearing = wrap_pi(to.angle() - tank.body_ang);
    let mut steer = (bearing * 2.1).clamp(-1.0, 1.0);
    let mut throttle: f32 = if dist > 330.0 {
        1.0
    } else if dist < 185.0 {
        -0.75
    } else {
        0.35
    };

    let fwd = world
        .arena
        .ray(tank.pos, Vec2::from_angle(tank.body_ang), 190.0);
    let left = world
        .arena
        .ray(tank.pos, Vec2::from_angle(tank.body_ang - 0.95), 190.0);
    let right = world
        .arena
        .ray(tank.pos, Vec2::from_angle(tank.body_ang + 0.95), 190.0);
    if fwd < 70.0 {
        throttle = -0.2;
        steer = if left > right { 1.0 } else { -1.0 };
    } else if fwd < 125.0 {
        steer += if left > right { 0.55 } else { -0.55 };
        throttle = 0.55;
    }

    let margin = 110.0;
    let near_edge = tank.pos.x < margin
        || tank.pos.y < margin
        || tank.pos.x > crate::arena::WORLD_W - margin
        || tank.pos.y > crate::arena::WORLD_H - margin;
    if near_edge {
        let center = Vec2::new(crate::arena::WORLD_W * 0.5, crate::arena::WORLD_H * 0.5);
        let to_center = (center - tank.pos).angle();
        let e = wrap_pi(to_center - tank.body_ang);
        steer = (steer * 0.25 + e.clamp(-1.0, 1.0) * 1.6).clamp(-1.0, 1.0);
        throttle = throttle.max(0.45);
    }

    // If the enemy is close and the shot line is clear, stop wobbling.
    if fire && dist < 300.0 {
        throttle *= 0.5;
    }
    let _ = BULLET_DAMAGE;
    let _ = MAX_SPEED;

    Control {
        throttle: throttle.clamp(-1.0, 1.0),
        steer: steer.clamp(-1.0, 1.0),
        turret,
        fire,
    }
}
