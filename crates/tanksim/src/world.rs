use crate::arena::{Arena, TILE, WORLD_H, WORLD_W};
use crate::math::{approach_f32, wrap_pi, Vec2};
use crate::rng::{mix64, Rng};
use crate::sensors;
use crate::tank::*;
use std::f32::consts::TAU;
pub const DEFAULT_TARGET_KILLS: u32 = 12;
pub const ROUND_LENGTH: f32 = 150.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundEndReason {
    Kills,
    Time,
}

#[derive(Clone, Copy, Debug)]
pub struct RoundResult {
    pub round: u32,
    pub winner: Option<usize>,
    pub reason: RoundEndReason,
}

#[derive(Clone, Debug)]
pub enum Event {
    Shot {
        tank: usize,
        pos: Vec2,
        angle: f32,
    },
    Hit {
        tank: usize,
        pos: Vec2,
        dmg: f32,
    },
    Shield {
        pos: Vec2,
    },
    Kill {
        killer: usize,
        victim: usize,
        pos: Vec2,
    },
    Spark {
        pos: Vec2,
    },
    Evade {
        tank: usize,
        pos: Vec2,
    },
    /// A tank activated one of its five neural skills.
    /// kind: 0 dash, 1 shield, 2 repair, 3 smoke, 4 EMP.
    Skill {
        tank: usize,
        kind: u8,
    },
    BrickHit {
        pos: Vec2,
    },
    BrickBroken {
        pos: Vec2,
    },
    RubbleHit {
        pos: Vec2,
    },
    RubbleBroken {
        pos: Vec2,
    },
    /// A shell screamed over open water.
    Splash {
        pos: Vec2,
    },
    Respawn {
        tank: usize,
        pos: Vec2,
    },
    RoundStart {
        round: u32,
        map_seed: u64,
        /// Terrain archetype index (MapKind), for the battle banner.
        map_kind: u8,
    },
    RoundEnd {
        winner: Option<usize>,
    },
}

#[derive(Clone, Debug)]
pub struct Bullet {
    pub pos: Vec2,
    pub vel: Vec2,
    pub owner: usize,
    pub life: f32,
    pub closest: [f32; 16],
    pub evaded: [bool; 16],
    /// True while the shell is screaming over open water (for splash fx).
    pub over_water: bool,
}

/// A smoke cloud that blocks line of sight in both directions while alive.
#[derive(Clone, Debug)]
pub struct SmokeCloud {
    pub pos: Vec2,
    pub t: f32,
}

pub struct World {
    pub arena: Arena,
    pub tanks: Vec<Tank>,
    pub bullets: Vec<Bullet>,
    pub smokes: Vec<SmokeCloud>,
    pub events: Vec<Event>,
    pub time: f32,
    pub round: u32,
    pub round_time: f32,
    pub round_duration: f32,
    pub round_over: Option<RoundResult>,
    pub round_cooldown: f32,
    pub target_kills: u32,
    pub seed: u64,
    pub map_seed: u64,
    pub neural_count: usize,
    /// Live-tunable combat parameters (developer panel mutates this).
    pub tuning: Tuning,
    rng: Rng,
    spawn_order: Vec<usize>,
}

impl World {
    pub fn new(seed: u64, tank_count: usize, neural_count: usize, target_kills: u32) -> Self {
        assert!(tank_count <= 10, "arena supports up to 10 spawn points");
        let map_seed = mix64(seed);
        let arena = Arena::generate(map_seed);
        let spawns = arena.spawns;
        let mut rng = Rng::new(seed ^ 0xD1B5_4A32_D192_ED03);
        let mut spawn_order: Vec<usize> = (0..spawns.len()).collect();
        rng.shuffle(&mut spawn_order);
        let mut tanks = Vec::with_capacity(tank_count);
        for i in 0..tank_count {
            let spawn_index = spawn_order[i % spawns.len()];
            let pos = spawns[spawn_index];
            let facing = (Vec2::new(WORLD_W * 0.5, WORLD_H * 0.5) - pos).angle();
            tanks.push(Tank {
                id: i,
                brain: if i < neural_count { Some(i) } else { None },
                pos,
                vel: Vec2::ZERO,
                body_ang: facing,
                turret_ang: facing,
                hp: TANK_HP,
                alive: true,
                respawn_timer: 0.0,
                shield: SPAWN_SHIELD,
                cooldown: 0.0,
                kills: 0,
                deaths: 0,
                shots: 0,
                hits: 0,
                evades: 0,
                dmg_dealt: 0.0,
                dmg_taken: 0.0,
                track_phase: rng.range(0.0, TAU),
                fire_anim: 0.0,
                control: Control::IDLE,
                spawn_index,
                alive_time: 0.0,
                color_index: i,
                skill_cd: [0.0; SKILL_COUNT],
                skill_t: [0.0; SKILL_COUNT],
                emp_t: 0.0,
                skill_uses: [0; SKILL_COUNT],
                prev_control: Control::IDLE,
                hit_dir: 0.0,
                hit_t: 0.0,
                mem_seen_ang: [0.0; 2],
                mem_seen_age: [SEEN_MEM; 2],
            });
        }
        let mut world = Self {
            arena,
            tanks,
            bullets: Vec::with_capacity(64),
            smokes: Vec::with_capacity(16),
            events: Vec::with_capacity(128),
            time: 0.0,
            round: 1,
            round_time: ROUND_LENGTH,
            round_duration: ROUND_LENGTH,
            round_over: None,
            round_cooldown: 0.0,
            target_kills,
            seed,
            map_seed,
            neural_count,
            tuning: Tuning::default(),
            rng,
            spawn_order,
        };
        world.events.push(Event::RoundStart {
            round: 1,
            map_seed: world.map_seed,
            map_kind: world.arena.kind.index(),
        });
        world
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn clear_events(&mut self) {
        self.events.clear();
    }

    #[inline]
    pub fn observe_tank(&self, idx: usize, out: &mut [f32; crate::nn::INPUTS]) {
        let World {
            arena,
            tanks,
            smokes,
            bullets,
            tuning,
            ..
        } = self;
        sensors::observe(
            arena,
            tanks,
            smokes,
            bullets,
            tuning.smoke_radius,
            &tanks[idx],
            out,
        );
    }

    /// True when terrain or a smoke cloud blocks the sight line between two
    /// points. Hard walls always block; a grass cell only blocks once the
    /// line is deeper than GRASS_SIGHT from *either* end, so tanks hugging
    /// the same meadow can still knife each other at the edge.
    pub fn los_blocked(&self, from: Vec2, to: Vec2) -> bool {
        let delta = to - from;
        let dist = delta.len();
        if dist < 1.0 {
            return false;
        }
        let dir = delta * (1.0 / dist);
        if self.arena.ray_sight(from, dir, dist) < dist - 2.0 {
            // Ray hit *something* that blocks sight; decide whether it was a
            // legitimate hard block or a forgiving grass edge.
            let hit = self.arena.ray_sight(from, dir, dist);
            let p = from + dir * hit;
            let tile = self
                .arena
                .get((p.x / TILE) as i32, (p.y / TILE) as i32);
            if tile.blocks_sight() && !matches!(tile, crate::arena::Tile::Grass) {
                return true;
            }
            if matches!(tile, crate::arena::Tile::Grass) {
                // Grass blocks only when the sight line is long enough to
                // have "committed" into the meadow from both ends.
                if dist > crate::arena::GRASS_SIGHT && hit > crate::arena::GRASS_SIGHT * 0.25
                    && (dist - hit) > crate::arena::GRASS_SIGHT * 0.25
                {
                    return true;
                }
                // Otherwise the ray continues: walk through the grass belt
                // and check for hard walls beyond it.
                let mut t = hit;
                while t < dist {
                    let q = from + dir * t;
                    let tl = self.arena.get((q.x / TILE) as i32, (q.y / TILE) as i32);
                    if tl.solid() {
                        return true;
                    }
                    t += 4.0;
                }
            }
        }
        if !self.smokes.is_empty() {
            let step = 26.0;
            let mut t = step;
            while t < dist {
                let p = from + dir * t;
                for s in self.smokes.iter() {
                    if (p - s.pos).len() < self.tuning.smoke_radius {
                        return true;
                    }
                }
                t += step;
            }
        }
        false
    }

    pub fn step(&mut self, dt: f32) {
        if let Some(_res) = self.round_over {
            self.round_cooldown -= dt;
            for t in self.tanks.iter_mut() {
                t.fire_anim = (t.fire_anim - dt).max(0.0);
            }
            if self.round_cooldown <= 0.0 {
                self.next_round();
            }
            return;
        }

        self.time += dt;
        self.round_time -= dt;

        // Temporal memory: read-only pass over who sees whom, then a write
        // pass. (Split so the borrow checker sees distinct phases.)
        let mem_updates: Vec<(usize, f32)> = {
            let World {
                arena,
                tanks,
                smokes,
                tuning,
                ..
            } = self;
            let mut updates = Vec::with_capacity(tanks.len());
            for me in tanks.iter() {
                if !me.alive {
                    continue;
                }
                if let Some((_, idx)) = sensors::nearest_visible_contact(
                    arena,
                    smokes,
                    tuning.smoke_radius,
                    tanks,
                    me,
                ) {
                    let ang = (tanks[idx].pos - me.pos).angle();
                    updates.push((me.id, ang));
                }
            }
            updates
        };
        for (i, ang) in mem_updates {
            let t = &mut self.tanks[i];
            if (wrap_pi(ang - t.mem_seen_ang[0])).abs() < 0.26 && t.mem_seen_age[0] < 0.6 {
                t.mem_seen_age[0] = 0.0;
            } else {
                t.mem_seen_ang[1] = t.mem_seen_ang[0];
                t.mem_seen_age[1] = t.mem_seen_age[0];
                t.mem_seen_ang[0] = ang;
                t.mem_seen_age[0] = 0.0;
            }
        }

        // Skill timers, activation and repair ticks.
        let mut activated: Vec<(usize, usize)> = Vec::with_capacity(8);
        for i in 0..self.tanks.len() {
            let t = &mut self.tanks[i];
            for k in 0..SKILL_COUNT {
                if t.skill_cd[k] > 0.0 {
                    t.skill_cd[k] = (t.skill_cd[k] - dt).max(0.0);
                }
                if t.skill_t[k] > 0.0 {
                    t.skill_t[k] = (t.skill_t[k] - dt).max(0.0);
                }
            }
            if t.emp_t > 0.0 {
                t.emp_t = (t.emp_t - dt).max(0.0);
            }
            // Temporal memory decay (survivors only).
            if t.alive {
                if t.hit_t > 0.0 {
                    t.hit_t = (t.hit_t - dt).max(0.0);
                }
                for s in 0..2 {
                    if t.mem_seen_age[s] < SEEN_MEM {
                        t.mem_seen_age[s] = (t.mem_seen_age[s] + dt).min(SEEN_MEM);
                    }
                }
            }
            if !t.alive {
                continue;
            }
            if t.skill_t[2] > 0.0 {
                t.hp = (t.hp + self.tuning.repair_amount * dt / REPAIR_TIME).min(self.tuning.tank_hp);
            }
            let ctrl = t.control;
            for k in 0..SKILL_COUNT {
                if ctrl.skills[k] && t.skill_cd[k] <= 0.0 {
                    t.skill_cd[k] = SKILL_CD[k];
                    t.skill_t[k] = SKILL_TIME[k];
                    t.skill_uses[k] += 1;
                    activated.push((i, k));
                }
            }
        }
        for &(tank_i, kind) in activated.iter() {
            self.events.push(Event::Skill {
                tank: tank_i,
                kind: kind as u8,
            });
        }
        // Smoke clouds are spawned at the caster position on activation.
        for &(tank_i, kind) in activated.iter() {
            if kind == 3 {
                self.smokes.push(SmokeCloud {
                    pos: self.tanks[tank_i].pos,
                    t: SMOKE_LIFE,
                });
            }
        }
        // EMP bursts freeze turrets and firing of enemies within the radius.
        for &(tank_i, kind) in activated.iter() {
            if kind == 4 {
                let (px, py) = (self.tanks[tank_i].pos.x, self.tanks[tank_i].pos.y);
                let radius = self.tuning.emp_radius;
                let freeze = self.tuning.emp_time;
                for j in 0..self.tanks.len() {
                    if j == tank_i || !self.tanks[j].alive {
                        continue;
                    }
                    let dx = self.tanks[j].pos.x - px;
                    let dy = self.tanks[j].pos.y - py;
                    if (dx * dx + dy * dy) <= radius * radius {
                        self.tanks[j].emp_t = freeze;
                    }
                }
            }
        }
        // Smoke clouds dissipate.
        if !self.smokes.is_empty() {
            for s in self.smokes.iter_mut() {
                s.t = (s.t - dt).max(0.0);
            }
            self.smokes.retain(|s| s.t > 0.0);
        }

        let mut respawn_queue = [false; 16];
        for i in 0..self.tanks.len() {
            let t = &mut self.tanks[i];
            t.fire_anim = (t.fire_anim - dt).max(0.0);
            if t.shield > 0.0 {
                t.shield = (t.shield - dt).max(0.0);
            }
            if !t.alive {
                t.respawn_timer -= dt;
                t.control = Control::IDLE;
                if t.respawn_timer <= 0.0 {
                    respawn_queue[i] = true;
                }
                continue;
            }
            t.alive_time += dt;
            if t.cooldown > 0.0 {
                t.cooldown = (t.cooldown - dt).max(0.0);
            }

            let control = t.control;
            let throttle = control.throttle.clamp(-1.0, 1.0);
            let steer = control.steer.clamp(-1.0, 1.0);
            let turret = if t.emp_t > 0.0 { 0.0 } else { control.turret.clamp(-1.0, 1.0) };

            let dir = Vec2::from_angle(t.body_ang);
            let fwd = t.vel.dot(dir);
            let boost = if t.skill_t[0] > 0.0 { self.tuning.dash_boost } else { 1.0 };
            // Terrain drag: grass and rubble slow the hull down.
            let terrain = self.arena.speed_factor_at(t.pos.x, t.pos.y);
            let max_speed = self.tuning.max_speed * boost * terrain;
            let target_speed = throttle * max_speed;
            let rate = if throttle.abs() > 0.08 {
                self.tuning.accel * (if terrain < 1.0 { 0.85 } else { 1.0 })
            } else {
                self.tuning.brake
            };
            let fwd = approach_f32(fwd, target_speed, rate * dt);
            let lateral = t.vel - dir * t.vel.dot(dir);
            let lateral = lateral * (1.0 - (9.0 * dt).min(1.0));
            t.vel = dir * fwd + lateral;

            let speed_ratio = (fwd.abs() / self.tuning.max_speed).clamp(0.0, 1.0);
            let turn_scale = 0.42 + 0.58 * speed_ratio;
            t.body_ang = wrap_pi(t.body_ang + steer * self.tuning.turn_rate * turn_scale * dt);
            t.turret_ang = wrap_pi(t.turret_ang + turret * self.tuning.turret_rate * dt);
            t.track_phase += fwd * dt * 0.32;

            t.pos += t.vel * dt;
            t.pos.x = t
                .pos
                .x
                .clamp(TANK_RADIUS + 2.0, WORLD_W - TANK_RADIUS - 2.0);
            t.pos.y = t
                .pos
                .y
                .clamp(TANK_RADIUS + 2.0, WORLD_H - TANK_RADIUS - 2.0);
            self.arena
                .resolve_circle(&mut t.pos, &mut t.vel, TANK_RADIUS);
            self.arena
                .resolve_circle(&mut t.pos, &mut t.vel, TANK_RADIUS);
            // Remember the control this tick actually executed (action inertia
            // for next observation).
            t.prev_control = control;
        }

        for i in 0..self.tanks.len() {
            if respawn_queue[i] {
                self.respawn_tank(i);
            }
        }

        self.resolve_tank_overlap();

        // Firing is handled after movement so shots leave from the final pose.
        for i in 0..self.tanks.len() {
            let t = &mut self.tanks[i];
            if !t.alive || !t.control.fire || t.cooldown > 0.0 || t.emp_t > 0.0 {
                continue;
            }
            let dir = Vec2::from_angle(t.turret_ang);
            let muzzle = t.pos + dir * (TANK_RADIUS + 11.0);
            // Never spawn a bullet inside terrain that would stop it.
            if self.arena.get(
                (muzzle.x / TILE) as i32,
                (muzzle.y / TILE) as i32,
            )
            .blocks_bullet()
            {
                continue;
            }
            t.cooldown = self.tuning.fire_cooldown;
            t.shots += 1;
            t.fire_anim = 0.14;
            self.bullets.push(Bullet {
                pos: muzzle,
                vel: dir * self.tuning.bullet_speed + t.vel * 0.12,
                owner: i,
                life: self.tuning.bullet_life,
                closest: [f32::MAX; 16],
                evaded: [false; 16],
                over_water: false,
            });
            self.events.push(Event::Shot {
                tank: i,
                pos: muzzle,
                angle: t.turret_ang,
            });
        }

        self.step_bullets(dt);

        if let Some(t) = self
            .tanks
            .iter()
            .find(|t| t.alive && t.kills >= self.target_kills)
        {
            self.finish_round(Some(t.id), RoundEndReason::Kills);
        } else if self.round_time <= 0.0 {
            let mut best: Option<(usize, u32, u32, f32)> = None;
            for t in self.tanks.iter() {
                let cand = (t.id, t.kills, t.deaths, t.dmg_dealt);
                let better = match best {
                    None => true,
                    Some((_, k, d, dmg)) => {
                        cand.1 > k
                            || (cand.1 == k && cand.2 < d)
                            || (cand.1 == k && cand.2 == d && cand.3 > dmg)
                    }
                };
                if better {
                    best = Some(cand);
                }
            }
            let winner = best.filter(|b| b.1 > 0).map(|b| b.0);
            self.finish_round(winner, RoundEndReason::Time);
        }
    }

    fn resolve_tank_overlap(&mut self) {
        for _ in 0..2 {
            for i in 0..self.tanks.len() {
                for j in i + 1..self.tanks.len() {
                    let (left, right) = self.tanks.split_at_mut(j);
                    let a = &mut left[i];
                    let b = &mut right[0];
                    if !a.alive || !b.alive {
                        continue;
                    }
                    let d = b.pos - a.pos;
                    let dist = d.len();
                    if dist < 1e-4 || dist >= TANK_RADIUS * 2.0 {
                        continue;
                    }
                    let n = d * (1.0 / dist);
                    let overlap = TANK_RADIUS * 2.0 - dist;
                    a.pos -= n * (overlap * 0.5);
                    b.pos += n * (overlap * 0.5);
                    let rel = (b.vel - a.vel).dot(n);
                    if rel < 0.0 {
                        let impulse = -rel * 0.55;
                        a.vel -= n * impulse;
                        b.vel += n * impulse;
                    }
                }
            }
        }
    }

    fn step_bullets(&mut self, dt: f32) {
        for bi in 0..self.bullets.len() {
            if self.bullets[bi].life <= 0.0 {
                continue;
            }
            let vel = self.bullets[bi].vel;
            let owner = self.bullets[bi].owner;
            let mut pos = self.bullets[bi].pos;
            let mut closest = self.bullets[bi].closest;
            let mut evaded = self.bullets[bi].evaded;
            let mut over_water = self.bullets[bi].over_water;
            let travel = vel * dt;
            let steps = ((travel.len() / 5.0).ceil() as i32).max(1);
            let inc = travel / steps as f32;
            let mut dead = false;

            for _ in 0..steps {
                pos += inc;
                if pos.x < 0.0 || pos.y < 0.0 || pos.x >= WORLD_W || pos.y >= WORLD_H {
                    dead = true;
                    break;
                }
                let tile = self
                    .arena
                    .get((pos.x / TILE).floor() as i32, (pos.y / TILE).floor() as i32);
                // Water is transparent to shells but makes a show of it.
                if matches!(tile, crate::arena::Tile::Water) {
                    if !over_water {
                        self.events.push(Event::Splash { pos });
                        over_water = true;
                    }
                } else if over_water {
                    over_water = false;
                }
                if tile.blocks_bullet() {
                    let tile_center = Vec2::new(
                        ((pos.x / TILE).floor() + 0.5) * TILE,
                        ((pos.y / TILE).floor() + 0.5) * TILE,
                    );
                    match self.arena.damage_at(pos.x, pos.y, self.tuning.bullet_damage) {
                        crate::arena::TileHit::Steel => {
                            self.events.push(Event::Spark { pos });
                        }
                        crate::arena::TileHit::Brick => {
                            self.events.push(Event::BrickHit { pos: tile_center });
                        }
                        crate::arena::TileHit::BrickBroken => {
                            self.events.push(Event::BrickBroken { pos: tile_center });
                        }
                        crate::arena::TileHit::Rubble => {
                            self.events.push(Event::RubbleHit { pos: tile_center });
                        }
                        crate::arena::TileHit::RubbleBroken => {
                            self.events.push(Event::RubbleBroken { pos: tile_center });
                        }
                        crate::arena::TileHit::Water | crate::arena::TileHit::None => {}
                    }
                    dead = true;
                    break;
                }

                let mut victim: Option<usize> = None;
                for (ti, t) in self.tanks.iter().enumerate() {
                    if ti == owner || !t.alive {
                        continue;
                    }
                    if (t.pos - pos).len() < TANK_RADIUS + 2.0 {
                        victim = Some(ti);
                        break;
                    }
                }
                for ti in 0..self.tanks.len() {
                    if ti == owner || !self.tanks[ti].alive {
                        continue;
                    }
                    let d = (self.tanks[ti].pos - pos).len();
                    if d < closest[ti] {
                        closest[ti] = d;
                    } else if !evaded[ti] && closest[ti] < 42.0 && d > closest[ti] + 0.4 {
                        evaded[ti] = true;
                        self.tanks[ti].evades += 1;
                        self.events.push(Event::Evade { tank: ti, pos });
                    }
                }
                if let Some(ti) = victim {
                    let spawn_shielded = self.tanks[ti].shield > 0.0;
                    if spawn_shielded {
                        self.events.push(Event::Shield { pos });
                    } else {
                        // Active energy shield soaks a tuned fraction of the damage.
                        let raw = if self.tanks[ti].skill_t[1] > 0.0 {
                            self.tuning.bullet_damage * self.tuning.shield_damp
                        } else {
                            self.tuning.bullet_damage
                        };
                        let dmg = raw.min(self.tanks[ti].hp);
                        self.tanks[ti].hp -= dmg;
                        self.tanks[ti].dmg_taken += dmg;
                        // Damage-direction memory: where did that shell come from.
                        self.tanks[ti].hit_dir = vel.angle();
                        self.tanks[ti].hit_t = HIT_MEM;
                        self.tanks[owner].hits += 1;
                        self.tanks[owner].dmg_dealt += dmg;
                        self.events.push(Event::Hit { tank: ti, pos, dmg });
                        if self.tanks[ti].hp <= 0.0 {
                            self.tanks[ti].alive = false;
                            self.tanks[ti].deaths += 1;
                            self.tanks[ti].respawn_timer = self.tuning.respawn_delay;
                            self.tanks[ti].vel = Vec2::ZERO;
                            self.tanks[owner].kills += 1;
                            self.events.push(Event::Kill {
                                killer: owner,
                                victim: ti,
                                pos: self.tanks[ti].pos,
                            });
                        }
                    }
                    dead = true;
                    break;
                }
            }

            self.bullets[bi].pos = pos;
            self.bullets[bi].closest = closest;
            self.bullets[bi].evaded = evaded;
            self.bullets[bi].over_water = over_water;
            if dead {
                self.bullets[bi].life = 0.0;
            } else {
                self.bullets[bi].life -= dt;
                if self.bullets[bi].life <= 0.0 {
                    self.events.push(Event::Spark { pos });
                }
            }
        }
        self.bullets.retain(|b| b.life > 0.0);
    }

    fn respawn_tank(&mut self, idx: usize) {
        let spawns = self.arena.spawns;
        let mut best = spawns[0];
        let mut best_score = f32::MIN;
        for s in spawns.iter() {
            let mut score = 10000.0f32;
            for t in self.tanks.iter() {
                if t.id == idx || !t.alive {
                    continue;
                }
                score = score.min(t.pos.dist(*s));
            }
            score += self.rng.range(0.0, 60.0);
            if score > best_score {
                best_score = score;
                best = *s;
            }
        }
        self.spawn_tank(idx, best);
        self.events.push(Event::Respawn {
            tank: idx,
            pos: best,
        });
    }

    fn spawn_tank(&mut self, idx: usize, pos: Vec2) {
        let t = &mut self.tanks[idx];
        t.pos = pos;
        t.vel = Vec2::ZERO;
        t.hp = self.tuning.tank_hp;
        t.alive = true;
        t.shield = self.tuning.spawn_shield;
        t.cooldown = 0.0;
        t.respawn_timer = 0.0;
        t.control = Control::IDLE;
        t.turret_ang = (Vec2::new(WORLD_W * 0.5, WORLD_H * 0.5) - pos).angle();
        t.body_ang = t.turret_ang;
        t.spawn_index = 0;
        t.skill_cd = [0.0; SKILL_COUNT];
        t.skill_t = [0.0; SKILL_COUNT];
        t.emp_t = 0.0;
        t.reset_memory();
    }

    fn finish_round(&mut self, winner: Option<usize>, reason: RoundEndReason) {
        self.round_over = Some(RoundResult {
            round: self.round,
            winner,
            reason,
        });
        self.round_cooldown = 5.0;
        for t in self.tanks.iter_mut() {
            t.control = Control::IDLE;
        }
        self.bullets.clear();
        self.smokes.clear();
        self.events.push(Event::RoundEnd { winner });
    }

    fn next_round(&mut self) {
        self.round += 1;
        self.map_seed = mix64(self.map_seed ^ (self.round as u64).wrapping_mul(0x9E37_79B9));
        self.arena = Arena::generate(self.map_seed);
        self.rng = Rng::new(self.seed ^ self.round as u64);
        self.smokes.clear();
        let spawns = self.arena.spawns;
        let mut order: Vec<usize> = (0..spawns.len()).collect();
        self.rng.shuffle(&mut order);
        self.spawn_order = order;
        for i in 0..self.tanks.len() {
            let spawn_index = self.spawn_order[i % spawns.len()];
            let pos = spawns[spawn_index];
            self.spawn_tank(i, pos);
            let t = &mut self.tanks[i];
            t.kills = 0;
            t.deaths = 0;
            t.shots = 0;
            t.hits = 0;
            t.evades = 0;
            t.dmg_dealt = 0.0;
            t.dmg_taken = 0.0;
            t.alive_time = 0.0;
            t.skill_uses = [0; SKILL_COUNT];
            t.spawn_index = spawn_index;
        }
        self.round_time = self.round_duration;
        self.round_over = None;
        self.round_cooldown = 0.0;
        self.events.push(Event::RoundStart {
            round: self.round,
            map_seed: self.map_seed,
            map_kind: self.arena.kind.index(),
        });
    }

    /// Deterministic hash of the whole match state, handy for debugging.
    pub fn fingerprint(&self) -> u64 {
        let mut h = mix64(self.time.to_bits() as u64);
        for t in self.tanks.iter() {
            h = mix64(h ^ t.pos.x.to_bits() as u64);
            h = mix64(h ^ t.pos.y.to_bits() as u64);
            h = mix64(h ^ t.hp.to_bits() as u64);
        }
        h ^ self.map_seed
    }
}
