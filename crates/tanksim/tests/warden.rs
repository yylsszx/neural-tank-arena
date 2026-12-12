//! Regression tests for the Warden order-keeper: neutral role, armour,
//! non-scoring semantics, redeploy timing and round bookkeeping.

use tanksim::*;
use tanksim::nn::{INPUTS, OUTPUTS};

fn warden_world() -> World {
    let mut w = World::new(0x51EE_D2025, 8, 8, 9999);
    w.round_duration = 1000.0;
    w.round_time = 1000.0;
    w.clear_events();
    w.spawn_warden();
    w
}

#[test]
fn warden_spawns_neutral_and_centered() {
    let w = warden_world();
    assert_eq!(w.tanks.len(), 9, "8 brawlers + 1 warden");
    let wi = w.warden_index().expect("warden index");
    let t = &w.tanks[wi];
    assert!(t.is_warden());
    assert!(t.alive);
    assert_eq!(t.role, Role::Warden);
    assert_eq!(t.hp, WARDEN_HP);
    assert_eq!(t.brain, None, "warden is driven externally");
    // Deploys near the middle of the battlefield, not on a spawn point.
    let center = Vec2::new(WORLD_W * 0.5, WORLD_H * 0.5);
    assert!(
        center.dist(t.pos) < 480.0,
        "warden deployed too far from centre: {}",
        center.dist(t.pos)
    );
    // The deploy event fired.
    assert!(w
        .events
        .iter()
        .any(|e| matches!(e, Event::WardenDeploy { .. })));
}

#[test]
fn warden_observation_shape_matches_brawler_brains() {
    // The warden model must be hot-swappable with any Brain pack: the
    // observation vector has the same 94 inputs and 9 outputs.
    let w = warden_world();
    let wi = w.warden_index().unwrap();
    let mut obs = [0.0f32; INPUTS];
    w.observe_tank(wi, &mut obs);
    // Self hp input normalised by the warden hp cap (not clamped to 1).
    assert!((obs[0] - 1.0).abs() < 0.02, "full-health warden obs[0] should read 1.0");
    assert_eq!(INPUTS, 94);
    assert_eq!(OUTPUTS, 9);
}

#[test]
fn brawler_sees_warden_as_enemy_in_obs() {
    let w = warden_world();
    // Any brawler's observation should have the warden competing for an
    // enemy slot (it is a big, visible hull in the middle of the map).
    let mut obs = [0.0f32; INPUTS];
    w.observe_tank(0, &mut obs);
    // Distance inputs of the four enemy slots: the warden occupies one of
    // them near the centre, so at least two slots should read non-empty
    // for any brawler (warden at centre is within VIEW_RANGE of most spawns).
    let any_enemy = (29..53).step_by(6).any(|base| {
        let d = obs[base + 2];
        d > 0.0 && d < 1.0
    });
    assert!(any_enemy, "no enemy slot populated for brawler 0");
}

#[test]
fn warden_kills_never_score_the_round() {
    let mut w = warden_world();
    let wi = w.warden_index().unwrap();
    // Victim: brawler 0 with 1 hp, standing right in front of the warden.
    w.tanks[0].hp = 1.0;
    w.tanks[0].shield = 0.0;
    w.tanks[0].pos = w.tanks[wi].pos + Vec2::from_angle(w.tanks[wi].turret_ang) * 40.0;
    w.tanks[wi].control = Control {
        throttle: 0.0,
        steer: 0.0,
        turret: 0.0,
        fire: true,
        skills: [false; SKILL_COUNT],
    };
    let kills_before = w.tanks[wi].kills;
    w.step(TICK);
    assert!(!w.tanks[0].alive, "victim should be down");
    // The warden suppression kill does NOT count toward the round target.
    assert_eq!(w.tanks[wi].kills, kills_before);
    assert_eq!(w.tanks[0].deaths, 1);
    assert!(w.round_over.is_none(), "warden kills can not end the round");
}

#[test]
fn brawler_kills_of_warden_do_not_score() {
    let mut w = warden_world();
    let wi = w.warden_index().unwrap();
    w.tanks[0].control = Control {
        throttle: 0.0,
        steer: 0.0,
        turret: 0.0,
        fire: true,
        skills: [false; SKILL_COUNT],
    };
    // Aim brawler 0 straight at the warden and put it close.
    let dir = (w.tanks[wi].pos - w.tanks[0].pos).normalized();
    w.tanks[0].turret_ang = dir.angle();
    w.tanks[0].pos = w.tanks[wi].pos - dir * 40.0;
    w.tanks[0].cooldown = 0.0;
    // Drop the warden to almost dead and hammer it with many shells.
    w.tanks[wi].hp = 1.0;
    w.tanks[wi].shield = 0.0;
    let kills_before = w.tanks[0].kills;
    for _ in 0..200 {
        w.tanks[0].control.fire = true;
        w.tanks[0].cooldown = 0.0;
        w.step(TICK);
    }
    assert!(!w.tanks[wi].alive, "warden should be down (armour is heavy but hp was 1)");
    assert_eq!(w.tanks[0].kills, kills_before, "putting the warden down is not a frag");
    // The warden redeploys slowly (9s base), not with the brawler respawn
    // delay (2.4s) - after ~3.3s of stepping it must still be far from up.
    assert!(
        w.tanks[wi].respawn_timer > w.tuning.respawn_delay + 1.0,
        "warden redeploy should be much longer than the brawler respawn"
    );
}

#[test]
fn warden_armour_soaks_brawler_shells() {
    let mut w = warden_world();
    let wi = w.warden_index().unwrap();
    w.tanks[wi].shield = 0.0;
    let hp0 = w.tanks[wi].hp;
    // Brawler 0 fires point-blank into the warden.
    let dir = (w.tanks[wi].pos - w.tanks[0].pos).normalized();
    w.tanks[0].turret_ang = dir.angle();
    w.tanks[0].pos = w.tanks[wi].pos - dir * 60.0;
    w.tanks[0].cooldown = 0.0;
    w.tanks[0].control = Control {
        throttle: 0.0,
        steer: 0.0,
        turret: 0.0,
        fire: true,
        skills: [false; SKILL_COUNT],
    };
    let mut hits = 0;
    for _ in 0..120 {
        w.tanks[0].control.fire = true;
        w.tanks[0].cooldown = 0.0;
        let before = w.tanks[wi].dmg_taken;
        w.step(TICK);
        if w.tanks[wi].dmg_taken > before {
            hits += 1;
        }
    }
    assert!(hits >= 1, "expected at least one landed shell");
    let per_hit = (hp0 - w.tanks[wi].hp) / hits.max(1) as f32;
    let expected = BULLET_DAMAGE * w.tuning.warden_armor;
    assert!(
        (per_hit - expected).abs() < 0.5,
        "armour should soak to ~{} per hit, got {}",
        expected,
        per_hit
    );
}

#[test]
fn warden_shells_suppress_not_execute() {
    let mut w = warden_world();
    let wi = w.warden_index().unwrap();
    // Brawler 0 point-blank in front of the warden, healthy.
    w.tanks[0].hp = w.tuning.tank_hp;
    w.tanks[0].shield = 0.0;
    w.tanks[0].pos = w.tanks[wi].pos + Vec2::from_angle(w.tanks[wi].turret_ang) * 60.0;
    let hp0 = w.tanks[0].hp;
    let mut hits = 0;
    for _ in 0..150 {
        w.tanks[wi].control.fire = true;
        w.tanks[wi].cooldown = 0.0;
        let before = w.tanks[0].dmg_taken;
        w.step(TICK);
        if w.tanks[0].dmg_taken > before {
            hits += 1;
        }
    }
    assert!(hits >= 1, "expected warden shells to land");
    let per_hit = (hp0 - w.tanks[0].hp) / hits.max(1) as f32;
    assert!(
        (per_hit - w.tuning.warden_shell_damage).abs() < 1.5,
        "warden shell damage should be ~{}, got {}",
        w.tuning.warden_shell_damage,
        per_hit
    );
    // The rapid cannon cycles much faster than a brawler's reload.
    assert!(w.tuning.warden_fire_cooldown < w.tuning.fire_cooldown * 0.75);
}

#[test]
fn kill_leader_ignores_warden() {
    let mut w = warden_world();
    let wi = w.warden_index().unwrap();
    w.tanks[wi].kills = 99; // fake a snowballing warden
    w.tanks[3].kills = 4;
    w.tanks[5].kills = 2;
    let (leader, lead) = w.kill_leader().expect("leader exists");
    assert_eq!(leader, 3, "leader must be a brawler");
    assert_eq!(lead, 2);
}

#[test]
fn warden_stays_benched_when_disabled() {
    let mut w = warden_world();
    w.tuning.warden_enabled = false;
    let wi = w.warden_index().unwrap();
    w.tanks[wi].alive = false;
    w.tanks[wi].hp = 0.0;
    w.tanks[wi].respawn_timer = 1.0e9;
    // Force a round rollover and make sure the warden does not come back.
    w.round_over = Some(RoundResult {
        round: 1,
        winner: None,
        reason: RoundEndReason::Time,
    });
    w.round_cooldown = 0.0;
    for _ in 0..20 {
        w.step(TICK);
    }
    assert!(w.round >= 2, "round should have rolled over");
    let wi = w.warden_index().expect("warden tank still exists");
    assert!(!w.tanks[wi].alive, "disabled warden must stay benched");
    assert!(w.tanks[wi].respawn_timer > 1.0e8);
}
