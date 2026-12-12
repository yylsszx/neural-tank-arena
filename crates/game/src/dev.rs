//! Developer console (backtick / Tab). Live tuning of the running battle:
//! time control, overlays, spawning, ten combat-parameter sliders, and the
//! live-evolution governor. Everything here mutates state that the
//! simulation reads directly, so changes take effect on the next tick.

use macroquad::prelude::*;
use tanksim::Tuning;

use crate::theme::*;
use crate::App;

pub const DEV_W: f32 = 312.0;
const ROW_H: f32 = 22.0;
const PAD: f32 = 10.0;

/// Which `Tuning` field a slider edits.
#[derive(Clone, Copy, PartialEq)]
enum Tun {
    MaxSpeed,
    BulletDamage,
    BulletSpeed,
    FireCooldown,
    TurretRate,
    TurnRate,
    TankHp,
    DashBoost,
    EmpRadius,
    RespawnDelay,
}

impl Tun {
    fn label(self) -> &'static str {
        match self {
            Tun::MaxSpeed => "max speed",
            Tun::BulletDamage => "shell dmg",
            Tun::BulletSpeed => "shell speed",
            Tun::FireCooldown => "reload",
            Tun::TurretRate => "turret rate",
            Tun::TurnRate => "turn rate",
            Tun::TankHp => "hull hp",
            Tun::DashBoost => "dash boost",
            Tun::EmpRadius => "emp radius",
            Tun::RespawnDelay => "respawn",
        }
    }
    fn range(self) -> (f32, f32) {
        match self {
            Tun::MaxSpeed => (100.0, 280.0),
            Tun::BulletDamage => (8.0, 40.0),
            Tun::BulletSpeed => (300.0, 900.0),
            Tun::FireCooldown => (0.2, 1.2),
            Tun::TurretRate => (1.0, 8.0),
            Tun::TurnRate => (1.0, 5.0),
            Tun::TankHp => (60.0, 220.0),
            Tun::DashBoost => (1.0, 3.0),
            Tun::EmpRadius => (80.0, 420.0),
            Tun::RespawnDelay => (0.0, 6.0),
        }
    }
    fn get(self, t: &Tuning) -> f32 {
        match self {
            Tun::MaxSpeed => t.max_speed,
            Tun::BulletDamage => t.bullet_damage,
            Tun::BulletSpeed => t.bullet_speed,
            Tun::FireCooldown => t.fire_cooldown,
            Tun::TurretRate => t.turret_rate,
            Tun::TurnRate => t.turn_rate,
            Tun::TankHp => t.tank_hp,
            Tun::DashBoost => t.dash_boost,
            Tun::EmpRadius => t.emp_radius,
            Tun::RespawnDelay => t.respawn_delay,
        }
    }
    fn set(self, t: &mut Tuning, v: f32) {
        match self {
            Tun::MaxSpeed => t.max_speed = v,
            Tun::BulletDamage => t.bullet_damage = v,
            Tun::BulletSpeed => t.bullet_speed = v,
            Tun::FireCooldown => t.fire_cooldown = v,
            Tun::TurretRate => t.turret_rate = v,
            Tun::TurnRate => t.turn_rate = v,
            Tun::TankHp => t.tank_hp = v,
            Tun::DashBoost => t.dash_boost = v,
            Tun::EmpRadius => t.emp_radius = v,
            Tun::RespawnDelay => t.respawn_delay = v,
        }
    }
}

const SLIDERS: [Tun; 10] = [
    Tun::MaxSpeed,
    Tun::BulletDamage,
    Tun::BulletSpeed,
    Tun::FireCooldown,
    Tun::TurretRate,
    Tun::TurnRate,
    Tun::TankHp,
    Tun::DashBoost,
    Tun::EmpRadius,
    Tun::RespawnDelay,
];

/// FX quality tier. AUTO resolves to High / Balanced / Lite from the
/// measured framerate; manual picks are sticky.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quality {
    Auto,
    High,
    Balanced,
    Lite,
}

impl Quality {
    pub fn label(self) -> &'static str {
        match self {
            Quality::Auto => "AUTO",
            Quality::High => "HIGH",
            Quality::Balanced => "BALANCED",
            Quality::Lite => "LITE",
        }
    }
}

pub struct DevState {
    pub open: bool,
    pub show_all_vision: bool,
    pub show_observations: bool,
    pub show_grid: bool,
    pub slowmo: bool,
    /// Live browser evolution master switch.
    pub evolve_enabled: bool,
    /// Generation counter carried across matches/sessions.
    pub evolve_start_gen: u32,
    /// FX quality selection (AUTO adapts to the measured framerate).
    pub quality: Quality,
    /// Resolved quality tier: 0 high, 1 balanced, 2 lite.
    pub resolved: u8,
    /// Whether the FPS / load meter is drawn on the battle view.
    pub show_fps: bool,
    /// Slider currently being dragged.
    sel_slider: Option<usize>,
    /// AUTO governor cooldown (seconds between tier changes).
    auto_timer: f32,
}

impl DevState {
    pub fn new() -> Self {
        Self {
            open: false,
            show_all_vision: false,
            show_observations: false,
            show_grid: false,
            slowmo: true,
            evolve_enabled: false,
            evolve_start_gen: 0,
            quality: Quality::Auto,
            resolved: 0,
            show_fps: true,
            sel_slider: None,
            auto_timer: 0.0,
        }
    }

    /// AUTO quality governor: drop FX / evolution load when the framerate
    /// sags, climb back when there is headroom (1.2s hysteresis so it never
    /// oscillates visibly). The visible battle always wins.
    pub fn auto_step(&mut self, dt: f32, fps: f32) {
        if self.quality != Quality::Auto {
            self.resolved = match self.quality {
                Quality::High => 0,
                Quality::Balanced => 1,
                Quality::Lite => 2,
                Quality::Auto => self.resolved,
            };
            return;
        }
        self.auto_timer -= dt;
        if self.auto_timer > 0.0 {
            return;
        }
        self.auto_timer = 1.2;
        if fps > 0.0 && fps < 42.0 {
            self.resolved = (self.resolved + 1).min(2);
        } else if fps > 56.0 && self.resolved > 0 {
            self.resolved -= 1;
        }
    }

    /// (density, particle cap) for the resolved tier.
    pub fn fx(&self) -> (f32, usize) {
        match self.resolved {
            0 => (1.0, 2600),
            1 => (0.55, 1400),
            _ => (0.28, 600),
        }
    }
}

/// Panel origin (top-right of the battle frame).
pub fn origin() -> (f32, f32) {
    (
        ARENA_X + ARENA_W - DEV_W - 14.0,
        ARENA_Y + 14.0,
    )
}

fn header_rects() -> Vec<(&'static str, f32, f32, f32)> {
    // (label, y, w, h) rows used by both draw and click handling.
    let (x0, y0) = origin();
    let mut y = y0 + 46.0;
    let mut out = Vec::new();
    // SIM block
    out.push(("SECTION_SIM", y, 0.0, 0.0));
    y += ROW_H;
    out.push(("BTN_PAUSE", y, 92.0, ROW_H));
    out.push(("BTN_STEP", y + 100.0, 92.0, ROW_H));
    y += ROW_H + 4.0;
    out.push(("SPEED_ROW", y, DEV_W - PAD * 2.0, ROW_H));
    y += ROW_H + 2.0;
    out.push(("TOG_SLOWMO", y, DEV_W - PAD * 2.0, ROW_H));
    y += ROW_H + 6.0;
    // VIEW block
    out.push(("SECTION_VIEW", y, 0.0, 0.0));
    y += ROW_H;
    out.push(("TOG_VISION", y, DEV_W - PAD * 2.0, ROW_H));
    y += ROW_H + 2.0;
    out.push(("TOG_OBS", y, DEV_W - PAD * 2.0, ROW_H));
    y += ROW_H + 2.0;
    out.push(("TOG_FPS", y, DEV_W - PAD * 2.0, ROW_H));
    y += ROW_H + 6.0;
    // PERF block
    out.push(("SECTION_PERF", y, 0.0, 0.0));
    y += ROW_H;
    out.push(("QUALITY_ROW", y, DEV_W - PAD * 2.0, ROW_H));
    y += ROW_H + 2.0;
    out.push(("PERF_STATUS", y, 0.0, 0.0));
    y += ROW_H + 6.0;
    // SPAWN block
    out.push(("SECTION_SPAWN", y, 0.0, 0.0));
    y += ROW_H;
    out.push(("BTN_SPAWN", y, 140.0, ROW_H));
    out.push(("BTN_REVIVE", y + 148.0, 140.0, ROW_H));
    y += ROW_H + 6.0;
    // TUNE block
    out.push(("SECTION_TUNE", y, 0.0, 0.0));
    y += ROW_H;
    for i in 0..SLIDERS.len() {
        out.push(("SLIDER", y, DEV_W - PAD * 2.0, ROW_H));
        y += ROW_H + 2.0;
        let _ = i;
    }
    y += 4.0;
    out.push(("BTN_RESET_TUNE", y, 140.0, ROW_H));
    y += ROW_H + 6.0;
    // EVOLVE block
    out.push(("SECTION_EVOLVE", y, 0.0, 0.0));
    y += ROW_H;
    out.push(("BTN_EVOLVE", y, 140.0, ROW_H));
    out.push(("BTN_EVOSAVE", y + 148.0, 140.0, ROW_H));
    y += ROW_H + 2.0;
    out.push(("EVOLVE_STATUS", y, 0.0, 0.0));
    y += ROW_H + 6.0;
    out.push(("BTN_EVORESET", y, 140.0, ROW_H));
    y += ROW_H + 6.0;
    // WARDEN (order-keeper) block
    out.push(("SECTION_WARDEN", y, 0.0, 0.0));
    y += ROW_H;
    out.push(("TOG_WARDEN", y, DEV_W - PAD * 2.0, ROW_H));
    y += ROW_H + 2.0;
    out.push(("BTN_WRELOAD", y, 140.0, ROW_H));
    out.push(("BTN_WEMBED", y + 148.0, 140.0, ROW_H));
    y += ROW_H + 2.0;
    out.push(("BTN_WPICK", y, DEV_W - PAD * 2.0, ROW_H));
    y += ROW_H + 2.0;
    out.push(("WHEAT_ROW", y, DEV_W - PAD * 2.0, ROW_H));
    y += ROW_H + 4.0;
    out.push(("WARDEN_STATUS", y, 0.0, 0.0));
    y += ROW_H;
    let _ = y;
    let _ = x0;
    out
}

fn panel_height() -> f32 {
    let rows = header_rects();
    let last = rows.last().map(|(_, y, _, h)| y + h).unwrap_or(0.0);
    last - origin().1 + PAD
}

fn in_panel(bx: f32, by: f32) -> bool {
    let (x0, y0) = origin();
    bx >= x0 && bx <= x0 + DEV_W && by >= y0 && by <= y0 + panel_height()
}

/// Handle a click inside the dev panel. Returns true if swallowed.
pub fn handle_click(app: &mut App, bx: f32, by: f32) -> bool {
    if !app.dev.open || !in_panel(bx, by) {
        return false;
    }
    let rects = header_rects();
    for (label, y, w, h) in rects {
        if w <= 0.0 {
            continue; // section headers and status rows are not clickable
        }
        let (x0, _) = origin();
        if !(bx >= x0 + PAD && bx <= x0 + PAD + w && by >= y && by <= y + h) {
            continue;
        }
        match label {
            "BTN_PAUSE" => {
                app.paused = !app.paused;
            }
            "BTN_STEP" => {
                app.simulate_tick();
                app.process_events();
            }
            "TOG_SLOWMO" => app.dev.slowmo = !app.dev.slowmo,
            "TOG_VISION" => app.dev.show_all_vision = !app.dev.show_all_vision,
            "TOG_OBS" => app.dev.show_observations = !app.dev.show_observations,
            "TOG_FPS" => app.dev.show_fps = !app.dev.show_fps,
            "BTN_SPAWN" => app.spawn_tank_at_cursor(),
            "BTN_REVIVE" => {
                let hp = app.world.tuning.tank_hp;
                for t in app.world.tanks.iter_mut() {
                    t.alive = true;
                    t.hp = hp;
                    t.respawn_timer = 0.0;
                }
            }
            "BTN_RESET_TUNE" => app.world.tuning = Tuning::default(),
            "BTN_EVOLVE" => {
                app.dev.evolve_enabled = !app.dev.evolve_enabled;
            }
            "BTN_EVOSAVE" => {
                if let Some(evo) = app.evolution.as_ref() {
                    if let Ok(json) = serde_json::to_string(&evo.pack()) {
                        tanksim::evolve::save_evolved_state(&json);
                        app.fx.float(
                            app.world.tanks[0].pos + tanksim::Vec2::new(0.0, -30.0),
                            "EVOLUTION SAVED",
                            col(C_GREEN, 1.0),
                            10.0,
                        );
                    }
                } else if let Ok(json) = serde_json::to_string(&crate::pack_now(app)) {
                    tanksim::evolve::save_evolved_state(&json);
                }
            }
            "BTN_EVORESET" => {
                tanksim::evolve::clear_evolved_state();
                app.evolution = None;
                app.evolve_pending = None;
                app.dev.evolve_enabled = false;
                app.dev.evolve_start_gen = 0;
                let n = app.base_pack.brains.len().min(8);
                app.brains = app.base_pack.brains[..n].to_vec();
                app.hidden = vec![[0.0; tanksim::nn::HIDDEN]; 8];
                app.outputs = vec![[0.0; tanksim::nn::OUTPUTS]; 8];
            }
            "TOG_WARDEN" => {
                let on = app.world.tuning.warden_enabled;
                if on {
                    if let Some(wi) = app.world.warden_index() {
                        app.world.tanks[wi].alive = false;
                        app.world.tanks[wi].hp = 0.0;
                        app.world.tanks[wi].respawn_timer = 1.0e9;
                        app.world.tanks[wi].vel = tanksim::Vec2::ZERO;
                    }
                } else if app.warden.is_some() && app.world.warden_index().is_none() {
                    app.world.spawn_warden();
                }
                app.world.tuning.warden_enabled = !on;
            }
            "BTN_WRELOAD" => {
                app.warden_reload = true;
            }
            "BTN_WEMBED" => {
                let factory = app.warden.as_ref().map(|w| w.factory.clone());
                if let (Some(w), Some(factory)) = (app.warden.as_mut(), factory) {
                    w.brain = factory;
                    w.source = "EMBEDDED";
                    w.origin = "compiled-in".to_string();
                    w.decisions = 0;
                    w.infer_us = 0.0;
                }
            }
            "BTN_WPICK" => {
                crate::warden_pick_file();
            }
            "SLIDER" => {
                // Which slider: count slider rows before y.
                if let Some(idx) = slider_index_at(by) {
                    app.dev.sel_slider = Some(idx);
                    set_slider(app, idx, bx);
                }
            }
            _ => {}
        }
        // Speed buttons are a row of five small buttons.
        if label == "SPEED_ROW" {
            let (x0, _) = origin();
            let mut x = x0 + PAD;
            for v in [0.25f32, 0.5, 1.0, 2.0, 4.0] {
                let w = 52.0;
                if bx >= x && bx <= x + w {
                    app.speed = v;
                    app.paused = false;
                }
                x += w + 6.0;
            }
        }
        // FX quality tier: a row of four small buttons.
        if label == "QUALITY_ROW" {
            let (x0, _) = origin();
            let mut x = x0 + PAD;
            for q in [Quality::Auto, Quality::High, Quality::Balanced, Quality::Lite] {
                let w = 64.0;
                if bx >= x && bx <= x + w {
                    app.dev.quality = q;
                    if q != Quality::Auto {
                        app.dev.resolved = match q {
                            Quality::High => 0,
                            Quality::Balanced => 1,
                            Quality::Lite => 2,
                            Quality::Auto => app.dev.resolved,
                        };
                    }
                }
                x += w + 6.0;
            }
        }
        // Warden enforcement heat: a row of three small buttons.
        if label == "WHEAT_ROW" {
            let (x0, _) = origin();
            let mut x = x0 + PAD + 100.0;
            for v in [0.5f32, 1.0, 1.5] {
                let w = 56.0;
                if bx >= x && bx <= x + w {
                    app.world.tuning.warden_aggression = v;
                }
                x += w + 6.0;
            }
        }
        return true;
    }
    true
}

fn slider_index_at(by: f32) -> Option<usize> {
    let rects = header_rects();
    let mut seen = 0usize;
    for (label, y, w, _) in rects {
        if label == "SLIDER" {
            if w > 0.0 && by >= y && by <= y + ROW_H {
                return Some(seen);
            }
            seen += 1;
        }
    }
    None
}

fn slider_track(_app: &App, idx: usize) -> (f32, f32) {
    // Returns (track_x, track_w) in design coords.
    let (x0, _) = origin();
    let rects = header_rects();
    let mut seen = 0usize;
    for (label, y, _, _) in rects {
        if label != "SLIDER" {
            continue;
        }
        if seen == idx {
            let label_w = 86.0;
            let val_w = 44.0;
            let track_x = x0 + PAD + label_w + 6.0;
            let track_w = DEV_W - PAD * 2.0 - label_w - val_w - 12.0;
            let _ = y;
            return (track_x, track_w);
        }
        seen += 1;
    }
    (x0 + PAD, DEV_W - PAD * 2.0)
}

fn set_slider(app: &mut App, idx: usize, bx: f32) {
    let (track_x, track_w) = slider_track(app, idx);
    let f = ((bx - track_x) / track_w).clamp(0.0, 1.0);
    if let Some(t) = SLIDERS.get(idx) {
        let (lo, hi) = t.range();
        t.set(&mut app.world.tuning, lo + f * (hi - lo));
    }
}

/// Held-button slider dragging.
pub fn handle_drag(app: &mut App) {
    if let Some(idx) = app.dev.sel_slider {
        if is_mouse_button_down(MouseButton::Left) {
            let p = Painter::new();
            let (mx, my) = mouse_position();
            let bx = (mx - p.ox) / p.s;
            let by = (my - p.oy) / p.s;
            if in_panel(bx, by) {
                set_slider(app, idx, bx);
            }
        } else {
            app.dev.sel_slider = None;
        }
    }
}

fn toggle_box(p: &Painter, app: &App, x: f32, y: f32, on: bool, label: &str) {
    let c = if on { col(C_GREEN, 0.95) } else { col(C_DIM, 0.8) };
    p.rect_lines(x, y + 3.0, 12.0, 12.0, 1.0, c);
    if on {
        p.rect(x + 3.0, y + 6.0, 6.0, 6.0, c);
    }
    p.text(&app.fonts.mono, label, x + 20.0, y + 4.0, 10.0, col(C_TEXT, 0.85));
}

fn button(p: &Painter, app: &App, x: f32, y: f32, w: f32, h: f32, label: &str, active: bool) {
    let bg = if active {
        col(0x123242, 0.95)
    } else {
        col(0x0C1523, 0.92)
    };
    p.round_rect(x, y, w, h, 0.18, bg);
    p.round_lines(x, y, w, h, 0.18, 1.0, if active { col(C_CYAN, 0.5) } else { col(C_BORDER, 0.9) });
    p.text_center(&app.fonts.mono, label, x + w * 0.5, y + 6.5, 10.5, col(C_TEXT, 0.9));
}

pub fn draw(app: &mut App, p: &Painter) {
    let (x0, y0) = origin();
    let h = panel_height();
    // Backdrop
    p.round_rect(x0, y0, DEV_W, h, 0.06, Color::new(0.02, 0.04, 0.07, 0.88));
    p.round_lines(x0, y0, DEV_W, h, 0.06, 1.2, col(C_CYAN, 0.35));
    p.rect(x0 + 2.0, y0 + 22.0, 2.5, 18.0, col(C_ORANGE, 0.85));
    p.text(
        &app.fonts.semi,
        "DEV CONSOLE",
        x0 + 12.0,
        y0 + 14.0,
        13.0,
        col(C_TEXT, 0.95),
    );
    p.text_right(
        &app.fonts.mono,
        "` / TAB",
        x0 + DEV_W - 10.0,
        y0 + 18.0,
        9.0,
        col(C_DIM, 0.9),
    );

    let rects = header_rects();
    let speed_vals = [0.25f32, 0.5, 1.0, 2.0, 4.0];
    for (label, y, w, _h) in rects {
        match label {
            "SECTION_SIM" => {
                p.text(&app.fonts.mono, "SIMULATION", x0 + PAD, y + 3.0, 9.0, col(C_CYAN, 0.85));
                p.line(x0 + PAD + 74.0, y + 11.0, x0 + DEV_W - PAD, y + 11.0, 0.8, col(C_BORDER, 0.8));
            }
            "BTN_PAUSE" => {
                button(p, app, x0 + PAD, y, w, ROW_H, if app.paused { "RESUME" } else { "PAUSE" }, app.paused);
            }
            "BTN_STEP" => {
                button(p, app, x0 + PAD + 100.0, y, w, ROW_H, "STEP >", false);
            }
            "SPEED_ROW" => {
                let mut x = x0 + PAD;
                for v in speed_vals {
                    let active = (app.speed - v).abs() < 1e-3;
                    button(p, app, x, y, 52.0, ROW_H, &format!("{}x", v), active);
                    x += 58.0;
                }
            }
            "TOG_SLOWMO" => {
                toggle_box(p, app, x0 + PAD, y, app.dev.slowmo, "kill-cam slow motion");
            }
            "SECTION_VIEW" => {
                p.text(&app.fonts.mono, "OVERLAYS", x0 + PAD, y + 3.0, 9.0, col(C_CYAN, 0.85));
                p.line(x0 + PAD + 74.0, y + 11.0, x0 + DEV_W - PAD, y + 11.0, 0.8, col(C_BORDER, 0.8));
            }
            "TOG_VISION" => {
                toggle_box(p, app, x0 + PAD, y, app.dev.show_all_vision, "vision cones (all units)");
            }
            "TOG_OBS" => {
                toggle_box(p, app, x0 + PAD, y, app.dev.show_observations, "focus observation vector");
            }
            "TOG_FPS" => {
                toggle_box(p, app, x0 + PAD, y, app.dev.show_fps, "fps + load meter");
            }
            "SECTION_PERF" => {
                p.text(&app.fonts.mono, "PERFORMANCE", x0 + PAD, y + 3.0, 9.0, col(C_CYAN, 0.85));
                p.line(x0 + PAD + 88.0, y + 11.0, x0 + DEV_W - PAD, y + 11.0, 0.8, col(C_BORDER, 0.8));
            }
            "QUALITY_ROW" => {
                let mut x = x0 + PAD;
                for q in [Quality::Auto, Quality::High, Quality::Balanced, Quality::Lite] {
                    let active = app.dev.quality == q;
                    button(p, app, x, y, 64.0, ROW_H, q.label(), active);
                    x += 70.0;
                }
            }
            "PERF_STATUS" => {
                let fps = app.fps;
                let tier = ["HIGH", "BALANCED", "LITE"][app.dev.resolved as usize % 3];
                let parts = app.fx.particle_count();
                p.text(
                    &app.fonts.mono,
                    &format!("{:.0} FPS  ·  FX {}  ·  PART {}/{}", fps, tier, parts, app.fx.cap),
                    x0 + PAD,
                    y + 3.0,
                    9.0,
                    col(C_TEXT, 0.8),
                );
                let f = (fps / 60.0).clamp(0.0, 1.0);
                let bw = DEV_W - PAD * 2.0;
                p.rect(x0 + PAD, y + 12.0, bw, 4.0, Color::new(0.0, 0.0, 0.0, 0.6));
                let (rc, gc, bc) = if f > 0.9 {
                    (0.42f32, 1.0f32, 0.66f32)
                } else if f > 0.6 {
                    (1.0, 0.81, 0.26)
                } else {
                    (1.0, 0.36, 0.44)
                };
                p.rect(x0 + PAD, y + 12.0, bw * f, 4.0, Color::new(rc, gc, bc, 0.85));
            }
            "SECTION_SPAWN" => {
                p.text(&app.fonts.mono, "UNITS", x0 + PAD, y + 3.0, 9.0, col(C_CYAN, 0.85));
                p.line(x0 + PAD + 54.0, y + 11.0, x0 + DEV_W - PAD, y + 11.0, 0.8, col(C_BORDER, 0.8));
            }
            "BTN_SPAWN" => {
                button(p, app, x0 + PAD, y, w, ROW_H, "SPAWN AT CURSOR", false);
            }
            "BTN_REVIVE" => {
                button(p, app, x0 + PAD + 148.0, y, w, ROW_H, "REVIVE ALL", false);
            }
            "SECTION_TUNE" => {
                p.text(&app.fonts.mono, "COMBAT TUNING (LIVE)", x0 + PAD, y + 3.0, 9.0, col(C_CYAN, 0.85));
                p.line(x0 + PAD + 148.0, y + 11.0, x0 + DEV_W - PAD, y + 11.0, 0.8, col(C_BORDER, 0.8));
            }
            "SLIDER" => {
                let idx = slider_index_at(y).unwrap_or(0);
                let t = SLIDERS[idx];
                let (lo, hi) = t.range();
                let v = t.get(&app.world.tuning).clamp(lo, hi);
                let f = (v - lo) / (hi - lo);
                p.text(&app.fonts.mono, t.label(), x0 + PAD, y + 4.0, 9.0, col(C_TEXT, 0.8));
                let (track_x, track_w) = slider_track(app, idx);
                p.rect(track_x, y + 8.0, track_w, 5.0, Color::new(0.0, 0.0, 0.0, 0.6));
                p.rect(track_x, y + 8.0, track_w * f, 5.0, col(C_ORANGE, 0.9));
                let knob = if app.dev.sel_slider == Some(idx) { 3.5 } else { 2.5 };
                p.circle(track_x + track_w * f, y + 10.5, knob, col(C_TEXT, 0.95));
                p.text_right(
                    &app.fonts.mono,
                    &format!("{:>4.1}", v),
                    x0 + DEV_W - PAD,
                    y + 4.0,
                    9.0,
                    col(C_TEXT, 0.9),
                );
            }
            "BTN_RESET_TUNE" => {
                button(p, app, x0 + PAD, y, w, ROW_H, "RESET DEFAULTS", false);
            }
            "SECTION_EVOLVE" => {
                p.text(&app.fonts.mono, "LIVE EVOLUTION", x0 + PAD, y + 3.0, 9.0, col(C_CYAN, 0.85));
                p.line(x0 + PAD + 110.0, y + 11.0, x0 + DEV_W - PAD, y + 11.0, 0.8, col(C_BORDER, 0.8));
            }
            "BTN_EVOLVE" => {
                button(p, app, x0 + PAD, y, w, ROW_H, if app.dev.evolve_enabled { "EVOLVING" } else { "EVOLVE ON" }, app.dev.evolve_enabled);
            }
            "BTN_EVOSAVE" => {
                button(p, app, x0 + PAD + 148.0, y, w, ROW_H, "SAVE BRAINS", false);
            }
            "EVOLVE_STATUS" => {
                let (gen, prog, matches_done) = match app.evolution.as_ref() {
                    Some(e) => (e.generation, e.match_progress(), e.matches_done),
                    None => (app.dev.evolve_start_gen, 0.0, 0),
                };
                p.text(
                    &app.fonts.mono,
                    &format!("GEN {}  ·  BATTLES {}  ·  MATCH", gen, matches_done),
                    x0 + PAD,
                    y + 3.0,
                    9.0,
                    col(C_TEXT, 0.8),
                );
                let bw = DEV_W - PAD * 2.0;
                p.rect(x0 + PAD, y + 12.0, bw, 4.0, Color::new(0.0, 0.0, 0.0, 0.6));
                p.rect(x0 + PAD, y + 12.0, bw * prog, 4.0, col(C_GREEN, 0.85));
            }
            "BTN_EVORESET" => {
                button(p, app, x0 + PAD, y, w, ROW_H, "RESET FACTORY", false);
            }
            "SECTION_WARDEN" => {
                p.text(&app.fonts.mono, "WARDEN ORDER-KEEPER", x0 + PAD, y + 3.0, 9.0, col(C_CYAN, 0.85));
                p.line(x0 + PAD + 156.0, y + 11.0, x0 + DEV_W - PAD, y + 11.0, 0.8, col(C_BORDER, 0.8));
            }
            "TOG_WARDEN" => {
                toggle_box(p, app, x0 + PAD, y, app.world.tuning.warden_enabled, "warden fielded (AI model)");
            }
            "BTN_WRELOAD" => {
                button(p, app, x0 + PAD, y, w, ROW_H, "RELOAD CLOUD", false);
            }
            "BTN_WEMBED" => {
                button(p, app, x0 + PAD + 148.0, y, w, ROW_H, "USE EMBEDDED", false);
            }
            "BTN_WPICK" => {
                button(p, app, x0 + PAD, y, DEV_W - PAD * 2.0, ROW_H, "PICK MODEL FILE (ANY BRAIN JSON)", false);
            }
            "WHEAT_ROW" => {
                p.text(&app.fonts.mono, "enforcement heat", x0 + PAD, y + 4.0, 9.0, col(C_TEXT, 0.8));
                let mut x = x0 + PAD + 100.0;
                for v in [0.5f32, 1.0, 1.5] {
                    let active = (app.world.tuning.warden_aggression - v).abs() < 1e-3;
                    button(p, app, x, y, 56.0, ROW_H, &format!("{}x", v), active);
                    x += 62.0;
                }
            }
            "WARDEN_STATUS" => {
                match app.warden.as_ref() {
                    Some(w) => {
                        let state = match app.world.warden_index() {
                            Some(i) if app.world.tanks[i].alive => "FIELD ACTIVE",
                            Some(_) => "REDEPLOYING",
                            None => "BENCHED",
                        };
                        p.text(
                            &app.fonts.mono,
                            &format!("MODEL {} · {} · {:.0}µs/dec · {} dec", w.source, state, w.infer_us, w.decisions),
                            x0 + PAD,
                            y + 3.0,
                            9.0,
                            col(C_TEXT, 0.8),
                        );
                        p.text(
                            &app.fonts.mono,
                            &w.origin,
                            x0 + PAD,
                            y + 15.0,
                            7.5,
                            col(C_DIM, 0.85),
                        );
                    }
                    None => {
                        p.text(
                            &app.fonts.mono,
                            "MODEL MISSING · train --mode warden",
                            x0 + PAD,
                            y + 3.0,
                            9.0,
                            col(C_RED, 0.9),
                        );
                    }
                }
            }
            _ => {}
        }
    }
    // Tiny help footer for the developer keys.
    p.text(
        &app.fonts.mono,
        "G spawn · K kill · P pilot · Z cam · V cones",
        x0 + PAD,
        y0 + h - 12.0,
        8.0,
        col(C_DIMMER, 0.95),
    );
}
