use crate::arena::{spawn_points, Arena, TILE, WORLD_H, WORLD_W};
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
    Respawn {
        tank: usize,
        pos: Vec2,
    },
    RoundStart {
        round: u32,
        map_seed: u64,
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
    rng: Rng,
    spawn_order: Vec<usize>,
}

impl World {
    pub fn new(seed: u64, tank_count: usize, neural_count: usize, target_kills: u32) -> Self {
        assert!(tank_count <= 10, "arena supports up to 10 spawn points");
        let map_seed = mix64(seed);
        let arena = Arena::generate(map_seed);
        let mut rng = Rng::new(seed ^ 0xD1B5_4A32_D192_ED03);
        let spawns = spawn_points();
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
            rng,
            spawn_order,
        };
        world.events.push(Event::RoundStart {
            round: 1,
            map_seed: world.map_seed,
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
        sensors::observe(self, &self.tanks[idx], out);
    }

    /// True when a wall or smoke cloud blocks the sight line between two points.
    pub fn los_blocked(&self, from: Vec2, to: Vec2) -> bool {
        let delta = to - from;
        let dist = delta.len();
        if dist < 1.0 {
            return false;
        }
        let dir = delta * (1.0 / dist);
        if self.arena.ray(from, dir, dist) < dist - 2.0 {
            return true;
        }
        if !self.smokes.is_empty() {
            let step = 26.0;
            let mut t = step;
            while t < dist {
                let p = from + dir * t;
                for s in self.smokes.iter() {
                    if (p - s.pos).len() < SMOKE_RADIUS {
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
            if !t.alive {
                continue;
            }
            if t.skill_t[2] > 0.0 {
                t.hp = (t.hp + REPAIR_AMOUNT * dt / REPAIR_TIME).min(TANK_HP);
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
                for j in 0..self.tanks.len() {
                    if j == tank_i || !self.tanks[j].alive {
                        continue;
                    }
                    let dx = self.tanks[j].pos.x - px;
                    let dy = self.tanks[j].pos.y - py;
                    if (dx * dx + dy * dy) <= EMP_RADIUS * EMP_RADIUS {
                        self.tanks[j].emp_t = EMP_TIME;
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
            let boost = if t.skill_t[0] > 0.0 { DASH_BOOST } else { 1.0 };
            let target_speed = throttle * MAX_SPEED * boost;
            let rate = if throttle.abs() > 0.08 { ACCEL } else { BRAKE };
            let fwd = approach_f32(fwd, target_speed, rate * dt);
            let lateral = t.vel - dir * t.vel.dot(dir);
            let lateral = lateral * (1.0 - (9.0 * dt).min(1.0));
            t.vel = dir * fwd + lateral;

            let speed_ratio = (fwd.abs() / MAX_SPEED).clamp(0.0, 1.0);
            let turn_scale = 0.42 + 0.58 * speed_ratio;
            t.body_ang = wrap_pi(t.body_ang + steer * TURN_RATE * turn_scale * dt);
            t.turret_ang = wrap_pi(t.turret_ang + turret * TURRET_RATE * dt);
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
            // Never spawn a bullet inside a wall.
            if self.arena.solid_at(muzzle.x, muzzle.y) {
                continue;
            }
            t.cooldown = FIRE_COOLDOWN;
            t.shots += 1;
            t.fire_anim = 0.14;
            self.bullets.push(Bullet {
                pos: muzzle,
                vel: dir * BULLET_SPEED + t.vel * 0.12,
                owner: i,
                life: BULLET_LIFE,
                closest: [f32::MAX; 16],
                evaded: [false; 16],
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
                if tile.solid() {
                    let tile_center = Vec2::new(
                        ((pos.x / TILE).floor() + 0.5) * TILE,
                        ((pos.y / TILE).floor() + 0.5) * TILE,
                    );
                    match self.arena.damage_at(pos.x, pos.y, BULLET_DAMAGE) {
                        crate::arena::TileHit::Steel => {
                            self.events.push(Event::Spark { pos });
                        }
                        crate::arena::TileHit::Brick => {
                            self.events.push(Event::BrickHit { pos: tile_center });
                        }
                        crate::arena::TileHit::BrickBroken => {
                            self.events.push(Event::BrickBroken { pos: tile_center });
                        }
                        crate::arena::TileHit::None => {}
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
                        // Active energy shield soaks 65% of the damage.
                        let raw = if self.tanks[ti].skill_t[1] > 0.0 {
                            BULLET_DAMAGE * SHIELD_DAMP
                        } else {
                            BULLET_DAMAGE
                        };
                        let dmg = raw.min(self.tanks[ti].hp);
                        self.tanks[ti].hp -= dmg;
                        self.tanks[ti].dmg_taken += dmg;
                        self.tanks[owner].hits += 1;
                        self.tanks[owner].dmg_dealt += dmg;
                        self.events.push(Event::Hit { tank: ti, pos, dmg });
                        if self.tanks[ti].hp <= 0.0 {
                            self.tanks[ti].alive = false;
                            self.tanks[ti].deaths += 1;
                            self.tanks[ti].respawn_timer = RESPAWN_DELAY;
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
        let spawns = spawn_points();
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
        t.hp = TANK_HP;
        t.alive = true;
        t.shield = SPAWN_SHIELD;
        t.cooldown = 0.0;
        t.respawn_timer = 0.0;
        t.control = Control::IDLE;
        t.turret_ang = (Vec2::new(WORLD_W * 0.5, WORLD_H * 0.5) - pos).angle();
        t.body_ang = t.turret_ang;
        t.spawn_index = 0;
        t.skill_cd = [0.0; SKILL_COUNT];
        t.skill_t = [0.0; SKILL_COUNT];
        t.emp_t = 0.0;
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
        let spawns = spawn_points();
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
            t.spawn_index = spawn_index;
        }
        self.round_time = self.round_duration;
        self.round_over = None;
        self.round_cooldown = 0.0;
        self.events.push(Event::RoundStart {
            round: self.round,
            map_seed: self.map_seed,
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
