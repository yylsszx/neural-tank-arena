mod audio;
mod fx;
mod render;
mod theme;
mod ui;

use macroquad::prelude::*;
use tanksim::nn::{BrainMeta, BrainPack, HIDDEN, INPUTS, OUTPUTS};
use tanksim::{Brain, Control, Event, Vec2, World, TICK};

use audio::{Sfx, SfxKind};
use fx::Fx;
use theme::*;

pub struct FeedEntry {
    pub killer: usize,
    pub victim: usize,
    pub t: f32,
}

pub struct Banner {
    pub title: String,
    pub sub: String,
    pub t: f32,
    pub max: f32,
    pub color: Color,
}

pub struct App {
    pub brains: Vec<Brain>,
    pub meta: BrainMeta,
    pub world: World,
    pub fonts: Fonts,
    pub sfx: Option<Sfx>,
    pub fx: Fx,
    pub hidden: Vec<[f32; HIDDEN]>,
    pub outputs: Vec<[f32; OUTPUTS]>,
    pub focus: Option<usize>,
    pub paused: bool,
    pub speed: u32,
    pub started: bool,
    pub accum: f32,
    pub clock: f32,
    pub fps: f32,
    pub hit_flash: [f32; 8],
    pub feed: Vec<FeedEntry>,
    pub banner: Option<Banner>,
    track_accum: f32,
    skill_fx_accum: f32,
}

impl App {
    fn new(fonts: Fonts, sfx: Option<Sfx>, pack: BrainPack) -> Self {
        assert!(pack.brains.len() >= 8, "need 8 evolved brains");
        assert!(
            pack.brains[0].is_valid() && pack.meta.inputs == INPUTS && pack.meta.outputs == OUTPUTS,
            "stale or invalid brain weights: expected {}->{}->{} but weights.json says {}->{}->{}; retrain and rebuild",
            INPUTS,
            HIDDEN,
            OUTPUTS,
            pack.meta.inputs,
            pack.meta.hidden,
            pack.meta.outputs
        );
        let n = pack.brains.len().min(8);
        let brains = pack.brains[..n].to_vec();
        let mut world = World::new(0x51EE_D2025, 8, 8, 12);
        world.clear_events();
        Self {
            brains,
            meta: pack.meta,
            world,
            fonts,
            sfx,
            fx: Fx::new(),
            hidden: vec![[0.0; HIDDEN]; 8],
            outputs: vec![[0.0; OUTPUTS]; 8],
            focus: None,
            paused: false,
            speed: 1,
            started: false,
            accum: 0.0,
            clock: 0.0,
            fps: 0.0,
            hit_flash: [0.0; 8],
            feed: Vec::new(),
            banner: None,
            track_accum: 0.0,
            skill_fx_accum: 0.0,
        }
    }

    fn start(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        self.paused = false;
        self.new_match();
        if let Some(sfx) = &mut self.sfx {
            sfx.play(SfxKind::Ui, 0.6);
        }
    }

    fn new_match(&mut self) {
        let seed = ((get_time() * 1_000_000.0) as u64) ^ 0x9E37_79B9_7F4A_7C15;
        self.world = World::new(seed, 8, 8, 12);
        self.world.clear_events();
        self.fx.clear();
        self.feed.clear();
        self.accum = 0.0;
        self.hit_flash = [0.0; 8];
        self.track_accum = 0.0;
        self.hidden = vec![[0.0; HIDDEN]; 8];
        self.outputs = vec![[0.0; OUTPUTS]; 8];
        self.banner = Some(Banner {
            title: "ROUND 01".to_string(),
            sub: format!(
                "SECTOR {:04X}  ·  8 AUTONOMOUS UNITS DEPLOYED",
                (seed & 0xFFFF) as u16
            ),
            t: 3.4,
            max: 3.4,
            color: col(C_CYAN, 1.0),
        });
    }

    fn update(&mut self, dt: f32) {
        self.clock += dt;
        let inst = 1.0 / dt.max(0.0001);
        self.fps = if self.fps <= 0.1 {
            inst
        } else {
            self.fps * 0.92 + inst * 0.08
        };
        self.fx.update(dt);
        for f in self.hit_flash.iter_mut() {
            *f = (*f - dt * 7.5).max(0.0);
        }
        if let Some(b) = &mut self.banner {
            b.t -= dt;
            if b.t <= 0.0 {
                self.banner = None;
            }
        }
        self.feed.retain(|e| self.clock - e.t < 6.5);

        self.handle_input();

        if !self.started || self.paused {
            return;
        }

        self.accum += dt * self.speed as f32;
        let mut steps = 0;
        while self.accum >= TICK && steps < 24 {
            self.simulate_tick();
            self.accum -= TICK;
            steps += 1;
        }
        if steps >= 24 {
            self.accum = 0.0;
        }
        if steps > 0 {
            self.process_events();
        }

        self.track_accum += dt * self.speed as f32;
        if self.track_accum >= 0.055 {
            self.track_accum = 0.0;
            self.sample_tracks();
        }
    }

    fn simulate_tick(&mut self) {
        let App {
            world,
            brains,
            hidden,
            outputs,
            fx,
            sfx,
            skill_fx_accum,
            ..
        } = self;
        *skill_fx_accum += TICK;
        let emit_fx = *skill_fx_accum >= 0.1;
        if emit_fx {
            *skill_fx_accum = 0.0;
        }
        for i in 0..world.tanks.len() {
            let brain = world.tanks[i].brain;
            let alive = world.tanks[i].alive;
            let Some(b) = brain else {
                continue;
            };
            if b >= brains.len() {
                continue;
            }
            if !alive {
                world.tanks[i].control = Control::IDLE;
                continue;
            }
            let mut obs = [0.0f32; INPUTS];
            world.observe_tank(i, &mut obs);
            brains[b].forward(&obs, &mut hidden[b], &mut outputs[b]);
            world.tanks[i].control = Control::from_outputs(&outputs[b]);
        }
        // Continuous skill side-FX (throttled): dash streaks, repair sparks,
        // EMP-stun arcs on frozen turrets.
        if emit_fx {
            let center = Vec2::new(tanksim::WORLD_W * 0.5, tanksim::WORLD_H * 0.5);
            for t in world.tanks.iter() {
                if !t.alive {
                    continue;
                }
                let c = tank_color(t.id);
                if t.skill_t[0] > 0.0 {
                    fx.dash_streak(t.pos, t.body_ang, c);
                }
                if t.skill_t[2] > 0.0 {
                    fx.repair_tick(t.pos + Vec2::new(0.0, -16.0));
                }
                if t.emp_t > 0.0 {
                    fx.skill_ring(t.pos, Color::new(0.62, 0.75, 1.0, 0.8), 2);
                    if let Some(sfx) = sfx.as_mut() {
                        let v =
                            (1.0 - center.dist(t.pos) / (tanksim::WORLD_W * 0.95)).clamp(0.14, 1.0)
                                * 0.12;
                        sfx.play(SfxKind::Ui, v);
                    }
                }
            }
        }
        world.step(TICK);
    }

    fn sample_tracks(&mut self) {
        let mut marks = Vec::with_capacity(8);
        for t in self.world.tanks.iter() {
            if t.alive && t.vel.len() > 26.0 {
                marks.push((t.pos, t.body_ang));
            }
        }
        for (pos, ang) in marks {
            self.fx.track(pos, ang);
        }
    }

    fn volume_at(&self, pos: Vec2) -> f32 {
        let center = Vec2::new(tanksim::WORLD_W * 0.5, tanksim::WORLD_H * 0.5);
        (1.0 - center.dist(pos) / (tanksim::WORLD_W * 0.95)).clamp(0.14, 1.0)
    }

    fn process_events(&mut self) {
        let events = self.world.take_events();
        for ev in events {
            match ev {
                Event::Shot { tank, pos, angle } => {
                    let c = tank_color(tank);
                    self.fx.muzzle(pos, angle, c);
                    self.fx.add_shake(0.3);
                    let v = self.volume_at(pos) * 0.42;
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Shot, v);
                    }
                }
                Event::Hit { tank, pos, .. } => {
                    let c = tank_color(tank);
                    self.fx.hit(pos, c);
                    self.hit_flash[tank] = 1.0;
                    let v = self.volume_at(pos) * 0.5;
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Hit, v);
                    }
                }
                Event::Shield { pos } => {
                    self.fx.shield(pos);
                    let v = self.volume_at(pos) * 0.35;
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Shield, v);
                    }
                }
                Event::Kill {
                    killer,
                    victim,
                    pos,
                } => {
                    self.fx.explosion(pos, tank_color(victim));
                    self.fx.add_shake(6.0);
                    self.feed.push(FeedEntry {
                        killer,
                        victim,
                        t: self.clock,
                    });
                    if self.feed.len() > 12 {
                        self.feed.remove(0);
                    }
                    self.fx.float(
                        pos + Vec2::new(0.0, -8.0),
                        &format!("{} DOWN", CALLSIGNS[victim]),
                        tank_color(victim),
                        9.5,
                    );
                    let v = self.volume_at(pos) * 0.75;
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Boom, v);
                    }
                }
                Event::Spark { pos } => {
                    self.fx.spark(pos);
                }
                Event::Evade { tank, pos } => {
                    self.fx.float(
                        pos + Vec2::new(0.0, -15.0),
                        "EVADE",
                        Color::new(0.45, 1.0, 1.0, 1.0),
                        9.5,
                    );
                    self.fx.shield(pos);
                    let _ = tank;
                }
                Event::Skill { tank, kind } => {
                    let c = tank_color(tank);
                    let pos = self.world.tanks[tank].pos;
                    match kind {
                        0 => {
                            self.fx.dash_streak(pos, self.world.tanks[tank].body_ang, c);
                            self.fx.float(pos + Vec2::new(0.0, -22.0), "DASH", Color::new(1.0, 0.92, 0.5, 1.0), 9.0);
                            if let Some(sfx) = &mut self.sfx {
                                sfx.play(SfxKind::Shot, 0.25);
                            }
                        }
                        1 => {
                            self.fx.skill_ring(pos, Color::new(0.42, 1.0, 0.66, 1.0), 12);
                            self.fx.float(pos + Vec2::new(0.0, -22.0), "SHIELD", Color::new(0.42, 1.0, 0.66, 1.0), 9.0);
                            if let Some(sfx) = &mut self.sfx {
                                sfx.play(SfxKind::Shield, 0.5);
                            }
                        }
                        2 => {
                            self.fx.skill_ring(pos, col(C_GREEN, 1.0), 10);
                            self.fx.float(pos + Vec2::new(0.0, -22.0), "REPAIR", col(C_GREEN, 1.0), 9.0);
                            if let Some(sfx) = &mut self.sfx {
                                sfx.play(SfxKind::Spawn, 0.4);
                            }
                        }
                        3 => {
                            self.fx.smoke_pop(pos);
                            self.fx.float(pos + Vec2::new(0.0, -22.0), "SMOKE", Color::new(0.75, 0.8, 0.9, 1.0), 9.0);
                            if let Some(sfx) = &mut self.sfx {
                                sfx.play(SfxKind::Brick, 0.35);
                            }
                        }
                        4 => {
                            self.fx.skill_ring(pos, col(C_ORANGE, 1.0), 26);
                            self.fx.add_shake(3.0);
                            self.fx.float(pos + Vec2::new(0.0, -22.0), "EMP", col(C_ORANGE, 1.0), 9.5);
                            if let Some(sfx) = &mut self.sfx {
                                sfx.play(SfxKind::Boom, 0.3);
                            }
                        }
                        _ => {}
                    }
                }
                Event::BrickHit { pos } => {
                    self.fx.brick(pos, false);
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Brick, 0.28);
                    }
                }
                Event::BrickBroken { pos } => {
                    self.fx.brick(pos, true);
                    let v = self.volume_at(pos) * 0.4;
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Brick, v);
                    }
                }
                Event::Respawn { tank, pos } => {
                    self.fx.respawn(pos, tank_color(tank));
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Spawn, 0.3);
                    }
                }
                Event::RoundStart { round, map_seed } => {
                    self.fx.clear();
                    self.hit_flash = [0.0; 8];
                    self.banner = Some(Banner {
                        title: format!("ROUND {:02}", round),
                        sub: format!(
                            "SECTOR {:04X}  ·  8 AUTONOMOUS UNITS DEPLOYED",
                            (map_seed & 0xFFFF) as u16
                        ),
                        t: 3.2,
                        max: 3.2,
                        color: col(C_CYAN, 1.0),
                    });
                }
                Event::RoundEnd { winner } => {
                    let (title, color) = match winner {
                        Some(w) => (format!("{} TAKES THE SECTOR", CALLSIGNS[w]), tank_color(w)),
                        None => ("SECTOR TIME EXPIRED".to_string(), col(C_ORANGE, 1.0)),
                    };
                    self.banner = Some(Banner {
                        title,
                        sub: "REDEPLOYING IN 5 SECONDS  ·  SAME EIGHT BRAINS".to_string(),
                        t: 4.6,
                        max: 4.6,
                        color,
                    });
                    self.fx.add_shake(4.0);
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Boom, 0.45);
                        sfx.play(SfxKind::Spawn, 0.4);
                    }
                }
            }
        }
    }

    fn handle_input(&mut self) {
        let p = Painter::new();
        if !self.started {
            if is_mouse_button_pressed(MouseButton::Left) || is_key_pressed(KeyCode::Space) {
                self.start();
            }
            return;
        }

        let (mx, my) = mouse_position();
        let bx = (mx - p.ox) / p.s;
        let by = (my - p.oy) / p.s;
        let click = is_mouse_button_pressed(MouseButton::Left);

        if click {
            let m = macroquad::prelude::Vec2::new(bx, by);
            if ui::pause_rect().contains(m) {
                self.paused = !self.paused;
                self.click_sound();
                return;
            }
            if ui::speed_rect().contains(m) {
                self.speed = match self.speed {
                    1 => 2,
                    2 => 4,
                    _ => 1,
                };
                self.click_sound();
                return;
            }
            if ui::sound_rect().contains(m) {
                if let Some(sfx) = &mut self.sfx {
                    sfx.enabled = !sfx.enabled;
                }
                self.paused = false;
                self.click_sound();
                return;
            }
            if ui::restart_rect().contains(m) {
                self.new_match();
                self.click_sound();
                return;
            }
            for i in 0..8 {
                if ui::card_rect(i).contains(m) {
                    self.focus = if self.focus == Some(i) { None } else { Some(i) };
                    self.click_sound();
                    return;
                }
            }
            if bx >= ARENA_X && bx <= ARENA_X + ARENA_W && by >= ARENA_Y && by <= ARENA_Y + ARENA_H
            {
                let view = View::new(Vec2::ZERO);
                let wx = (bx - view.ox) / view.scale;
                let wy = (by - view.oy) / view.scale;
                let mut best: Option<(usize, f32)> = None;
                for (i, t) in self.world.tanks.iter().enumerate() {
                    if !t.alive {
                        continue;
                    }
                    let d = t.pos.dist(Vec2::new(wx, wy));
                    if d < 58.0 && best.map(|b| d < b.1).unwrap_or(true) {
                        best = Some((i, d));
                    }
                }
                self.focus = best.map(|b| b.0);
                if self.focus.is_some() {
                    self.click_sound();
                }
            }
        }

        if is_key_pressed(KeyCode::Space) {
            self.paused = !self.paused;
            self.click_sound();
        }
        if is_key_pressed(KeyCode::F) {
            self.speed = match self.speed {
                1 => 2,
                2 => 4,
                _ => 1,
            };
        }
        if is_key_pressed(KeyCode::R) {
            self.new_match();
        }
        if is_key_pressed(KeyCode::M) {
            if let Some(sfx) = &mut self.sfx {
                sfx.enabled = !sfx.enabled;
            }
        }
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Key0) {
            self.focus = None;
        }
        let keys = [
            KeyCode::Key1,
            KeyCode::Key2,
            KeyCode::Key3,
            KeyCode::Key4,
            KeyCode::Key5,
            KeyCode::Key6,
            KeyCode::Key7,
            KeyCode::Key8,
        ];
        for (i, k) in keys.iter().enumerate() {
            if is_key_pressed(*k) {
                self.focus = if self.focus == Some(i) { None } else { Some(i) };
            }
        }
    }

    fn click_sound(&mut self) {
        if let Some(sfx) = &mut self.sfx {
            sfx.play(SfxKind::Ui, 0.35);
        }
    }

    fn draw(&self) {
        let p = Painter::new();
        clear_background(col(C_BG, 1.0));
        // ambient light
        p.circle(
            BASE_W * 0.5,
            BASE_H * 0.52,
            760.0,
            Color::new(0.06, 0.3, 0.4, 0.035),
        );
        p.circle(
            ARENA_X + ARENA_W * 0.5,
            ARENA_Y + ARENA_H * 0.5,
            420.0,
            Color::new(0.08, 0.35, 0.45, 0.02),
        );

        let shake = if self.started {
            let a = self.fx.shake;
            Vec2::new(
                (self.clock * 71.0).sin() * a,
                (self.clock * 63.0).cos() * a * 0.8,
            )
        } else {
            Vec2::ZERO
        };
        let view = View::new(shake);
        render::draw_arena(self, &p, &view);
        if self.paused && self.started {
            ui::draw_pause_overlay(self, &p);
        }
        ui::draw_hud(self, &p);
        if !self.started {
            ui::draw_intro(self, &p);
        }
    }
}

fn window_conf() -> Conf {
    Conf {
        window_title: "Neural Tank Arena".to_string(),
        window_width: 1600,
        window_height: 900,
        high_dpi: false,
        fullscreen: false,
        sample_count: 4,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let fonts = Fonts::load();
    let sfx = Sfx::load().await;
    let pack: BrainPack = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/weights.json"
    )))
    .expect("embedded trained brains");
    let mut app = App::new(fonts, sfx, pack);
    loop {
        let dt = get_frame_time().clamp(0.0001, 0.05);
        app.update(dt);
        app.draw();
        next_frame().await;
    }
}
