mod audio;
mod charts;
mod dev;
mod fx;
mod hud;
#[allow(dead_code)] // the bilingual copy table is kept complete on purpose
mod i18n;
mod ladder;
mod render;
mod theme;
mod touch;

use macroquad::prelude::*;
use tanksim::evolve::Evolution;
use tanksim::nn::{BrainMeta, BrainPack, HIDDEN, INPUTS, OUTPUTS};
use tanksim::{wrap_pi, Brain, Control, Event, Vec2, World, TICK};
use theme::BattleCam;

use audio::{Sfx, SfxKind};
use fx::Fx;
use render::TerrainCache;
use theme::*;

/// Who drives a brawler hull (v8). "Neural" is the shipped PPO brain;
/// "Tactical" is the hand-tuned order-keeper-grade AI (with skill timing);
/// "Hybrid" fuses neural hull movement with tactical gunnery and skill
/// timing — strong yet still varied, and the default for all eight cars.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Driver {
    Neural,
    Tactical,
    Hybrid,
}

impl Driver {
    pub fn next(self) -> Self {
        match self {
            Driver::Neural => Driver::Tactical,
            Driver::Tactical => Driver::Hybrid,
            Driver::Hybrid => Driver::Neural,
        }
    }
    pub fn label(self) -> &'static i18n::Bi {
        match self {
            Driver::Neural => &i18n::D_NEURAL,
            Driver::Tactical => &i18n::D_TACTICAL,
            Driver::Hybrid => &i18n::D_HYBRID,
        }
    }
}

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
    /// Set by the model-link presets/dialog: fetch THIS url next frame.
    pub warden_reload_url: Option<String>,
    /// Poll timer for the JS file-picker model bridge.
    pub warden_poll_t: f32,
    /// Fleet-pack URL to fetch next frame (presets / picked dialog).
    pub fleet_reload_url: Option<String>,
    /// Poll timer for the JS fleet-pack file-picker bridge.
    pub fleet_poll_t: f32,
    /// Provenance of the currently fielded fleet pack (CN, deck status).
    pub fleet_origin: String,
    /// Provenance of the currently fielded fleet pack (EN, deck status).
    pub fleet_origin_en: String,
    /// Tablet-first touch controls (virtual sticks, buttons, gestures).
    pub touch: touch::TouchState,
    /// v6 widget registry: the single source of geometry for the whole HUD
    /// (draw and hit-test share it, so clicks can never miss buttons).
    pub ui: hud::Ui,
    /// Per-unit driver (v8): neural / tactical / hybrid brains.
    pub drivers: Vec<Driver>,
    /// Persistent Elo ladder across rounds (localStorage-backed).
    pub ladder: ladder::Ladder,
    /// Ladder page open (L key / header button).
    pub show_ladder: bool,
    /// True while a mouse press landed on HUD chrome: suppresses the pilot
    /// gun so clicking PAUSE / PILOT never fires a shell as a side effect.
    pub ptr_on_ui: bool,
    /// Last frame delta (drives UI animation decay inside hud::draw).
    pub last_dt: f32,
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
            warden_reload_url: None,
            warden_poll_t: 0.0,
            fleet_reload_url: None,
            fleet_poll_t: 0.0,
            fleet_origin: "联盟 PPO 检查点".to_string(),
            fleet_origin_en: "PPO league checkpoint".to_string(),
            touch: touch::TouchState::new(),
            ui: hud::Ui::new(),
            drivers: vec![Driver::Hybrid; 8],
            ladder: ladder::Ladder::new(),
            show_ladder: false,
            ptr_on_ui: false,
            last_dt: 0.0,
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
            title: "第 01 回合 · ROUND 01".to_string(),
            sub: format!(
                "{}  ·  八车自战 · 8 AUTONOMOUS UNITS",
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
        self.last_dt = dt;
        let inst = 1.0 / dt.max(0.0001);
        self.fps = if self.fps <= 0.1 {
            inst
        } else {
            self.fps * 0.92 + inst * 0.08
        };
        // Deck slide-in easing (open_t chases the open flag).
        let target = if self.dev.open { 1.0 } else { 0.0 };
        let k = (1.0 - (-10.0 * dt).exp()).clamp(0.0, 1.0);
        self.dev.open_t += (target - self.dev.open_t) * k;
        if !self.dev.open && self.dev.open_t < 0.02 {
            self.dev.open_t = 0.0;
        }
        // Quality governor: drives FX density/cap and the hidden evolution
        // budget from the measured framerate (AUTO) or the manual pick.
        self.dev.auto_step(dt, self.fps);
        let (density, cap) = self.dev.fx();
        self.fx.density = density;
        self.fx.cap = cap;
        // Poll the JS file-picker bridge for a picked warden model JSON,
        // and the model-link bridge for a custom URL delivered by the
        // safe DOM dialog.
        self.warden_poll_t -= dt;
        if self.warden_poll_t <= 0.0 {
            self.warden_poll_t = 0.5;
            if let Some(text) = warden_poll_picked_model() {
                let origin = "local file 本地文件";
                let ok = self.swap_warden_model(&text, "FILE", origin);
                let pos = self
                    .world
                    .warden_index()
                    .map(|i| self.world.tanks[i].pos)
                    .unwrap_or(Vec2::new(tanksim::WORLD_W * 0.5, tanksim::WORLD_H * 0.5));
                self.fx.float(
                    pos + Vec2::new(0.0, -30.0),
                    if ok {
                        "模型已易 · FILE MODEL SWAPPED"
                    } else {
                        "模型不合 · INVALID MODEL FILE"
                    },
                    if ok { warden_col(1.0) } else { col(C_RED, 1.0) },
                    10.0,
                );
            }
            if self.warden_reload_url.is_none() {
                if let Some(url) = warden_poll_custom_url() {
                    self.warden_reload_url = Some(url);
                }
            }
        }
        // Poll the JS bridge for a picked fleet pack (8 brains, or one
        // broadcast across all eight chassis).
        self.fleet_poll_t -= dt;
        if self.fleet_poll_t <= 0.0 {
            self.fleet_poll_t = 0.5;
            if let Some(text) = fleet_poll_picked_pack() {
                let ok = self.swap_fleet_pack(&text, "本地文件 local file");
                let pos = Vec2::new(tanksim::WORLD_W * 0.5, tanksim::WORLD_H * 0.5);
                self.fx.float(
                    pos + Vec2::new(0.0, -30.0),
                    if ok { i18n::F_SWAPPED } else { i18n::F_INVALID },
                    if ok { col(C_CYAN, 1.0) } else { col(C_RED, 1.0) },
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
        // Slider dragging inside the control deck.
        hud::deck::drag(self);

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
                        &format!("第 {} 代已演 · GEN {} EVOLVED", evo.generation, evo.generation),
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
    /// player tank. v7 control feel (易驾/经典 both answered):
    ///
    /// * **Easy drive** (default): WASD/arrows name a direction; the hull
    ///   turns to face it and rolls — pointing, not wrestling a skid-steer.
    ///   X is a handbrake, single-key diagonal driving just works.
    /// * **Classic drive**: W/S throttle, A/D steer, like the old tank.
    /// * Turret always tracks the cursor with a snappy 5x gain so aiming
    ///   feels attached to the mouse, and the gun only fires when the
    ///   press landed on open battlefield (never on HUD chrome).
    fn build_player_control(&mut self, pid: usize) {
        let t = &self.world.tanks[pid];
        // key state incl. arrow-key aliases
        let key = |c: KeyCode| is_key_down(c);
        let up = key(KeyCode::W) || key(KeyCode::Up);
        let down = key(KeyCode::S) || key(KeyCode::Down);
        let left = key(KeyCode::A) || key(KeyCode::Left);
        let right = key(KeyCode::D) || key(KeyCode::Right);
        let brake = key(KeyCode::X);

        let mut throttle;
        let mut steer;
        match self.dev.drive {
            crate::dev::DriveMode::Easy => {
                // direction vector from the held keys
                let mut dx = 0.0f32;
                let mut dy = 0.0f32;
                if up { dy -= 1.0; }
                if down { dy += 1.0; }
                if left { dx -= 1.0; }
                if right { dx += 1.0; }
                if brake || (dx == 0.0 && dy == 0.0) {
                    throttle = 0.0;
                    steer = 0.0;
                } else {
                    let target = (dy.abs().max(dx.abs())).min(1.0);
                    let want_ang = Vec2::new(dx, dy).angle();
                    let err = wrap_pi(want_ang - t.body_ang);
                    // proportional steer towards the wanted heading
                    steer = (err * 2.6).clamp(-1.0, 1.0);
                    // roll when roughly aligned; creep while turning so it
                    // never feels stuck
                    let align = err.cos();
                    throttle = if align >= 0.2 {
                        0.45 + 0.55 * align
                    } else if align >= -0.4 {
                        0.3 * align
                    } else {
                        0.0
                    };
                    throttle *= target;
                    if throttle.abs() < 0.08 {
                        throttle = 0.0;
                    }
                }
            }
            crate::dev::DriveMode::Classic => {
                throttle = if up { 1.0 } else if down { -1.0 } else { 0.0 };
                steer = if right { 1.0 } else if left { -1.0 } else { 0.0 };
            }
        }
        // smooth ramp on the pedals (both modes): no more on/off stamping
        {
            let prev = &self.world.tanks[pid].prev_control;
            let k = 0.35;
            throttle = prev.throttle + (throttle - prev.throttle) * k;
            steer = prev.steer + (steer - prev.steer) * k;
        }
        // Aim turret at the cursor (design space -> world space), snappy.
        let p = Painter::new();
        let (mx, my) = mouse_position();
        let view = View::new(&self.camera, Vec2::ZERO);
        let m = view.world((mx - p.ox) / p.s, (my - p.oy) / p.s);
        let aim = wrap_pi((m - t.pos).angle() - t.turret_ang);
        let mut turret = (aim * 5.0).clamp(-1.0, 1.0);
        // The gun only fires when the press landed on open battlefield —
        // never while the pointer is holding a HUD control.
        let mut fire = is_mouse_button_down(MouseButton::Left) && !self.ptr_on_ui;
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
            drivers,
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
            if world.tanks[i].is_warden() {
                continue; // driven by its own cloud-delivered model below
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
            // Driver policy (v8): Neural = the PPO brain alone; Tactical =
            // the hand-tuned AI; Hybrid = neural hull movement fused with
            // tactical gunnery and skill timing (strong yet varied).
            let driver = drivers.get(i).copied().unwrap_or(Driver::Hybrid);
            let mut obs = [0.0f32; INPUTS];
            world.observe_tank(i, &mut obs);
            if dev.show_observations && *focus == Some(i) {
                *last_obs = obs;
            }
            let sc = if driver != Driver::Neural {
                Some(tanksim::scripted_control(world, i))
            } else {
                None
            };
            if driver != Driver::Tactical {
                brains[b].forward(&obs, &mut hidden[b], &mut outputs[b]);
            }
            world.tanks[i].control = match driver {
                Driver::Neural => Control::from_outputs(&outputs[b]),
                Driver::Tactical => sc.unwrap_or(Control::IDLE),
                Driver::Hybrid => {
                    let mut c = Control::from_outputs(&outputs[b]);
                    let sc = sc.unwrap_or(Control::IDLE);
                    c.turret = sc.turret;
                    c.fire = c.fire || sc.fire;
                    for k in 0..tanksim::SKILL_COUNT {
                        c.skills[k] = c.skills[k] || sc.skills[k];
                    }
                    c
                }
            };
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

    /// Hot-swap the *entire fleet's* brains from a BrainPack JSON text —
    /// the "plug a stronger model into every tank" path. An 8-brain pack
    /// replaces the league one-for-one; a single-brain pack broadcasts one
    /// strong policy across all eight chassis. The live evolution restarts
    /// from the new weights, so self-improvement builds on the new base.
    fn swap_fleet_pack(&mut self, text: &str, origin: &str) -> bool {
        let Some((brains, meta, mode_cn, mode_en)) = parse_fleet_pack(text) else {
            return false;
        };
        self.brains = brains;
        self.meta = meta;
        self.hidden = vec![[0.0; HIDDEN]; 8];
        self.outputs = vec![[0.0; OUTPUTS]; 8];
        self.fleet_origin = format!("{} · {}", mode_cn, origin);
        self.fleet_origin_en = format!("{} · {}", mode_en, origin);
        self.evolution = None;
        self.evolve_pending = None;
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
                        format!("镇压 —— {} 阵亡", vname)
                    } else {
                        format!("{} 阵亡", vname)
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
                        "闪避 · EVADE",
                        Color::new(0.29, 0.44, 0.53, 1.0),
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
                            self.fx.float(pos + Vec2::new(0.0, -22.0), "疾行 · DASH", Color::new(0.60, 0.47, 0.24, 1.0), 9.0);
                            if let Some(sfx) = &mut self.sfx {
                                sfx.play(SfxKind::Shot, 0.25);
                            }
                        }
                        1 => {
                            self.fx.skill_ring(pos, Color::new(0.34, 0.45, 0.29, 1.0), 12);
                            self.fx.float(pos + Vec2::new(0.0, -22.0), "结界 · SHIELD", Color::new(0.34, 0.45, 0.29, 1.0), 9.0);
                            if let Some(sfx) = &mut self.sfx {
                                sfx.play(SfxKind::Shield, 0.5);
                            }
                        }
                        2 => {
                            self.fx.skill_ring(pos, col(C_GREEN, 1.0), 10);
                            self.fx.float(pos + Vec2::new(0.0, -22.0), "修缮 · REPAIR", col(C_GREEN, 1.0), 9.0);
                            if let Some(sfx) = &mut self.sfx {
                                sfx.play(SfxKind::Spawn, 0.4);
                            }
                        }
                        3 => {
                            self.fx.smoke_pop(pos);
                            self.fx.float(pos + Vec2::new(0.0, -22.0), "烟幕 · SMOKE", Color::new(0.55, 0.52, 0.45, 1.0), 9.0);
                            if let Some(sfx) = &mut self.sfx {
                                sfx.play(SfxKind::Brick, 0.35);
                            }
                        }
                        4 => {
                            self.fx.skill_ring(pos, col(C_ORANGE, 1.0), 26);
                            self.fx.add_shake(3.0);
                            self.fx.float(pos + Vec2::new(0.0, -22.0), "雷殃 · EMP", col(C_ORANGE, 1.0), 9.5);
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
                        "守卫临阵 · WARDEN ONLINE",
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
                        format!(" · 天演第 {} 代已纳 · GEN {} APPLIED", g, g)
                    } else {
                        String::new()
                    };
                    let kind_name = match map_kind {
                        0 => "中垒 CENTRAL KEEP",
                        1 => "十字堡 BASTION CROSS",
                        2 => "断垣街巷 RUINED STREETS",
                        3 => "高莽之原 TALL MEADOW",
                        4 => "渡河之阵 RIVER CROSSING",
                        _ => "未知 UNKNOWN",
                    };
                    self.banner = Some(Banner {
                        title: format!("第 {:02} 回合 · ROUND {:02}", round, round),
                        sub: format!(
                            "{} · 战区 {:04X} · 八车自战 · 8 UNITS{}",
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
                    // Season ladder: score the round before the world resets.
                    if self.started {
                        self.ladder.record_round(&self.world.tanks);
                    }
                    let (title, color) = match winner {
                        Some(w) => (
                            format!("{} 得此阵地 · SECTOR TAKEN", self.callsign_of(w)),
                            self.unit_color(w),
                        ),
                        None => ("沙漏已尽 · TIME EXPIRED".to_string(), col(C_ORANGE, 1.0)),
                    };
                    self.banner = Some(Banner {
                        title,
                        sub: "五秒后再战 · 八脑如旧 · SAME EIGHT BRAINS".to_string(),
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

        // ---- keyboard shortcuts (single dispatch with the buttons) -------
        // Every hotkey maps to a widget id and runs the exact same action
        // the on-screen control runs — parity by construction.
        // NOTE: on wasm miniquad maps the backquote key to KeyCode::Apostrophe
        // (no GraveAccent in the web keycode table), so both open the deck;
        // on native either one works too.
        for code in [
            KeyCode::GraveAccent,
            KeyCode::Apostrophe,
            KeyCode::P,
            KeyCode::Space,
            KeyCode::Period,
            KeyCode::F,
            KeyCode::Z,
            KeyCode::V,
            KeyCode::M,
            KeyCode::R,
            KeyCode::U,
        ] {
            if is_key_pressed(code) {
                if let Some(w) = hud::key_wid(code) {
                    hud::activate(self, w);
                }
            }
        }
        if is_key_pressed(KeyCode::L) {
            self.show_ladder = !self.show_ladder;
            self.click_sound();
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
        if is_key_pressed(KeyCode::Escape) {
            // close the deck first; only then clear the focus.
            if self.dev.open {
                self.dev.open = false;
            } else {
                self.focus = None;
            }
        }
        if is_key_pressed(KeyCode::Key0) {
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

        // Wheel zoom in free mode.
        let (wheel, _) = mouse_wheel();
        if wheel.abs() > 0.01 {
            if let CamMode::Free = self.camera.mode {
                self.camera.free_zoom = (self.camera.free_zoom * (1.0 + wheel * 0.0012))
                    .clamp(0.55, 3.4);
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

        // ---- pointer press (mouse click or confirmed touch tap) -----------
        // HUD controls are hit-tested FIRST — even while piloting, so the
        // PILOT/RELEASE, PAUSE, SPEED ... buttons always respond to mouse
        // and touch (the v5 bug: piloting swallowed clicks, making the
        // buttons feel dead and trapping touch users in pilot mode).
        let bx = (mx - p.ox) / p.s;
        let by = (my - p.oy) / p.s;
        let tap = self.touch.consume_tap();
        let mouse_press = is_mouse_button_pressed(MouseButton::Left);
        if mouse_press || tap.is_some() {
            let (cx, cy) = tap.unwrap_or((bx, by));
            let swallowed = hud::pointer(self, cx, cy);
            if swallowed {
                // A press that landed on HUD chrome must not fire the gun.
                if mouse_press {
                    self.ptr_on_ui = true;
                }
            } else if self.player.is_none() {
                self.pick_tank_at(cx, cy);
            }
        }
        if !is_mouse_button_down(MouseButton::Left) {
            self.ptr_on_ui = false;
        }
    }

    /// Click on open battlefield: focus the nearest tank under the point.
    fn pick_tank_at(&mut self, bx: f32, by: f32) {
        if bx >= ARENA_X && bx <= ARENA_X + ARENA_W && by >= ARENA_Y && by <= ARENA_Y + ARENA_H {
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

    /// Dev helper: drop a fresh neural tank at the cursor.
    fn spawn_tank_at_cursor(&mut self) {
        if self.world.tanks.len() >= 10 {
            self.fx
                .float(self.world.tanks[0].pos, "满员 MAX UNITS", col(C_RED, 1.0), 10.0);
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
            self.fx.float(pos, "阻隔之地 BLOCKED", col(C_RED, 1.0), 10.0);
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
        // ambient wash — a soft warm paper glow behind the arena
        p.circle(
            BASE_W * 0.5,
            BASE_H * 0.52,
            760.0,
            Color::new(0.93, 0.89, 0.78, 0.5),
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
        // The ladder page (hud::draw routes it when show_ladder is set)
        // replaces the battlefield while open; the header stays alive.
        if !self.show_ladder {
            let view = View::new(&self.camera, shake);
            render::draw_arena(self, &p, &view);
            // On-screen pilot controls (virtual sticks, fire + skill buttons).
            touch::draw_controls(self, &p);
            // Piloting? Show the bilingual cheat-sheet card.
            if self.player.is_some() {
                draw_pilot_hint(self, &p);
            }
        }
        // Full HUD stack: header, telemetry panel, footer, pause overlay,
        // control deck, intro — or the ladder page — through the widget
        // registry.
        hud::draw(self, &p);
    }
}

fn draw_pilot_hint(app: &App, p: &Painter) {
    let x = ARENA_X + ARENA_W - 300.0 - 16.0;
    let y = ARENA_Y + ARENA_H - 166.0;
    let w = 300.0;
    let h = 96.0;
    p.round_rect(x, y, w, h, 0.1, col(0xF8F5EC, 0.94));
    p.round_lines(x, y, w, h, 0.1, 1.2, col(C_BORDER, 1.0));
    p.rect(x, y + 10.0, 3.0, h - 20.0, col(C_RED, 0.85));
    p.text(&app.fonts.semi, "亲征 · PILOT", x + 14.0, y + 8.0, 14.0, col(C_TEXT, 0.95));
    p.text(&app.fonts.medium, "驾驶 W A S D · 方向键", x + 14.0, y + 30.0, 11.0, col(C_DIM, 0.95));
    p.text(&app.fonts.mono, "WASD / ARROWS · DRIVE", x + 14.0, y + 43.0, 6.5, col(C_DIMMER, 0.9));
    p.text(&app.fonts.medium, "瞄准鼠标 · 左键开火", x + 14.0, y + 55.0, 11.0, col(C_DIM, 0.95));
    p.text(&app.fonts.mono, "MOUSE AIM · LMB FIRE", x + 14.0, y + 68.0, 6.5, col(C_DIMMER, 0.9));
    let mode = match app.dev.drive {
        crate::dev::DriveMode::Easy => "易驾 EASY · U 换",
        crate::dev::DriveMode::Classic => "经典 CLASSIC · U 换",
    };
    p.text(&app.fonts.semi, mode, x + 14.0, y + 80.0, 10.5, col(C_CYAN, 0.95));
    p.text_right(
        &app.fonts.mono,
        "技能 1-5 · 刹 X",
        x + w - 12.0,
        y + 80.0,
        6.5,
        col(C_DIMMER, 0.9),
    );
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
    match kind {
        tanksim::MapKind::Arena => "中垒 CENTRAL KEEP",
        tanksim::MapKind::Fortress => "十字堡 BASTION CROSS",
        tanksim::MapKind::Streets => "断垣街巷 RUINED STREETS",
        tanksim::MapKind::Wildfield => "高莽之原 TALL MEADOW",
        tanksim::MapKind::River => "渡河之阵 RIVER CROSSING",
    }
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
// (?guardian=...), open the safe model-link dialog, deliver a dialog-chosen
// URL, open a file picker, and deliver a picked JSON file.
#[cfg(target_arch = "wasm32")]
mod warden_bridge {
    #[link(wasm_import_module = "env")]
    extern "C" {
        pub fn nta_guardian_url(ptr: *mut u8, cap: u32) -> i32;
        pub fn nta_pick_file();
        pub fn nta_poll_model(ptr: *mut u8, cap: u32) -> i32;
        pub fn nta_poll_url(ptr: *mut u8, cap: u32) -> i32;
        pub fn nta_open_link_dialog();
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

/// Poll the JS bridge for a dialog-chosen custom model URL (web only).
fn warden_poll_custom_url() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        let len = warden_bridge::nta_poll_url(WARDEN_BUF.as_mut_ptr(), WARDEN_BUF.len() as u32);
        if len <= 0 {
            return None;
        }
        let s = std::slice::from_raw_parts(WARDEN_BUF.as_ptr(), len as usize);
        String::from_utf8(s.to_vec()).ok().filter(|s| !s.is_empty())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// Open the browser's safe model-link dialog (web only). Validation lives
/// on the page side; the wasm only ever receives a vetted https URL.
fn warden_open_link_dialog() {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        warden_bridge::nta_open_link_dialog();
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        println!("model link dialog is a web feature");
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

// ---------------------------------------------------------------------------
// Fleet pack delivery ("plug a stronger model into every tank"). The whole
// 8-brain league can be replaced at boot via ?pack=<url> (any hosted
// BrainPack JSON — GitHub raw, jsDelivr, the same-origin cloud copy), from
// a deck preset, or hot-swapped mid-battle from a picked local file. The
// live evolution restarts from the new, stronger base.
// ---------------------------------------------------------------------------
#[cfg(target_arch = "wasm32")]
mod fleet_bridge {
    #[link(wasm_import_module = "env")]
    extern "C" {
        pub fn nta_pack_url(ptr: *mut u8, cap: u32) -> i32;
        pub fn nta_pick_fleet();
        pub fn nta_poll_fleet(ptr: *mut u8, cap: u32) -> i32;
    }
}

#[cfg(target_arch = "wasm32")]
#[allow(static_mut_refs)]
static mut FLEET_BUF: [u8; 512 * 1024] = [0u8; 512 * 1024];

/// Fleet pack URL (from ?pack= on web, NTA_PACK_URL env on desktop).
#[allow(static_mut_refs)]
fn fleet_pack_url() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        let len = fleet_bridge::nta_pack_url(FLEET_BUF.as_mut_ptr(), FLEET_BUF.len() as u32);
        if len <= 0 {
            return None;
        }
        let s = std::slice::from_raw_parts(FLEET_BUF.as_ptr(), len as usize);
        String::from_utf8(s.to_vec()).ok().filter(|s| !s.is_empty())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var("NTA_PACK_URL").ok().filter(|s| !s.is_empty())
    }
}

/// Open the browser file picker for a fleet pack JSON (web only).
fn fleet_pick_file() {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        fleet_bridge::nta_pick_fleet();
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        println!("fleet pack file picking is a web feature");
    }
}

/// Poll the JS bridge for a user-picked fleet pack JSON (web only).
#[allow(static_mut_refs)]
fn fleet_poll_picked_pack() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        let len = fleet_bridge::nta_poll_fleet(FLEET_BUF.as_mut_ptr(), FLEET_BUF.len() as u32);
        if len <= 0 {
            return None;
        }
        let s = std::slice::from_raw_parts(FLEET_BUF.as_ptr(), len as usize);
        String::from_utf8(s.to_vec()).ok()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// Validate a fleet-pack JSON: (8 brains, meta, CN mode, EN mode).
/// Eight-brain packs field one-for-one; a single strong policy is
/// broadcast across all eight chassis.
fn parse_fleet_pack(text: &str) -> Option<(Vec<Brain>, BrainMeta, &'static str, &'static str)> {
    let pack: BrainPack = serde_json::from_str(text).ok()?;
    if pack.meta.inputs != INPUTS || pack.meta.hidden != HIDDEN || pack.meta.outputs != OUTPUTS {
        return None;
    }
    if pack.brains.len() >= 8 {
        if pack.brains.iter().any(|b| !b.is_valid()) {
            return None;
        }
        Some((
            pack.brains[..8].to_vec(),
            pack.meta,
            "八脑之包",
            "8-brain league",
        ))
    } else if pack.brains.len() == 1 {
        if !pack.brains[0].is_valid() {
            return None;
        }
        Some((
            vec![pack.brains[0].clone(); 8],
            pack.meta,
            "独脑广播",
            "1-brain broadcast",
        ))
    } else {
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
                "同源云端 ./guardian.json",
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
        "内嵌 compiled-in",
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
    let mut fleet_origin = "联盟 PPO 检查点".to_string();
    let mut fleet_origin_en = "PPO league checkpoint".to_string();
    if let Some(text) = tanksim::evolve::load_evolved_state() {
        if let Ok(evolved) = serde_json::from_str::<BrainPack>(&text) {
            if evolved.brains.len() == 8
                && evolved.brains[0].is_valid()
                && evolved.meta.inputs == INPUTS
                && evolved.meta.outputs == OUTPUTS
            {
                pack = evolved;
                fleet_origin = "天演存档续跑".to_string();
                fleet_origin_en = "resumed live evolution".to_string();
            }
        }
    }
    // ?pack=<url>: field a hosted / GitHub BrainPack instead — the strong
    // fleet-model path (takes priority over the saved evolution).
    if let Some(url) = fleet_pack_url() {
        match load_string(&url).await {
            Ok(text) => match parse_fleet_pack(&text) {
                Some((brains, meta, mode_cn, mode_en)) => {
                    pack = BrainPack {
                        meta,
                        fitness: pack.fitness,
                        brains,
                    };
                    fleet_origin = format!("{} · {}", mode_cn, url);
                    fleet_origin_en = format!("{} · {}", mode_en, url);
                    println!("fleet pack: custom URL {}", url);
                }
                None => println!(
                    "fleet pack: URL {} invalid or incompatible, keeping default",
                    url
                ),
            },
            Err(_) => println!("fleet pack: URL {} unreachable, keeping default", url),
        }
    }
    let mut app = App::new(fonts, sfx, pack, warden);
    app.fleet_origin = fleet_origin;
    app.fleet_origin_en = fleet_origin_en;
    // Season ladder: restore the persisted Elo table.
    if let Some(l) = ladder::Ladder::load() {
        app.ladder = l;
    }
    // Debug harness (headless verification): auto-start and dump screenshots.
    // NTA_UI_SHOT=<state> stages a specific UI state for capture:
    //   battle | paused | deck | deck_view | deck_units | deck_tune |
    //   deck_evo | deck_warden | pilot
    let ui_shot = std::env::var("NTA_UI_SHOT").ok();
    let autostart = std::env::var("NTA_AUTOSTART").is_ok() || ui_shot.is_some();
    let shot_dir = std::env::var("NTA_SHOT_DIR").ok();
    let mut shot_timer = 0.0f32;
    let mut shot_index = 0u32;
    const SHOT_COUNT: u32 = 10;
    const SHOT_EVERY: f32 = 2.5;
    let (shot_count, shot_every) = if ui_shot.is_some() { (3u32, 1.4f32) } else { (SHOT_COUNT, SHOT_EVERY) };
    if autostart {
        app.start();
    }
    if let Some(mode) = &ui_shot {
        // Let the intro/boot clear, then stage the requested UI state.
        app.focus = Some(2);
        match mode.as_str() {
            "paused" => app.paused = true,
            "ladder" => {
                app.show_ladder = true;
            },
            "deck" | "deck_sim" => {
                app.dev.open = true;
                app.dev.tab = 0;
                app.dev.open_t = 1.0;
            }
            "deck_view" => {
                app.dev.open = true;
                app.dev.tab = 1;
                app.dev.open_t = 1.0;
            }
            "deck_units" => {
                app.dev.open = true;
                app.dev.tab = 2;
                app.dev.open_t = 1.0;
            }
            "deck_tune" => {
                app.dev.open = true;
                app.dev.tab = 3;
                app.dev.open_t = 1.0;
            }
            "deck_evo" => {
                app.dev.open = true;
                app.dev.tab = 4;
                app.dev.open_t = 1.0;
            }
            "deck_warden" => {
                app.dev.open = true;
                app.dev.tab = 5;
                app.dev.open_t = 1.0;
            }
            "pilot" => {
                app.player = Some(0);
                app.camera.mode = CamMode::Focus;
            }
            _ => {}
        }
    }
    loop {
        let dt = get_frame_time().clamp(0.0001, 0.05);
        // Dev-requested cloud model reload (async fetch off the hot path).
        if app.warden_reload {
            app.warden_reload = false;
            match load_string(GUARDIAN_CLOUD_PATH).await {
                Ok(text) if app.swap_warden_model(&text, "CLOUD", "同源云端 ./guardian.json") => {
                    if let Some(pos) = app.world.tanks.first().map(|t| t.pos) {
                        app.fx.float(
                            pos + Vec2::new(0.0, -30.0),
                            "云端已载 · CLOUD RELOADED",
                            warden_col(1.0),
                            10.0,
                        );
                    }
                }
                _ => {
                    if let Some(pos) = app.world.tanks.first().map(|t| t.pos) {
                        app.fx.float(
                            pos + Vec2::new(0.0, -30.0),
                            "云端不达 · CLOUD OFFLINE",
                            col(C_RED, 1.0),
                            10.0,
                        );
                    }
                }
            }
        }
        // Model-link preset / dialog URL reload: fetch, validate, hot-swap.
        if let Some(url) = app.warden_reload_url.take() {
            match load_string(&url).await {
                Ok(text) if app.swap_warden_model(&text, "URL", &url) => {
                    if let Some(pos) = app.world.tanks.first().map(|t| t.pos) {
                        app.fx.float(
                            pos + Vec2::new(0.0, -30.0),
                            "自定模型已载 · URL LOADED",
                            warden_col(1.0),
                            10.0,
                        );
                    }
                }
                _ => {
                    if let Some(pos) = app.world.tanks.first().map(|t| t.pos) {
                        app.fx.float(
                            pos + Vec2::new(0.0, -30.0),
                            "网址不达或模式不合 · URL FAILED",
                            col(C_RED, 1.0),
                            10.0,
                        );
                    }
                }
            }
        }
        // Fleet-pack preset reload: fetch, validate, whole-league hot-swap.
        if let Some(url) = app.fleet_reload_url.take() {
            match load_string(&url).await {
                Ok(text) if app.swap_fleet_pack(&text, &url) => {
                    let pos = Vec2::new(tanksim::WORLD_W * 0.5, tanksim::WORLD_H * 0.5);
                    app.fx.float(
                        pos + Vec2::new(0.0, -30.0),
                        "全队已换脑 · FLEET PACK LOADED",
                        col(C_CYAN, 1.0),
                        10.0,
                    );
                }
                _ => {
                    let pos = Vec2::new(tanksim::WORLD_W * 0.5, tanksim::WORLD_H * 0.5);
                    app.fx.float(
                        pos + Vec2::new(0.0, -30.0),
                        "包不合或网址不达 · PACK FAILED",
                        col(C_RED, 1.0),
                        10.0,
                    );
                }
            }
        }
        app.update(dt);
        app.draw();
        if let Some(dir) = &shot_dir {
            shot_timer += dt;
            if shot_timer >= shot_every && shot_index < shot_count {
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
            if shot_index >= shot_count {
                // Verification run complete.
                break;
            }
        }
        next_frame().await;
    }
}
