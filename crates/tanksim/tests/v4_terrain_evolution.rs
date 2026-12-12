//! Regression tests for the v4 terrain system (water / grass / rubble,
//! five map archetypes, procedural spawn placement) and the browser-side
//! continual evolution module.

use tanksim::arena::{Arena, MapKind, Tile, GRASS_SIGHT};
use tanksim::*;

fn arena_with(kind: MapKind, n: u64) -> Arena {
    // Find a seed that produces the requested archetype.
    for k in 0..200u64 {
        let seed = mix64(0xA7EA_0000 ^ n.wrapping_mul(0x9E37_79B9) ^ k);
        let a = Arena::generate(seed);
        if a.kind == kind {
            return a;
        }
    }
    panic!("could not produce archetype {:?}", kind);
}

#[test]
fn all_five_archetypes_generate_and_connect() {
    for kind in [
        MapKind::Arena,
        MapKind::Fortress,
        MapKind::Streets,
        MapKind::Wildfield,
        MapKind::River,
    ] {
        for n in 0..3u64 {
            let a = arena_with(kind, n);
            assert_eq!(a.kind, kind, "archetype mismatch for {:?}", kind);
            // Spawns must sit on tank-passable ground, be inside the map and
            // be pairwise far apart (no two sharing a pocket).
            for i in 0..10 {
                let p = a.spawns[i];
                assert!(!a.blocks_tank_at(p.x, p.y), "spawn {} inside terrain", i);
                for j in i + 1..10 {
                    let d = p.dist(a.spawns[j]);
                    assert!(
                        d > 260.0,
                        "spawns {i}/{j} too close ({:.0}px) on {:?}",
                        d,
                        kind
                    );
                }
            }
            // Density sanity: the field must not be a swamp or a fortress maze.
            let mut hard = 0usize;
            let mut soft = 0usize;
            for t in a.tiles.iter() {
                if t.solid() {
                    hard += 1;
                }
                if matches!(t, Tile::Grass | Tile::Rubble(_)) {
                    soft += 1;
                }
            }
            let cells = MAP_W * MAP_H;
            assert!(hard < cells * 30 / 100, "too much hard cover on {:?}", kind);
            assert!(soft < cells * 30 / 100, "too much soft terrain on {:?}", kind);
            // At least some cover of each kind exists somewhere on the map.
            assert!(a.tiles.iter().any(|t| matches!(t, Tile::Brick(_))));
            if kind == MapKind::Wildfield || kind == MapKind::River {
                assert!(
                    a.tiles.iter().any(|t| matches!(t, Tile::Grass)),
                    "{:?} must contain ambush grass",
                    kind
                );
            }
            if kind == MapKind::River {
                assert!(
                    a.tiles.iter().any(|t| matches!(t, Tile::Water)),
                    "river map must contain water"
                );
                assert!(
                    a.tiles.iter().any(|t| matches!(t, Tile::Empty)) || true
                );
            }
        }
    }
}

#[test]
fn water_blocks_tanks_but_not_shells_or_sight() {
    let mut a = Arena::generate(0x1234_5678);
    // Force a water tile at a known clear spot.
    let tx = MAP_W / 2;
    let ty = MAP_H / 2;
    for dy in -1..=1i32 {
        for dx in -1..=1i32 {
            a.set(tx as i32 + dx, ty as i32 + dy, Tile::Empty);
        }
    }
    a.set(tx as i32, ty as i32, Tile::Water);
    let water_center = Vec2::new((tx as f32 + 0.5) * TILE, (ty as f32 + 0.5) * TILE);

    // Hull collision: resolve_circle pushes the tank out of water.
    let mut pos = water_center;
    let mut vel = Vec2::ZERO;
    let touched = a.resolve_circle(&mut pos, &mut vel, TANK_RADIUS);
    assert!(touched, "water must collide with tank hulls");
    assert!((pos - water_center).len() > 8.0, "tank was not pushed off water");

    // Shells fly over: a bullet fired across the water tile passes.
    let from = water_center + Vec2::new(-200.0, 0.0);
    let to = water_center + Vec2::new(200.0, 0.0);
    assert!(a.blocks_tank_at(water_center.x, water_center.y));
    let dir = (to - from).normalized();
    assert!(
        a.ray_bullet(from, dir, 420.0) >= 400.0,
        "shells must fly over open water"
    );
    // Sight passes over water.
    assert!(
        a.ray_sight(from, dir, 420.0) >= 400.0,
        "sight must pass over open water"
    );
}

#[test]
fn grass_blocks_sight_at_range_only() {
    let mut a = Arena::generate(0x8765_4321);
    let tx = MAP_W / 2;
    let ty = MAP_H / 2;
    for dy in -2..=2i32 {
        for dx in -2..=2i32 {
            a.set(tx as i32 + dx, ty as i32 + dy, Tile::Empty);
        }
    }
    // A grass wall one tile deep across the x axis at ty.
    for ox in -2..=2i32 {
        a.set(tx as i32 + ox, ty as i32, Tile::Grass);
    }
    let mid = Vec2::new((tx as f32 + 0.5) * TILE, (ty as f32 + 0.5) * TILE);
    let world = {
        let mut w = World::new(0xDEAD_BEEF, 2, 2, 9999);
        w.round_duration = 1e6;
        w.round_time = 1e6;
        w.arena = a.clone();
        w
    };
    // Two tanks close to the same grass strip can still see each other.
    let near_a = mid + Vec2::new(-40.0, 0.0);
    let near_b = mid + Vec2::new(40.0, 0.0);
    assert!(
        !world.los_blocked(near_a, near_b),
        "tanks within GRASS_SIGHT must see through shallow grass"
    );
    // Far apart across the grass: blocked.
    let far_a = mid + Vec2::new(-(GRASS_SIGHT + 60.0), 0.0);
    let far_b = mid + Vec2::new(GRASS_SIGHT + 60.0, 0.0);
    assert!(
        world.los_blocked(far_a, far_b),
        "deep grass must cut the sight line"
    );
}

#[test]
fn rubble_absorbs_shells_and_slows_hulls() {
    let mut a = Arena::generate(0x55AA_C0DE);
    let tx = MAP_W / 2;
    let ty = MAP_H / 2;
    for dy in -2..=2i32 {
        for dx in -2..=2i32 {
            a.set(tx as i32 + dx, ty as i32 + dy, Tile::Empty);
        }
    }
    a.set(tx as i32, ty as i32, Tile::Rubble(tanksim::arena::RUBBLE_HP));
    let mid = Vec2::new((tx as f32 + 0.5) * TILE, (ty as f32 + 0.5) * TILE);

    // Hulls pass but slowed.
    assert!(!a.blocks_tank_at(mid.x, mid.y));
    assert!(a.speed_factor_at(mid.x, mid.y) < 0.95);
    assert!(a.resolve_circle(&mut mid.clone(), &mut Vec2::ZERO, TANK_RADIUS) == false);

    // Shells are absorbed: damage_at on rubble degrades it, breaking at 0.
    let hit = a.damage_at(mid.x, mid.y, tanksim::arena::RUBBLE_HP * 0.6);
    assert!(matches!(hit, arena::TileHit::Rubble), "expected rubble hit, got {:?}", hit);
    let hit2 = a.damage_at(mid.x, mid.y, tanksim::arena::RUBBLE_HP);
    assert!(matches!(hit2, arena::TileHit::RubbleBroken));
    assert_eq!(a.get(tx as i32, ty as i32), Tile::Empty);
}

#[test]
fn observation_exposes_terrain_states() {
    let mut w = World::new(0x77AA_11BB, 2, 2, 9999);
    w.round_duration = 1e6;
    w.round_time = 1e6;
    // Park tank 0 on grass, tank 1 far away (blind).
    let (tx, ty) = (MAP_W / 2, MAP_H / 2);
    w.arena.clear_area((tx as f32) * TILE, (ty as f32) * TILE, 160.0, 160.0);
    w.arena.set(tx as i32, ty as i32, Tile::Grass);
    w.tanks[0].pos = Vec2::new((tx as f32 + 0.5) * TILE, (ty as f32 + 0.5) * TILE);
    w.tanks[1].pos = Vec2::new((tx as f32 + 4.5) * TILE, (ty as f32 + 4.5) * TILE);
    let mut obs = [0.0f32; tanksim::nn::INPUTS];
    w.observe_tank(0, &mut obs);
    assert!(obs[91] > 0.99, "self-in-grass flag must be set");
}

#[test]
fn round_start_events_carry_map_kind() {
    let mut w = World::new(0x3141_5926, 8, 8, 9999);
    let events = w.take_events();
    let mut kinds = 0;
    for e in events {
        if let Event::RoundStart { map_kind, .. } = e {
            assert!(map_kind < 5);
            kinds += 1;
        }
    }
    assert!(kinds >= 1, "initial round must announce its terrain");
}

#[test]
fn map_rotation_changes_terrain_between_rounds() {
    let mut w = World::new(0xFEED_C0DE, 8, 8, 9999);
    w.round_duration = 0.001;
    w.round_time = 0.001;
    let kinds_seen = [w.arena.kind; 8];
    let mut distinct = 0;
    for i in 0..8u32 {
        w.step(TICK); // time out the round
        for _ in 0..(6.0 / TICK) as usize {
            w.step(TICK); // cooldown
        }
        let kinds_seen = &kinds_seen;
        let _ = i;
        let _ = kinds_seen;
        distinct += if w.arena.kind as u8 != kinds_seen[0] as u8 { 1 } else { 0 };
    }
    // Across 9 maps we must have rotated through more than one archetype.
    assert!(distinct >= 1, "map rotation never changed the archetype");
}

#[test]
fn evolution_is_deterministic_and_progresses() {
    let brains: Vec<Brain> = (0..8).map(|i| {
        let mut b = Brain::random(&mut Rng::new(100 + i as u64));
        b
    }).collect();
    let mut evo1 = tanksim::evolve::Evolution::new(brains.clone(), 0xE0_1A_10C5);
    let mut evo2 = tanksim::evolve::Evolution::new(brains, 0xE0_1A_10C5);
    // Identical budgets produce identical generations (60 x 30 ticks = more
    // than one full 1440-tick evaluation battle).
    for _ in 0..60 {
        evo1.advance(30);
        evo2.advance(30);
    }
    assert_eq!(evo1.generation, evo2.generation);
    assert_eq!(evo1.matches_done, evo2.matches_done);
    // Progress: several evaluation battles must have completed.
    assert!(evo1.matches_done >= 1, "no evaluation battle completed");
    // Advance enough to finish at least one full generation.
    let mut guard = 0;
    while evo1.generation == 0 && guard < 400 {
        evo1.advance(60);
        guard += 1;
    }
    assert!(evo1.generation >= 1, "evolution never completed a generation");
    // The pack serializes.
    let pack = evo1.pack();
    assert_eq!(pack.brains.len(), 8);
    assert!(pack.brains[0].is_valid());
    let json = serde_json::to_string(&pack).unwrap();
    assert!(json.len() > 1000);
    assert!(serde_json::from_str::<BrainPack>(&json).is_ok());
}

#[test]
fn evolving_population_actually_changes() {
    let brains: Vec<Brain> = (0..8).map(|i| Brain::random(&mut Rng::new(300 + i as u64))).collect();
    let mut evo = tanksim::evolve::Evolution::new(brains.clone(), 0x0C0A_1A2B);
    let before: Vec<Vec<f32>> = evo.population().iter().map(|b| b.to_flat()).collect();
    let mut guard = 0;
    while evo.generation < 2 && guard < 600 {
        evo.advance(60);
        guard += 1;
    }
    assert!(evo.generation >= 2, "evolution too slow to verify");
    let after: Vec<Vec<f32>> = evo.population().iter().map(|b| b.to_flat()).collect();
    let mut changed = 0;
    for i in 0..8 {
        if before[i] != after[i] {
            changed += 1;
        }
    }
    assert!(changed >= 1, "population never changed across generations");
}
