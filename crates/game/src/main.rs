mod audio;
mod dev;
mod fx;
mod render;
mod theme;
mod touch;
mod ui;

use macroquad::prelude::*;
use tanksim::evolve::Evolution;
use tanksim::nn::{BrainMeta, BrainPack, HIDDEN, INPUTS, OUTPUTS};
use tanksim::{wrap_pi, Brain, Control, Event, Vec2, World, TICK};
use theme::BattleCam;

use audio::{Sfx, SfxKind};
use fx::Fx;
use render::TerrainCache;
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

/// Live state of the Warden's downloadable "small model": a 94-144-9 MLP
/// policy (NOT an LLM, ~13k params, a few tens of KB) that decides the
/// order-keeper's actions in microseconds. The default brain is downloaded
/// from the cloud the page is served from; the compiled-in checkpoint is
/// the offline fallback, and the dev console can hot-swap in any other
/// Brain pack (cloud URL reload or a local JSON file).
pub struct WardenState {
    pub brain: tanksim::nn::Brain,
    /// Provenance label: CLOUD / EMBEDDED / URL / FILE.
    pub source: &'static str,
    /// Where the model was actually fetched from.
    pub origin: String,
    pub meta_note: String,
    pub hidden: [f32; HIDDEN],
    pub out: [f32; OUTPUTS],
    /// Decisions made since this model was loaded.
    pub decisions: u64,
    /// EMA of per-decision inference wall time (microseconds).
    pub infer_us: f32,
    /// The compiled-in factory model (offline fallback / hot-swap target).
    pub factory: tanksim::nn::Brain,
}

impl WardenState {
    fn new(
        brain: tanksim::nn::Brain,
        factory: tanksim::nn::Brain,
        source: &'static str,
        origin: &str,
        note: &str,
    ) -> Self {
        Self {
            brain,
            source,
            origin: origin.to_string(),
            meta_note: note.to_string(),
            hidden: [0.0; HIDDEN],
            out: [0.0; OUTPUTS],
            decisions: 0,
            infer_us: 0.0,
            factory,
        }
    }
}

/// Hidden evolution budget per frame, derived from the resolved quality
/// tier (AUTO governor): full speed when smooth, starved when the visible
/// framerate sags - the visible battle always wins over the hidden trainer.
pub fn evo_budget(app: &App) -> usize {
    match app.dev.resolved {
        0 => 48,
        1 => 24,
        _ => 8,
    }
}

pub struct App {
    pub brains: Vec<Brain>,
    pub meta: BrainMeta,
    /// Untouched factory weights, for resetting the live evolution.
    pub base_pack: BrainPack,
    pub world: World,
    pub fonts: Fonts,
    pub sfx: Option<Sfx>,
    pub fx: Fx,
    pub hidden: Vec<[f32; HIDDEN]>,
    pub outputs: Vec<[f32; OUTPUTS]>,
    pub focus: Option<usize>,
    pub paused: bool,
    pub speed: f32,
    pub started: bool,
    pub accum: f32,
    pub clock: f32,
    pub fps: f32,
    pub hit_flash: Vec<f32>,
    pub feed: Vec<FeedEntry>,
    pub banner: Option<Banner>,
    pub camera: BattleCam,
    pub dev: dev::DevState,
    /// Live browser evolution (None until started).
    pub evolution: Option<Evolution>,
    /// Evolved population waiting for the next round to go live.
    pub evolve_pending: Option<Vec<Brain>>,
    /// Tank index currently driven by the player (keyboard + mouse).
    pub player: Option<usize>,
    /// One-shot skill requests from the player this frame.
    pub player_skills: [bool; 5],
    /// Seconds of kill-cam slow motion remaining.
    pub slowmo_t: f32,
    pub terrain: TerrainCache,
    /// Cached observation of the focus tank (dev heat map).
    pub last_obs: [f32; tanksim::nn::INPUTS],
    /// Raw mouse position from the previous frame (free-camera pan).
    pub last_mouse: (f32, f32),
    /// The Warden order-keeper's cloud-delivered model (None = not loaded).
    pub warden: Option<WardenState>,
    /// Set by the dev console to re-fetch the cloud model next frame.
    pub warden_reload: bool,
    /// Poll timer for the JS file-picker model bridge.
    pub warden_poll_t: f32,
    /// Tablet-first touch controls (virtual sticks, buttons, gestures).
    pub touch: touch::TouchState,
    track_accum: f32,
    skill_fx_accum: f32,
}

impl App {
    fn new(fonts: Fonts, sfx: Option<Sfx>, pack: BrainPack, warden: Option<WardenState>) -> Self {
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
        let base_pack = pack.clone();
        Self {
            brains,
            meta: pack.meta,
            base_pack,
            world,
            fonts,
            sfx,
            fx: Fx::new(),
            hidden: vec![[0.0; HIDDEN]; 8],
            outputs: vec![[0.0; OUTPUTS]; 8],
            focus: None,
            paused: false,
            speed: 1.0,
            started: false,
            accum: 0.0,
            clock: 0.0,
            fps: 0.0,
            hit_flash: vec![0.0; 16],
            feed: Vec::new(),
            banner: None,
            camera: BattleCam::default(),
            dev: dev::DevState::new(),
            evolution: None,
            evolve_pending: None,
            player: None,
            player_skills: [false; 5],
            slowmo_t: 0.0,
            terrain: TerrainCache::new(),
            last_obs: [0.0; tanksim::nn::INPUTS],
            last_mouse: (0.0, 0.0),
            warden,
            warden_reload: false,
            warden_poll_t: 0.0,
            touch: touch::TouchState::new(),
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
        if self.world.tuning.warden_enabled && self.warden.is_some() {
            self.world.spawn_warden();
        }
        self.fx.clear();
        self.feed.clear();
        self.accum = 0.0;
        self.hit_flash = vec![0.0; self.world.tanks.len().max(16)];
        self.track_accum = 0.0;
        self.hidden = vec![[0.0; HIDDEN]; self.brains.len().max(8)];
        self.outputs = vec![[0.0; OUTPUTS]; self.brains.len().max(8)];
        self.player = None;
        self.banner = Some(Banner {
            title: "ROUND 01".to_string(),
            sub: format!(
                "{}  ·  8 AUTONOMOUS UNITS DEPLOYED",
                map_kind_name(self.world.arena.kind)
            ),
            t: 3.4,
            max: 3.4,
            color: col(C_CYAN, 1.0),
        });
    }

    /// Effective simulation speed multiplier (dev time scale x slow-mo).
    fn sim_scale(&self) -> f32 {
        let mut s = self.speed;
        if self.slowmo_t > 0.0 {
            s *= 0.25;
        }
        s
    }

    fn update(&mut self, dt: f32) {
        self.clock += dt;
        let inst = 1.0 / dt.max(0.0001);
        self.fps = if self.fps <= 0.1 {
            inst
        } else {
            self.fps * 0.92 + inst * 0.08
        };
        // Quality governor: drives FX density/cap and the hidden evolution
        // budget from the measured framerate (AUTO) or the manual pick.
        self.dev.auto_step(dt, self.fps);
        let (density, cap) = self.dev.fx();
        self.fx.density = density;
        self.fx.cap = cap;
        // Poll the JS file-picker bridge for a picked warden model JSON.
        self.warden_poll_t -= dt;
        if self.warden_poll_t <= 0.0 {
            self.warden_poll_t = 0.5;
            if let Some(text) = warden_poll_picked_model() {
                let origin = "local file";
                let ok = self.swap_warden_model(&text, "FILE", origin);
                let pos = self
                    .world
                    .warden_index()
                    .map(|i| self.world.tanks[i].pos)
                    .unwrap_or(Vec2::new(tanksim::WORLD_W * 0.5, tanksim::WORLD_H * 0.5));
                self.fx.float(
                    pos + Vec2::new(0.0, -30.0),
                    if ok {
                        "MODEL FILE HOT-SWAPPED"
                    } else {
                        "INVALID MODEL FILE"
                    },
                    if ok { warden_col(1.0) } else { col(C_RED, 1.0) },
                    10.0,
                );
            }
        }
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
        if self.slowmo_t > 0.0 {
            self.slowmo_t = (self.slowmo_t - dt).max(0.0);
        }
        self.camera.update(dt);

        self.handle_input();
        // Touch gestures: sticks, taps, pinch zoom and camera pan.
        {
            let p = Painter::new();
            touch::update(self, &p);
        }
        // Dev panel interactions that need held-button state (sliders).
        dev::handle_drag(self);

        if !self.started || self.paused {
            return;
        }

        // Camera follow target.
        if let Some(id) = self.focus {
            if self.camera.mode != CamMode::Free {
                self.camera.follow = self.world.tanks[id].pos;
            }
        }

        // Player driving: build the control each frame from live input state.
        if let Some(pid) = self.player {
            if self.world.tanks[pid].alive {
                self.build_player_control(pid);
            } else {
                self.world.tanks[pid].control = Control::IDLE;
            }
        }

        self.accum += dt * self.sim_scale();
        let mut steps = 0;
        while self.accum >= TICK && steps < 48 {
            self.simulate_tick();
            self.accum -= TICK;
            steps += 1;
        }
        if steps >= 48 {
            self.accum = 0.0;
        }
        if steps > 0 {
            self.process_events();
        }

        // Live evolution: burn a hidden-battle budget in the background.
        if self.dev.evolve_enabled {
            if self.evolution.is_none() {
                let brains = self.brains.clone();
                self.evolution =
                    Some(Evolution::new(brains, ((get_time() * 1000.0) as u64) ^ 0xE00));
                self.evolution.as_mut().unwrap().generation = self.dev.evolve_start_gen;
            }
            let mut applied = false;
            let budget = evo_budget(self);
            if let Some(evo) = self.evolution.as_mut() {
                let gen_done = evo.advance(budget);
                if gen_done {
                    self.evolve_pending = Some(evo.population().to_vec());
                    self.dev.evolve_start_gen = evo.generation;
                    if evo.generation % 2 == 0 {
                        if let Ok(json) = serde_json::to_string(&evo.pack()) {
                            tanksim::evolve::save_evolved_state(&json);
                        }
                    }
                    applied = true;
                }
            }
            if applied {
                if let Some(evo) = self.evolution.as_ref() {
                    self.fx.float(
                        self.world.tanks[0].pos + Vec2::new(0.0, -30.0),
                        &format!("GEN {} EVOLVED", evo.generation),
                        col(C_GREEN, 1.0),
                        10.0,
                    );
                }
            }
        } else if self.evolution.is_some() {
            // Pausing evolution stops the hidden battle but keeps progress.
            self.evolution.as_mut().unwrap().running = false;
        }

        self.track_accum += dt * self.sim_scale();
        if self.track_accum >= 0.055 {
            self.track_accum = 0.0;
            self.sample_tracks();
        }
    }

    /// Translate live keyboard/mouse/touch state into a Control for the
    /// player tank.
    fn build_player_control(&mut self, pid: usize) {
        let t = &self.world.tanks[pid];
        let mut throttle = if is_key_down(KeyCode::W) {
            1.0
        } else if is_key_down(KeyCode::S) {
            -1.0
        } else {
            0.0
        };
        let mut steer = if is_key_down(KeyCode::D) {
            1.0
        } else if is_key_down(KeyCode::A) {
            -1.0
        } else {
            0.0
        };
        // Aim turret at the cursor (design space -> world space).
        let p = Painter::new();
        let (mx, my) = mouse_position();
        let view = View::new(&self.camera, Vec2::ZERO);
        let m = view.world((mx - p.ox) / p.s, (my - p.oy) / p.s);
        let aim = wrap_pi((m - t.pos).angle() - t.turret_ang);
        let mut turret = (aim * 3.0).clamp(-1.0, 1.0);
        let mut fire = is_mouse_button_down(MouseButton::Left);
        // Virtual sticks / buttons merge on top (tablet pilot).
        touch::apply_drive(self, &mut throttle, &mut steer, &mut turret, &mut fire);
        let mut skills = self.player_skills;
        for k in 0..5 {
            let key = match k {
                0 => KeyCode::Key1,
                1 => KeyCode::Key2,
                2 => KeyCode::Key3,
                3 => KeyCode::Key4,
                _ => KeyCode::Key5,
            };
            if is_key_pressed(key) {
                skills[k] = true;
            }
        }
        self.player_skills = [false; 5];
        self.world.tanks[pid].control = Control {
            throttle,
            steer,
            turret,
            fire,
            skills,
        };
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
            player,
            dev,
            last_obs,
            focus,
            warden,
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
            if Some(i) == *player {
                continue; // driven by the human this frame
            }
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
            if dev.show_observations && *focus == Some(i) {
                *last_obs = obs;
            }
            brains[b].forward(&obs, &mut hidden[b], &mut outputs[b]);
            world.tanks[i].control = Control::from_outputs(&outputs[b]);
        }
        // The Warden's own cloud-delivered model drives the order-keeper:
        // one forward pass per tick (~microseconds) measured live so the
        // dev panel can prove the small model really decides in real time.
        if let Some(w) = warden {
            if let Some(wi) = world.warden_index() {
                if world.tanks[wi].alive {
                    let t0 = now_us();
                    let mut obs = [0.0f32; INPUTS];
                    world.observe_tank(wi, &mut obs);
                    w.brain.forward(&obs, &mut w.hidden, &mut w.out);
                    world.tanks[wi].control = Control::from_outputs(&w.out);
                    let us = (now_us() - t0) as f32;
                    w.infer_us = if w.infer_us <= 0.0 {
                        us
                    } else {
                        w.infer_us * 0.95 + us * 0.05
                    };
                    w.decisions += 1;
                } else {
                    world.tanks[wi].control = Control::IDLE;
                }
            }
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
                        let v = (1.0 - center.dist(t.pos) / (tanksim::WORLD_W * 0.95))
                            .clamp(0.14, 1.0)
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

    /// Color of a unit by index (the Warden wears its own silver livery).
    fn unit_color(&self, i: usize) -> Color {
        if i < self.world.tanks.len() && self.world.tanks[i].is_warden() {
            warden_col(1.0)
        } else {
            tank_color(i)
        }
    }

    /// Callsign of a unit by index.
    fn callsign_of(&self, i: usize) -> &'static str {
        if i < self.world.tanks.len() && self.world.tanks[i].is_warden() {
            "WARDEN"
        } else {
            callsign(i)
        }
    }

    /// Hot-swap the Warden's brain from a BrainPack JSON text. Validates the
    /// network shape so nothing incompatible can ever reach the world.
    fn swap_warden_model(&mut self, text: &str, source: &'static str, origin: &str) -> bool {
        let Some((brain, note)) = parse_warden_pack(text) else {
            return false;
        };
        if let Some(w) = self.warden.as_mut() {
            w.brain = brain;
            w.source = source;
            w.origin = origin.to_string();
            w.meta_note = note;
            w.decisions = 0;
            w.infer_us = 0.0;
            w.hidden = [0.0; HIDDEN];
            w.out = [0.0; OUTPUTS];
        }
        true
    }

    fn process_events(&mut self) {
        let events = self.world.take_events();
        for ev in events {
            match ev {
                Event::Shot { tank, pos, angle } => {
                    let c = self.unit_color(tank);
                    self.fx.muzzle(pos, angle, c);
                    self.fx.add_shake(0.3);
                    let v = self.volume_at(pos) * 0.42;
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Shot, v);
                    }
                }
                Event::Hit { tank, pos, .. } => {
                    let c = self.unit_color(tank);
                    self.fx.hit(pos, c);
                    if tank < self.hit_flash.len() {
                        self.hit_flash[tank] = 1.0;
                    }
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
                    let victim_warden = victim < self.world.tanks.len()
                        && self.world.tanks[victim].is_warden();
                    let killer_warden = killer < self.world.tanks.len()
                        && self.world.tanks[killer].is_warden();
                    let vcol = if victim_warden {
                        warden_col(1.0)
                    } else {
                        tank_color(victim)
                    };
                    self.fx.explosion(pos, vcol);
                    self.fx.add_shake(if victim_warden { 10.0 } else { 6.0 });
                    if self.dev.slowmo {
                        self.slowmo_t = if victim_warden { 0.5 } else { 0.35 };
                    }
                    // Only brawler-vs-brawler frags go to the kill feed;
                    // Warden business is announced by its own floaters.
                    if !victim_warden && !killer_warden {
                        self.feed.push(FeedEntry {
                            killer,
                            victim,
                            t: self.clock,
                        });
                        if self.feed.len() > 12 {
                            self.feed.remove(0);
                        }
                    }
                    let vname = if victim_warden {
                        "WARDEN"
                    } else {
                        callsign(victim)
                    };
                    let note = if killer_warden && !victim_warden {
                        format!("SUPPRESSED — {} DOWN", vname)
                    } else {
                        format!("{} DOWN", vname)
                    };
                    self.fx.float(pos + Vec2::new(0.0, -8.0), &note, vcol, 9.5);
                    let v = self.volume_at(pos) * 0.75;
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Boom, v);
                    }
                }
                Event::Spark { pos } => {
                    self.fx.spark(pos);
                }
                Event::Splash { pos } => {
                    self.fx.splash(pos);
                    let v = self.volume_at(pos) * 0.18;
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Brick, v);
                    }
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
                    let c = self.unit_color(tank);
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
                    self.terrain.dirty = true;
                    let v = self.volume_at(pos) * 0.4;
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Brick, v);
                    }
                }
                Event::RubbleHit { pos } => {
                    self.fx.rubble(pos, false);
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Brick, 0.22);
                    }
                }
                Event::RubbleBroken { pos } => {
                    self.fx.rubble(pos, true);
                    self.terrain.dirty = true;
                    let v = self.volume_at(pos) * 0.32;
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Brick, v);
                    }
                }
                Event::Respawn { tank, pos } => {
                    self.fx.respawn(pos, self.unit_color(tank));
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Spawn, 0.3);
                    }
                }
                Event::WardenDeploy { pos } => {
                    self.fx.skill_ring(pos, warden_col(1.0), 30);
                    self.fx.float(
                        pos + Vec2::new(0.0, -40.0),
                        "WARDEN ONLINE",
                        warden_col(1.0),
                        11.0,
                    );
                    self.fx.add_shake(4.0);
                    if let Some(sfx) = &mut self.sfx {
                        sfx.play(SfxKind::Spawn, 0.55);
                    }
                }
                Event::RoundStart { round, map_seed, map_kind } => {
                    self.fx.clear();
                    self.hit_flash = vec![0.0; self.world.tanks.len().max(16)];
                    self.terrain.dirty = true;
                    // Adopt evolved brains at the round boundary.
                    let evo_note = if let Some(pending) = self.evolve_pending.take() {
                        self.brains = pending;
                        self.hidden = vec![[0.0; HIDDEN]; self.brains.len().max(8)];
                        self.outputs = vec![[0.0; OUTPUTS]; self.brains.len().max(8)];
                        let g = self.dev.evolve_start_gen;
                        format!("  ·  EVOLUTION GEN {} APPLIED", g)
                    } else {
                        String::new()
                    };
                    let kind_name = match map_kind {
                        0 => "CENTRAL KEEP",
                        1 => "BASTION CROSS",
                        2 => "RUINED STREETS",
                        3 => "TALL MEADOW",
                        4 => "RIVER CROSSING",
                        _ => "UNKNOWN",
                    };
                    self.banner = Some(Banner {
                        title: format!("ROUND {:02}", round),
                        sub: format!(
                            "{}  ·  SECTOR {:04X}  ·  8 AUTONOMOUS UNITS{}",
                            kind_name,
                            (map_seed & 0xFFFF) as u16,
                            evo_note
                        ),
                        t: 3.2,
                        max: 3.2,
                        color: col(C_CYAN, 1.0),
                    });
                }
                Event::RoundEnd { winner } => {
                    let (title, color) = match winner {
                        Some(w) => (
                            format!("{} TAKES THE SECTOR", self.callsign_of(w)),
                            self.unit_color(w),
                        ),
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

        // --- keyboard shortcuts (developer-grade) ---------------------------
        // NOTE: on wasm miniquad's key table maps the backquote key to
        // KeyCode::Apostrophe (no GraveAccent in the web keycode table), so
        // both keys open the console; on native either one works too.
        if is_key_pressed(KeyCode::GraveAccent) || is_key_pressed(KeyCode::Apostrophe) {
            self.dev.open = !self.dev.open;
            self.click_sound();
        }
        if is_key_pressed(KeyCode::Z) {
            self.camera.cycle();
            self.click_sound();
        }
        if is_key_pressed(KeyCode::V) {
            self.dev.show_all_vision = !self.dev.show_all_vision;
        }
        if is_key_pressed(KeyCode::G) {
            self.spawn_tank_at_cursor();
        }
        if is_key_pressed(KeyCode::K) {
            if let Some(f) = self.focus {
                self.world.tanks[f].alive = false;
                self.world.tanks[f].deaths += 1;
                self.world.tanks[f].respawn_timer = self.world.tuning.respawn_delay;
                self.world.tanks[f].vel = Vec2::ZERO;
            }
        }
        if is_key_pressed(KeyCode::P) {
            let next = match self.player {
                Some(i) => {
                    let _ = i;
                    None
                }
                None => Some(self.focus.unwrap_or(0)),
            };
            if let Some(pid) = next {
                self.focus = Some(pid);
            }
            self.player = next;
            if self.player.is_some() {
                self.camera.mode = CamMode::Focus;
            }
        }
        if is_key_pressed(KeyCode::Period) && self.paused {
            // Frame-step while paused.
            self.simulate_tick();
            self.process_events();
        }

        // Wheel zoom in free mode.
        let (wheel, _) = mouse_wheel();
        if wheel.abs() > 0.01 {
            match self.camera.mode {
                CamMode::Free => {
                    self.camera.free_zoom = (self.camera.free_zoom * (1.0 + wheel * 0.0012))
                        .clamp(0.55, 3.4);
                }
                _ => {}
            }
        }

        // Free camera pan with right button drag.
        if self.camera.mode == CamMode::Free && is_mouse_button_down(MouseButton::Right) {
            let (mx, my) = mouse_position();
            let dx = (mx - self.last_mouse.0) / p.s / View::new(&self.camera, Vec2::ZERO).scale;
            let dy = (my - self.last_mouse.1) / p.s / View::new(&self.camera, Vec2::ZERO).scale;
            self.camera.free_center.x = (self.camera.free_center.x - dx)
                .clamp(0.0, tanksim::WORLD_W);
            self.camera.free_center.y = (self.camera.free_center.y - dy)
                .clamp(0.0, tanksim::WORLD_H);
        }
        let (mx, my) = mouse_position();
        self.last_mouse = (mx, my);

        let (mx, my) = mouse_position();
        let bx = (mx - p.ox) / p.s;
        let by = (my - p.oy) / p.s;
        // A confirmed touch tap behaves exactly like a mouse click.
        let tap = self.touch.consume_tap();
        let (bx, by) = match tap {
            Some((tx, ty)) => (tx, ty),
            None => (bx, by),
        };
        let click = is_mouse_button_pressed(MouseButton::Left) || tap.is_some();

        // Dev panel first: it swallows actual clicks inside its own frame.
        if self.dev.open && click {
            if dev::handle_click(self, bx, by) {
                return;
            }
        }

        if click {
            let m = macroquad::prelude::Vec2::new(bx, by);
            if self.player.is_some() {
                // While piloting, the left button fires the gun; keep the dev
                // panel usable but skip the other HUD buttons.
                return;
            }
            if ui::pause_rect().contains(m) {
                self.paused = !self.paused;
                self.click_sound();
                return;
            }
            if ui::speed_rect().contains(m) {
                self.speed = match self.speed {
                    1.0 => 2.0,
                    2.0 => 4.0,
                    _ => 1.0,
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
            if ui::pilot_rect().contains(m) {
                // Possess / release the focused tank (same as the P key).
                let next = match self.player {
                    Some(i) => {
                        let _ = i;
                        None
                    }
                    None => Some(self.focus.unwrap_or(0)),
                };
                if let Some(pid) = next {
                    self.focus = Some(pid);
                }
                self.player = next;
                if self.player.is_some() {
                    self.camera.mode = CamMode::Focus;
                }
                self.click_sound();
                return;
            }
            // The side panel shows 8 brawler cards; the Warden gets its own
            // status lines in the panel footer (inspect it via dev console).
            for i in 0..self.world.tanks.len().min(8) {
                if ui::card_rect(i).contains(m) {
                    self.focus = if self.focus == Some(i) { None } else { Some(i) };
                    self.click_sound();
                    return;
                }
            }
            if bx >= ARENA_X && bx <= ARENA_X + ARENA_W && by >= ARENA_Y && by <= ARENA_Y + ARENA_H
            {
                let view = View::new(&self.camera, Vec2::ZERO);
                let w = view.world(bx, by);
                let mut best: Option<(usize, f32)> = None;
                for (i, t) in self.world.tanks.iter().enumerate() {
                    if !t.alive {
                        continue;
                    }
                    let d = t.pos.dist(w);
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
                1.0 => 2.0,
                2.0 => 4.0,
                _ => 1.0,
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
            if is_key_pressed(*k) && self.player.is_none() {
                self.focus = if self.focus == Some(i) { None } else { Some(i) };
            }
        }
    }

    /// Dev helper: drop a fresh neural tank at the cursor.
    fn spawn_tank_at_cursor(&mut self) {
        if self.world.tanks.len() >= 10 {
            self.fx
                .float(self.world.tanks[0].pos, "MAX UNITS", col(C_RED, 1.0), 10.0);
            return;
        }
        let p = Painter::new();
        let (mx, my) = mouse_position();
        let view = View::new(&self.camera, Vec2::ZERO);
        let w = view.world((mx - p.ox) / p.s, (my - p.oy) / p.s);
        let pos = Vec2::new(
            w.x.clamp(60.0, tanksim::WORLD_W - 60.0),
            w.y.clamp(60.0, tanksim::WORLD_H - 60.0),
        );
        if self.world.arena.blocks_tank_at(pos.x, pos.y) {
            self.fx.float(pos, "BLOCKED", col(C_RED, 1.0), 10.0);
            return;
        }
        let id = self.world.tanks.len();
        let brain_idx = id % self.brains.len().max(1);
        let facing = (Vec2::new(tanksim::WORLD_W * 0.5, tanksim::WORLD_H * 0.5) - pos).angle();
        let t = tanksim::Tank {
            id,
            brain: Some(brain_idx),
            pos,
            vel: Vec2::ZERO,
            body_ang: facing,
            turret_ang: facing,
            hp: self.world.tuning.tank_hp,
            alive: true,
            respawn_timer: 0.0,
            shield: self.world.tuning.spawn_shield,
            cooldown: 0.0,
            kills: 0,
            deaths: 0,
            shots: 0,
            hits: 0,
            evades: 0,
            dmg_dealt: 0.0,
            dmg_taken: 0.0,
            track_phase: 0.0,
            fire_anim: 0.0,
            control: Control::IDLE,
            spawn_index: 0,
            alive_time: 0.0,
            color_index: id,
            role: tanksim::Role::Brawler,
            skill_cd: [0.0; tanksim::SKILL_COUNT],
            skill_t: [0.0; tanksim::SKILL_COUNT],
            emp_t: 0.0,
            skill_uses: [0; tanksim::SKILL_COUNT],
            prev_control: Control::IDLE,
            hit_dir: 0.0,
            hit_t: 0.0,
            mem_seen_ang: [0.0; 2],
            mem_seen_age: [tanksim::SEEN_MEM; 2],
        };
        self.world.tanks.push(t);
        self.hit_flash.push(0.0);
        self.hidden.push([0.0; HIDDEN]);
        self.outputs.push([0.0; OUTPUTS]);
        self.fx.respawn(pos, tank_color(id));
    }

    fn click_sound(&mut self) {
        if let Some(sfx) = &mut self.sfx {
            sfx.play(SfxKind::Ui, 0.35);
        }
    }

    fn draw(&mut self) {
        let p = Painter::new();
        clear_background(col(C_BG, 1.0));
        // ambient light
        p.circle(
            BASE_W * 0.5,
            BASE_H * 0.52,
            760.0,
            Color::new(0.06, 0.3, 0.4, 0.035),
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
        // Terrain cache rebuilds when the map or its bricks changed.
        if self.terrain.dirty || !self.terrain.built {
            render::rebuild_terrain_cache(self, &p);
        }
        let view = View::new(&self.camera, shake);
        render::draw_arena(self, &p, &view);
        // On-screen pilot controls (virtual sticks, fire + skill buttons).
        touch::draw_controls(self, &p);
        if self.paused && self.started {
            ui::draw_pause_overlay(self, &p);
        }
        ui::draw_hud(self, &p);
        if self.dev.open {
            dev::draw(self, &p);
        }
        if !self.started {
            ui::draw_intro(self, &p);
        }
    }
}

fn window_conf() -> Conf {
    // Dev/testing override so the compact tablet layout can be verified on
    // desktop (e.g. NTA_WIN_W=1180 NTA_WIN_H=820 emulates an iPad screen).
    let w = std::env::var("NTA_WIN_W")
        .ok()
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(1600);
    let h = std::env::var("NTA_WIN_H")
        .ok()
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(900);
    Conf {
        window_title: "Neural Tank Arena".to_string(),
        window_width: w,
        window_height: h,
        // HiDPI: render at the device pixel ratio so the HUD, text and
        // battlefield render 1:1 on retina / tablet displays instead of
        // being upscaled into a smear (the "blurry UI" bug).
        high_dpi: true,
        fullscreen: false,
        sample_count: 4,
        ..Default::default()
    }
}

fn map_kind_name(kind: tanksim::MapKind) -> &'static str {
    kind.name()
}

/// Snapshot the currently fielded brains as a serializable pack.
pub fn pack_now(app: &App) -> BrainPack {
    BrainPack {
        meta: BrainMeta {
            version: 4,
            generations: app.dev.evolve_start_gen,
            population: app.brains.len(),
            params: tanksim::nn::PARAMS,
            inputs: INPUTS,
            hidden: HIDDEN,
            outputs: OUTPUTS,
            note: format!(
                "Manual snapshot of the live battle brains ({} fielded).",
                app.brains.len()
            ),
        },
        fitness: vec![0.0; app.brains.len()],
        brains: app.brains.clone(),
    }
}

/// Cross-platform microsecond clock for the warden inference meter:
/// performance.now() through the JS bridge on web (Instant would panic on
/// wasm32 - std::time is unsupported there), SystemTime on desktop.
pub fn now_us() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        #[link(wasm_import_module = "env")]
        extern "C" {
            fn nta_perf_now() -> f64;
        }
        unsafe { nta_perf_now() * 1000.0 }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64() * 1e6)
            .unwrap_or(0.0)
    }
}

fn callsign(i: usize) -> &'static str {
    CALLSIGNS[i % CALLSIGNS.len()]
}

// ---------------------------------------------------------------------------
// Warden model delivery. Default: download the small non-LLM policy from the
// CDN the page is served from. Fallback: the compiled-in checkpoint. The dev
// console can hot-swap in any other Brain pack (JSON) via a cloud reload or
// a local file, and `?guardian=<url>` points the boot fetch anywhere.
// ---------------------------------------------------------------------------
const GUARDIAN_CLOUD_PATH: &str = "./guardian.json";

/// Validate + extract a warden brain from a BrainPack JSON text.
fn parse_warden_pack(text: &str) -> Option<(tanksim::nn::Brain, String)> {
    let pack: tanksim::nn::BrainPack = serde_json::from_str(text).ok()?;
    if pack.brains.is_empty() || !pack.brains[0].is_valid() {
        return None;
    }
    if pack.meta.inputs != INPUTS || pack.meta.hidden != HIDDEN || pack.meta.outputs != OUTPUTS {
        return None;
    }
    Some((pack.brains[0].clone(), pack.meta.note))
}

// JS-side bridge: the page can hand the wasm a custom guardian model URL
// (?guardian=...), open a file picker, and deliver a picked JSON file.
#[cfg(target_arch = "wasm32")]
mod warden_bridge {
    #[link(wasm_import_module = "env")]
    extern "C" {
        pub fn nta_guardian_url(ptr: *mut u8, cap: u32) -> i32;
        pub fn nta_pick_file();
        pub fn nta_poll_model(ptr: *mut u8, cap: u32) -> i32;
    }
}

#[cfg(target_arch = "wasm32")]
#[allow(static_mut_refs)]
static mut WARDEN_BUF: [u8; 512 * 1024] = [0u8; 512 * 1024];

/// Custom guardian model URL (from ?guardian= on web, NTA_GUARDIAN_URL env
/// on desktop). None when the default cloud model should be used.
fn warden_custom_url() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        let len = warden_bridge::nta_guardian_url(
            WARDEN_BUF.as_mut_ptr(),
            WARDEN_BUF.len() as u32,
        );
        if len <= 0 {
            return None;
        }
        let s = std::slice::from_raw_parts(WARDEN_BUF.as_ptr(), len as usize);
        String::from_utf8(s.to_vec()).ok().filter(|s| !s.is_empty())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var("NTA_GUARDIAN_URL").ok().filter(|s| !s.is_empty())
    }
}

/// Open the browser file picker for a warden model JSON (web only).
fn warden_pick_file() {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        warden_bridge::nta_pick_file();
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        println!("warden model file picking is a web feature");
    }
}

/// Poll the JS bridge for a user-picked warden model JSON (web only).
fn warden_poll_picked_model() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        let len = warden_bridge::nta_poll_model(WARDEN_BUF.as_mut_ptr(), WARDEN_BUF.len() as u32);
        if len <= 0 {
            return None;
        }
        let s = std::slice::from_raw_parts(WARDEN_BUF.as_ptr(), len as usize);
        String::from_utf8(s.to_vec()).ok()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

async fn load_warden_model() -> Option<WardenState> {
    // The compiled-in factory model: always present so the Warden works
    // even fully offline (regenerate with `train --mode warden`).
    let (factory, factory_note) = parse_warden_pack(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/guardian.json"
    )))
    .expect("compiled-in warden model missing or invalid: run `train --mode warden` first");
    // 1) A custom URL wins if given (?guardian=... / NTA_GUARDIAN_URL).
    if let Some(url) = warden_custom_url() {
        if let Ok(text) = load_string(&url).await {
            if let Some((brain, note)) = parse_warden_pack(&text) {
                println!("warden model: custom URL {}", url);
                return Some(WardenState::new(brain, factory, "URL", &url, &note));
            }
        }
    }
    // 2) The cloud copy served beside the wasm (the default).
    if let Ok(text) = load_string(GUARDIAN_CLOUD_PATH).await {
        if let Some((brain, note)) = parse_warden_pack(&text) {
            println!("warden model: downloaded from the cloud");
            return Some(WardenState::new(
                brain,
                factory,
                "CLOUD",
                GUARDIAN_CLOUD_PATH,
                &note,
            ));
        }
    }
    // 3) Compiled-in fallback.
    println!("warden model: cloud unreachable, using compiled-in checkpoint");
    let factory_brain = factory.clone();
    Some(WardenState::new(
        factory,
        factory_brain,
        "EMBEDDED",
        "compiled-in",
        &factory_note,
    ))
}

#[macroquad::main(window_conf)]
async fn main() {
    let fonts = Fonts::load();
    let sfx = Sfx::load().await;
    // Warden model: cloud-first download of the small non-LLM policy,
    // with the compiled-in checkpoint as the offline fallback.
    let warden = load_warden_model().await;
    let factory: BrainPack = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/weights.json"
    )))
    .expect("embedded trained brains");
    // Continual live evolution: resume a persisted population if present.
    let mut pack = factory;
    if let Some(text) = tanksim::evolve::load_evolved_state() {
        if let Ok(evolved) = serde_json::from_str::<BrainPack>(&text) {
            if evolved.brains.len() == 8
                && evolved.brains[0].is_valid()
                && evolved.meta.inputs == INPUTS
                && evolved.meta.outputs == OUTPUTS
            {
                pack = evolved;
            }
        }
    }
    let mut app = App::new(fonts, sfx, pack, warden);
    // Debug harness (headless verification): auto-start and dump screenshots.
    let autostart = std::env::var("NTA_AUTOSTART").is_ok();
    let shot_dir = std::env::var("NTA_SHOT_DIR").ok();
    let mut shot_timer = 0.0f32;
    let mut shot_index = 0u32;
    const SHOT_COUNT: u32 = 10;
    const SHOT_EVERY: f32 = 2.5;
    if autostart {
        app.start();
    }
    loop {
        let dt = get_frame_time().clamp(0.0001, 0.05);
        // Dev-requested cloud model reload (async fetch off the hot path).
        if app.warden_reload {
            app.warden_reload = false;
            match load_string(GUARDIAN_CLOUD_PATH).await {
                Ok(text) if app.swap_warden_model(&text, "CLOUD", GUARDIAN_CLOUD_PATH) => {
                    if let Some(pos) = app.world.tanks.first().map(|t| t.pos) {
                        app.fx.float(
                            pos + Vec2::new(0.0, -30.0),
                            "CLOUD MODEL RELOADED",
                            warden_col(1.0),
                            10.0,
                        );
                    }
                }
                _ => {
                    if let Some(pos) = app.world.tanks.first().map(|t| t.pos) {
                        app.fx.float(
                            pos + Vec2::new(0.0, -30.0),
                            "CLOUD MODEL OFFLINE",
                            col(C_RED, 1.0),
                            10.0,
                        );
                    }
                }
            }
        }
        app.update(dt);
        app.draw();
        if let Some(dir) = &shot_dir {
            shot_timer += dt;
            if shot_timer >= SHOT_EVERY && shot_index < SHOT_COUNT {
                shot_timer = 0.0;
                let img = get_screen_data();
                let path = format!("{}/shot_{:02}.ppm", dir, shot_index);
                let mut out: Vec<u8> =
                    format!("P6\n{} {}\n255\n", img.width, img.height).into_bytes();
                out.reserve(img.bytes.len());
                // glReadPixels rows run bottom-up: emit them top-down.
                let row_len = img.width as usize * 4;
                for row in (0..img.height as usize).rev() {
                    for px in img.bytes[row * row_len..(row + 1) * row_len].chunks(4) {
                        out.push(px[0]);
                        out.push(px[1]);
                        out.push(px[2]);
                    }
                }
                let _ = std::fs::write(&path, out);
                shot_index += 1;
            }
            if shot_index >= SHOT_COUNT {
                // Verification run complete.
                break;
            }
        }
        next_frame().await;
    }
}
