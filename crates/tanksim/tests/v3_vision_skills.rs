//! Regression tests for the v3 sensor layout, tiered vision and skill system.

use tanksim::nn::{INPUTS, OUTPUTS};
use tanksim::sensors::{enemy_sight, Sight};
use tanksim::*;

/// Search the map for an open pair of points `dist` apart with a clear line
/// of sight, park the two tanks on them facing each other, and return their
/// indices. This makes the tests independent of the procedural map layout.
fn place_pair(w: &mut World, dist: f32) {
    let mut best: Option<(Vec2, Vec2)> = None;
    let mut fallback: Option<Vec2> = None;
    for y in (80..(WORLD_H as i32 - 80)).step_by(32) {
        for x in (80..(WORLD_W as i32 - 80)).step_by(32) {
            let a = Vec2::new(x as f32, y as f32);
            if w.arena.solid_at(a.x, a.y) {
                continue;
            }
            fallback = Some(a);
            for k in 0..8u32 {
                let dir = k as f32 * std::f32::consts::TAU / 8.0;
                let b = a + Vec2::from_angle(dir) * dist;
                if b.x < 24.0 || b.y < 24.0 || b.x > WORLD_W - 24.0 || b.y > WORLD_H - 24.0 {
                    continue;
                }
                if w.arena.solid_at(b.x, b.y) {
                    continue;
                }
                if !w.los_blocked(a, b) {
                    best = Some((a, b));
                    break;
                }
            }
            if best.is_some() {
                break;
            }
        }
        if best.is_some() {
            break;
        }
    }
    let (a, b) = best.or_else(|| {
        // Extremely defensive fallback: same point twice (tests that need
        // LOS will simply fail loudly, which is what we want).
        fallback.map(|a| (a, a))
    }).expect("no open ground on this map at all");
    w.tanks[0].pos = a;
    w.tanks[1].pos = b;
    w.tanks[0].body_ang = (b - a).angle();
    w.tanks[0].turret_ang = (b - a).angle();
    w.tanks[1].body_ang = (a - b).angle();
    w.tanks[1].turret_ang = (a - b).angle();
}

fn world_with_two(dist: f32) -> World {
    let mut w = World::new(0xAB12_34CD, 2, 2, 9999);
    w.round_duration = 1000.0;
    w.round_time = 1000.0;
    w.smokes.clear();
    place_pair(&mut w, dist);
    w
}

#[test]
fn dims_are_v3() {
    assert_eq!(INPUTS, 68);
    assert_eq!(OUTPUTS, 9);
    assert_eq!(PARAMS, 68 * 96 + 96 + 96 * 9 + 9);
}

#[test]
fn fovea_sees_full_detail() {
    let w = world_with_two(150.0);
    assert_eq!(enemy_sight(&w, &w.tanks[0], &w.tanks[1]), Sight::Fovea);
    let mut obs = [0.0f32; INPUTS];
    w.observe_tank(0, &mut obs);
    // Enemy slot 0 must carry non-zero bearing data in the fovea.
    assert!(obs[25].abs() + obs[26].abs() > 0.05, "fovea slot is empty");
    assert!(obs[63] > 0.5, "contact flag must be set");
    // Full detail: distance below 1 and hp visible.
    assert!(obs[27] > 0.0 && obs[27] < 1.0);
    assert!(obs[30] > 0.9, "enemy hp should read full");
}

#[test]
fn behind_is_blind() {
    let mut w = world_with_two(150.0);
    // Point turret directly away from the enemy.
    let away = (w.tanks[1].pos - w.tanks[0].pos).angle() + std::f32::consts::PI;
    w.tanks[0].turret_ang = away;
    w.tanks[0].body_ang = away;
    let mut obs = [0.0f32; INPUTS];
    w.observe_tank(0, &mut obs);
    assert_eq!(enemy_sight(&w, &w.tanks[0], &w.tanks[1]), Sight::Blind);
    assert!(
        obs[25].abs() < 1e-6 && obs[26].abs() < 1e-6,
        "blind slot leaked data"
    );
    assert!(obs[63] < 1e-6, "no contact expected while blind");
}

#[test]
fn peripheral_band_is_coarse() {
    let mut w = world_with_two(150.0);
    // Rotate the turret 100 degrees off the direct line: inside the ±140°
    // peripheral band but outside the ±70° fovea.
    let direct = (w.tanks[1].pos - w.tanks[0].pos).angle();
    w.tanks[0].turret_ang = direct + 1.7453; // ~100 degrees off
    assert_eq!(enemy_sight(&w, &w.tanks[0], &w.tanks[1]), Sight::Periphery);
    let mut obs = [0.0f32; INPUTS];
    w.observe_tank(0, &mut obs);
    assert!(obs[25].abs() + obs[26].abs() > 0.05, "periphery should see a bearing");
    // Velocities and hp must be zeroed in the periphery.
    assert!(obs[28].abs() < 1e-6 && obs[29].abs() < 1e-6);
    assert!(obs[30].abs() < 1e-6, "periphery must not read enemy hp");
}

#[test]
fn skills_activate_and_take_effect() {
    let mut w = world_with_two(150.0);
    // Drop the victim to half health so repair has room to heal.
    w.tanks[0].hp = 60.0;
    w.tanks[0].control = Control {
        throttle: 0.0,
        steer: 0.0,
        turret: 0.0,
        fire: false,
        skills: [true; SKILL_COUNT],
    };
    w.tanks[1].control = Control::IDLE;
    // First tick: skills activate (timers start). Second tick: effects apply.
    w.step(TICK);
    for k in 0..SKILL_COUNT {
        assert!(w.tanks[0].skill_cd[k] > 0.0, "skill {k} did not start cooldown");
        assert!(w.tanks[0].skill_t[k] > 0.0, "skill {k} did not activate");
    }
    let hp_after_activation = w.tanks[0].hp;
    w.step(TICK);
    // Smoke cloud must exist and block sight between the two tanks.
    assert_eq!(w.smokes.len(), 1, "smoke cloud was not spawned");
    assert!(w.los_blocked(w.tanks[0].pos, w.tanks[1].pos));
    // EMP (radius 240) must have frozen the 150px-away enemy.
    assert!(w.tanks[1].emp_t > 0.0, "EMP did not freeze the enemy");
    // Repair must have healed exactly its rate over the second tick.
    let healed = w.tanks[0].hp - hp_after_activation;
    let want = REPAIR_AMOUNT * TICK / REPAIR_TIME;
    assert!((healed - want).abs() < 1e-4, "repair tick mismatch");
}

#[test]
fn shield_reduces_incoming_damage() {
    let mut w = world_with_two(90.0);
    // Drop the spawn-protection shield so damage actually registers.
    w.tanks[0].shield = 0.0;
    w.tanks[1].shield = 0.0;
    // The shooter aims straight at the victim; the victim's shield is on.
    w.tanks[1].turret_ang = (w.tanks[0].pos - w.tanks[1].pos).angle();
    w.tanks[0].skill_t[1] = SHIELD_TIME;
    let hp_before = w.tanks[0].hp;
    w.tanks[1].control = Control {
        fire: true,
        ..Control::IDLE
    };
    let mut hit = false;
    for _ in 0..40 {
        w.step(TICK);
        if w.tanks[0].hp < hp_before {
            hit = true;
            break;
        }
    }
    assert!(hit, "shooter never connected; check test placement");
    let taken = hp_before - w.tanks[0].hp;
    assert!(
        (taken - BULLET_DAMAGE * SHIELD_DAMP).abs() < 1.0,
        "shielded hit should do ~{:.1} damage, did {:.1}",
        BULLET_DAMAGE * SHIELD_DAMP,
        taken
    );
}

#[test]
fn control_from_outputs_gates_skills() {
    let out = [0.9, -0.9, 0.0, 0.4, 0.7, -0.9, 0.7, 0.9, 0.61];
    let c = Control::from_outputs(&out);
    assert!(c.fire);
    assert_eq!(c.skills, [true, false, true, true, true]);
}
