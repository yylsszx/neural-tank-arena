use macroquad::prelude::*;
use tanksim::{Rng, Vec2};

use crate::theme::{col, Painter, View, C_BRICK, C_CYAN, C_ORANGE};

const MAX_PARTICLES: usize = 2600;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Spark,
    Smoke,
    Debris,
    Ring,
    Flash,
}

#[derive(Clone)]
struct Particle {
    pos: Vec2,
    vel: Vec2,
    life: f32,
    max_life: f32,
    size: f32,
    color: Color,
    kind: Kind,
    drag: f32,
    rot: f32,
    spin: f32,
}

#[derive(Clone)]
struct TrackMark {
    pos: Vec2,
    ang: f32,
    life: f32,
    max_life: f32,
}

#[derive(Clone)]
pub struct Floater {
    pub pos: Vec2,
    pub text: String,
    pub color: Color,
    pub life: f32,
    pub max_life: f32,
    pub size: f32,
}

pub struct Fx {
    particles: Vec<Particle>,
    tracks: Vec<TrackMark>,
    pub floaters: Vec<Floater>,
    pub shake: f32,
    pub flash: f32,
    /// Live particle budget: emitters early-out when it is reached
    /// (developer quality control on weak / touch devices).
    pub cap: usize,
    /// Emission density (0.25 .. 1): scales how many particles each burst
    /// spawns. 1.0 = full spectacle, lower keeps weak devices smooth.
    pub density: f32,
    rng: Rng,
}

fn fade(color: Color, f: f32) -> Color {
    Color::new(color.r, color.g, color.b, color.a * f.clamp(0.0, 1.0))
}

impl Fx {
    pub fn new() -> Self {
        Self {
            particles: Vec::with_capacity(MAX_PARTICLES),
            tracks: Vec::with_capacity(512),
            floaters: Vec::with_capacity(32),
            shake: 0.0,
            flash: 0.0,
            cap: MAX_PARTICLES,
            density: 1.0,
            rng: Rng::new(0xA11CE),
        }
    }

    pub fn clear(&mut self) {
        self.particles.clear();
        self.tracks.clear();
        self.floaters.clear();
        self.shake = 0.0;
        self.flash = 0.0;
    }

    pub fn update(&mut self, dt: f32) {
        for p in self.particles.iter_mut() {
            p.life -= dt;
            p.pos += p.vel * dt;
            let d = (1.0 - p.drag * dt).clamp(0.0, 1.0);
            p.vel = p.vel * d;
            p.rot += p.spin * dt;
            if p.kind == Kind::Smoke {
                p.size += dt * 26.0;
            }
        }
        self.particles.retain(|p| p.life > 0.0);
        for t in self.tracks.iter_mut() {
            t.life -= dt;
        }
        self.tracks.retain(|t| t.life > 0.0);
        for f in self.floaters.iter_mut() {
            f.life -= dt;
            f.pos.y -= dt * 22.0;
        }
        self.floaters.retain(|f| f.life > 0.0);
        self.shake *= (-7.0 * dt).exp();
        self.flash *= (-9.0 * dt).exp();
    }

    pub fn add_shake(&mut self, v: f32) {
        self.shake = (self.shake + v).min(26.0);
    }

    /// Live particle count (for the dev perf readout).
    pub fn particle_count(&self) -> usize {
        self.particles.len()
    }

    #[inline]
    fn full(&self) -> bool {
        self.particles.len() >= self.cap
    }

    /// Scale an emit count by the active density (quality control).
    #[inline]
    fn scaled(&self, n: usize) -> usize {
        (n as f32 * self.density).ceil() as usize
    }

    fn spark_rng(
        &mut self,
        pos: Vec2,
        dir: Vec2,
        color: Color,
        speed_lo: f32,
        speed_hi: f32,
        life: f32,
    ) {
        let speed = self.rng.range(speed_lo, speed_hi);
        self.spark_at(pos, dir, color, speed, life);
    }

    fn spark_at(&mut self, pos: Vec2, dir: Vec2, color: Color, speed: f32, life: f32) {
        if self.full() {
            return;
        }
        let jitter = self.rng.range(-0.9, 0.9);
        let vel = dir.rotate(jitter) * speed;
        self.particles.push(Particle {
            pos,
            vel,
            life,
            max_life: life,
            size: self.rng.range(1.2, 2.4),
            color,
            kind: Kind::Spark,
            drag: 2.2,
            rot: 0.0,
            spin: 0.0,
        });
    }

    pub fn muzzle(&mut self, pos: Vec2, angle: f32, color: Color) {
        let dir = Vec2::from_angle(angle);
        for _ in 0..self.scaled(4) {
            self.spark_rng(pos, dir, col(0xFFE6A3, 0.95), 180.0, 340.0, 0.12);
        }
        if !self.full() {
            self.particles.push(Particle {
                pos,
                vel: dir * 40.0,
                life: 0.06,
                max_life: 0.06,
                size: 7.0,
                color: Color::new(1.0, 0.88, 0.55, 0.8),
                kind: Kind::Flash,
                drag: 0.0,
                rot: 0.0,
                spin: 0.0,
            });
        }
        let _ = color;
    }

    pub fn hit(&mut self, pos: Vec2, color: Color) {
        for _ in 0..self.scaled(10) {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            self.spark_rng(pos, Vec2::from_angle(a), color, 80.0, 260.0, 0.22);
        }
        if !self.full() {
            self.particles.push(Particle {
                pos,
                vel: Vec2::ZERO,
                life: 0.1,
                max_life: 0.1,
                size: 14.0,
                color: Color::new(1.0, 1.0, 1.0, 0.5),
                kind: Kind::Flash,
                drag: 0.0,
                rot: 0.0,
                spin: 0.0,
            });
        }
    }

    pub fn explosion(&mut self, pos: Vec2, color: Color) {
        for _ in 0..self.scaled(26) {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            let sp = self.rng.range(90.0, 430.0);
            let life = self.rng.range(0.25, 0.6);
            self.spark_at(pos, Vec2::from_angle(a), color, sp, life);
        }
        for _ in 0..self.scaled(9) {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            self.particles.push(Particle {
                pos: pos + Vec2::from_angle(a) * self.rng.range(0.0, 14.0),
                vel: Vec2::from_angle(a) * self.rng.range(10.0, 55.0),
                life: self.rng.range(0.5, 1.2),
                max_life: 1.2,
                size: self.rng.range(9.0, 20.0),
                color: Color::new(0.35, 0.33, 0.30, 0.30),
                kind: Kind::Smoke,
                drag: 0.6,
                rot: 0.0,
                spin: 0.0,
            });
        }
        if !self.full() {
            self.particles.push(Particle {
                pos,
                vel: Vec2::ZERO,
                life: 0.22,
                max_life: 0.22,
                size: 7.0,
                color: Color::new(0.45, 0.56, 0.52, 0.22),
                kind: Kind::Ring,
                drag: 0.0,
                rot: 0.0,
                spin: 0.0,
            });
            self.particles.push(Particle {
                pos,
                vel: Vec2::ZERO,
                life: 0.12,
                max_life: 0.12,
                size: 44.0,
                color: Color::new(0.95, 0.70, 0.32, 0.6),
                kind: Kind::Flash,
                drag: 0.0,
                rot: 0.0,
                spin: 0.0,
            });
        }
        self.add_shake(13.0);
        self.flash = (self.flash + 0.35).min(0.7);
    }

    pub fn brick(&mut self, pos: Vec2, broken: bool) {
        let n = self.scaled(if broken { 8 } else { 3 });
        for _ in 0..n {
            if self.full() {
                break;
            }
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            self.particles.push(Particle {
                pos,
                vel: Vec2::from_angle(a) * self.rng.range(40.0, 170.0),
                life: self.rng.range(0.3, 0.7),
                max_life: 0.7,
                size: self.rng.range(2.0, 4.5),
                color: col(C_BRICK, 1.0),
                kind: Kind::Debris,
                drag: 1.2,
                rot: a,
                spin: self.rng.range(-9.0, 9.0),
            });
        }
        if broken && !self.full() {
            for _ in 0..self.scaled(4) {
                self.particles.push(Particle {
                    pos: pos + Vec2::new(self.rng.range(-10.0, 10.0), self.rng.range(-10.0, 10.0)),
                    vel: Vec2::new(self.rng.range(-20.0, 20.0), self.rng.range(-40.0, -8.0)),
                    life: self.rng.range(0.4, 0.9),
                    max_life: 0.9,
                    size: self.rng.range(7.0, 13.0),
                    color: Color::new(0.4, 0.32, 0.25, 0.24),
                    kind: Kind::Smoke,
                    drag: 0.9,
                    rot: 0.0,
                    spin: 0.0,
                });
            }
        }
        self.add_shake(if broken { 2.0 } else { 0.8 });
    }

    /// Shell splashed down into open water.
    pub fn splash(&mut self, pos: Vec2) {
        for _ in 0..self.scaled(6) {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            self.particles.push(Particle {
                pos,
                vel: Vec2::from_angle(a) * self.rng.range(30.0, 90.0),
                life: self.rng.range(0.25, 0.5),
                max_life: 0.5,
                size: self.rng.range(1.5, 3.0),
                color: Color::new(0.52, 0.63, 0.60, 0.7),
                kind: Kind::Spark,
                drag: 1.4,
                rot: 0.0,
                spin: 0.0,
            });
        }
        if !self.full() {
            self.particles.push(Particle {
                pos,
                vel: Vec2::ZERO,
                life: 0.35,
                max_life: 0.35,
                size: 12.0,
                color: Color::new(0.50, 0.60, 0.58, 0.3),
                kind: Kind::Ring,
                drag: 0.0,
                rot: 0.0,
                spin: 0.0,
            });
        }
    }

    /// Shell absorbed by rubble / rubble collapsed to open ground.
    pub fn rubble(&mut self, pos: Vec2, broken: bool) {
        let n = self.scaled(if broken { 10 } else { 3 });
        for _ in 0..n {
            if self.full() {
                break;
            }
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            self.particles.push(Particle {
                pos,
                vel: Vec2::from_angle(a) * self.rng.range(50.0, 200.0),
                life: self.rng.range(0.3, 0.75),
                max_life: 0.75,
                size: self.rng.range(2.0, 5.0),
                color: Color::new(0.44, 0.42, 0.38, 1.0),
                kind: Kind::Debris,
                drag: 1.1,
                rot: a,
                spin: self.rng.range(-9.0, 9.0),
            });
        }
        if broken && !self.full() {
            self.particles.push(Particle {
                pos,
                vel: Vec2::ZERO,
                life: 0.2,
                max_life: 0.2,
                size: 10.0,
                color: Color::new(0.85, 0.82, 0.75, 0.45),
                kind: Kind::Ring,
                drag: 0.0,
                rot: 0.0,
                spin: 0.0,
            });
        }
        self.add_shake(if broken { 1.2 } else { 0.4 });
    }

    pub fn spark(&mut self, pos: Vec2) {
        for _ in 0..self.scaled(3) {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            self.spark_rng(
                pos,
                Vec2::from_angle(a),
                col(C_ORANGE, 0.9),
                50.0,
                180.0,
                0.18,
            );
        }
    }

    pub fn shield(&mut self, pos: Vec2) {
        if !self.full() {
            self.particles.push(Particle {
                pos,
                vel: Vec2::ZERO,
                life: 0.25,
                max_life: 0.25,
                size: 4.0,
                color: col(C_CYAN, 0.55),
                kind: Kind::Ring,
                drag: 0.0,
                rot: 0.0,
                spin: 0.0,
            });
        }
        for _ in 0..self.scaled(6) {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            self.spark_rng(pos, Vec2::from_angle(a), col(C_CYAN, 0.9), 30.0, 120.0, 0.2);
        }
    }

    pub fn respawn(&mut self, pos: Vec2, color: Color) {
        if !self.full() {
            self.particles.push(Particle {
                pos,
                vel: Vec2::ZERO,
                life: 0.45,
                max_life: 0.45,
                size: 2.0,
                color: fade(color, 0.7),
                kind: Kind::Ring,
                drag: 0.0,
                rot: 0.0,
                spin: 0.0,
            });
        }
        for _ in 0..self.scaled(14) {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            self.spark_rng(pos, Vec2::from_angle(a), color, 20.0, 90.0, 0.5);
        }
    }

    pub fn track(&mut self, pos: Vec2, ang: f32) {
        if self.tracks.len() > 700 {
            self.tracks.remove(0);
        }
        self.tracks.push(TrackMark {
            pos,
            ang,
            life: 2.6,
            max_life: 2.6,
        });
    }

    /// Big expanding ring for skill activations (EMP burst, shield up).
    pub fn skill_ring(&mut self, pos: Vec2, color: Color, sparks: usize) {
        if !self.full() {
            self.particles.push(Particle {
                pos,
                vel: Vec2::ZERO,
                life: 0.55,
                max_life: 0.55,
                size: 7.0,
                color: fade(color, 0.65),
                kind: Kind::Ring,
                drag: 0.0,
                rot: 0.0,
                spin: 0.0,
            });
        }
        for _ in 0..self.scaled(sparks) {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            self.spark_rng(pos, Vec2::from_angle(a), color, 60.0, 260.0, 0.3);
        }
    }

    /// Smoke screen pop: a dense puff cluster where the cloud forms.
    pub fn smoke_pop(&mut self, pos: Vec2) {
        if self.full() {
            return;
        }
        for _ in 0..self.scaled(18) {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            let r = self.rng.range(6.0, 40.0);
            let at = pos + Vec2::from_angle(a) * r;
            self.particles.push(Particle {
                pos: at,
                vel: Vec2::from_angle(a) * self.rng.range(12.0, 42.0),
                life: self.rng.range(0.7, 1.3),
                max_life: 1.3,
                size: self.rng.range(8.0, 16.0),
                color: Color::new(0.62, 0.58, 0.52, 0.55),
                kind: Kind::Smoke,
                drag: 1.6,
                rot: 0.0,
                spin: 0.0,
            });
        }
    }

    /// Rising green cross sparks while field repair is channelling.
    pub fn repair_tick(&mut self, pos: Vec2) {
        for _ in 0..self.scaled(4) {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            let r = self.rng.range(0.0, 14.0);
            let at = pos + Vec2::from_angle(a) * r;
            self.spark_rng(
                at,
                Vec2::new(0.0, -1.0),
                col(crate::theme::C_GREEN, 0.95),
                20.0,
                60.0,
                0.35,
            );
        }
    }

    /// Dash burst: speed streaks behind the hull.
    pub fn dash_streak(&mut self, pos: Vec2, ang: f32, color: Color) {
        let back = Vec2::from_angle(ang + std::f32::consts::PI);
        for k in 0..self.scaled(3) {
            let off = (k as f32 - 1.0) * 7.0;
            let perp = Vec2::from_angle(ang + std::f32::consts::PI * 0.5) * off;
            self.spark_rng(
                pos + back * 14.0 + perp,
                back,
                fade(color, 0.8),
                120.0,
                240.0,
                0.22,
            );
        }
    }

    pub fn float(&mut self, pos: Vec2, text: &str, color: Color, size: f32) {
        self.floaters.push(Floater {
            pos,
            text: text.to_string(),
            color,
            life: 0.9,
            max_life: 0.9,
            size,
        });
    }

    pub fn draw_tracks(&self, p: &Painter, v: &View) {
        for t in self.tracks.iter() {
            let f = (t.life / t.max_life).clamp(0.0, 1.0);
            let (sx, sy) = v.pt(t.pos);
            let n = Vec2::from_angle(t.ang + std::f32::consts::FRAC_PI_2);
            let dir = Vec2::from_angle(t.ang);
            for side in [-1.0f32, 1.0] {
                let c = t.pos + n * (side * 9.0);
                let a = c - dir * 2.5;
                let b = c + dir * 2.5;
                let _ = (sx, sy);
                p.line(
                    v.pt(a).0,
                    v.pt(a).1,
                    v.pt(b).0,
                    v.pt(b).1,
                    (2.2 * v.scale).max(0.5),
                    Color::new(0.0, 0.0, 0.0, 0.32 * f),
                );
            }
        }
    }

    pub fn draw_particles(&self, p: &Painter, v: &View) {
        for part in self.particles.iter() {
            let f = (part.life / part.max_life).clamp(0.0, 1.0);
            let (sx, sy) = v.pt(part.pos);
            match part.kind {
                Kind::Spark => {
                    let tail = part.pos - part.vel * 0.018;
                    let (tx, ty) = v.pt(tail);
                    p.line(
                        sx,
                        sy,
                        tx,
                        ty,
                        (part.size * v.scale).max(0.6),
                        fade(part.color, f),
                    );
                    p.circle(
                        sx,
                        sy,
                        (part.size * 0.7 * v.scale).max(0.3),
                        fade(part.color, f),
                    );
                }
                Kind::Smoke => {
                    p.circle(sx, sy, part.size * v.scale, fade(part.color, f * 0.8));
                }
                Kind::Debris => {
                    p.quad(
                        sx,
                        sy,
                        part.size * 2.0 * v.scale,
                        part.size * v.scale,
                        part.rot,
                        fade(part.color, f),
                    );
                }
                Kind::Ring => {
                    let r = (part.size + (1.0 - f) * 26.0) * v.scale;
                    p.circle_lines(sx, sy, r, (1.6 * v.scale).max(0.6), fade(part.color, f));
                }
                Kind::Flash => {
                    p.circle(
                        sx,
                        sy,
                        part.size * v.scale * (0.6 + f * 0.6),
                        fade(part.color, f),
                    );
                }
            }
        }
    }
}
