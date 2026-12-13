//! Tablet-first touch controls.
//!
//! - Left thumb zone: virtual joystick for the hull (forward/back + steer).
//! - Right thumb zone: joystick for turret slew, with a big FIRE button and
//!   five skill buttons in an arc (all >= 48px hit targets).
//! - Not piloting: one-finger drag pans the free camera, pinch zooms, and a
//!   quick tap acts exactly like a mouse click (focus tanks, HUD buttons,
//!   control deck) so the whole UI works finger-first. A tap that starts on
//!   any registered HUD control never pans the camera, and a drag only pans
//!   once it clearly leaves the tap radius — tapping buttons can no longer
//!   nudge the camera into FREE mode (v6 fix).
//! - PILOT button in the header possesses / releases the focused tank (and
//!   always responds, even mid-pilot — the press-order fix lives in main).

use macroquad::prelude::*;
use crate::theme::{
    col, CamMode, View, ARENA_H, ARENA_W, ARENA_X, ARENA_Y, C_BORDER, C_CYAN, C_DIM, C_GREEN,
    C_ORANGE, C_RED, C_TEXT, Painter,
};

use crate::App;

/// Joystick radius in design units (large on purpose: thumb-sized).
pub const STICK_R: f32 = 92.0;
/// Dead zone before the stick engages.
const DEAD: f32 = 14.0;

/// Skill button labels in SKILL order.
pub const SKILL_LABELS: [&str; 5] = ["疾行", "结界", "修缮", "烟幕", "雷殃"];

/// Active virtual stick.
struct Stick {
    id: u64,
    base: (f32, f32),
    pos: (f32, f32),
}

impl Stick {
    fn vec(&self) -> (f32, f32) {
        let (dx, dy) = (self.pos.0 - self.base.0, self.pos.1 - self.base.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len < DEAD {
            (0.0, 0.0)
        } else {
            let r = ((len - DEAD) / (STICK_R - DEAD)).min(1.0);
            (dx / len * r, dy / len * r)
        }
    }
}

/// FIRE / skill button geometry (design units, right-hand cluster).
pub fn fire_button() -> (f32, f32, f32, f32) {
    let x = ARENA_X + ARENA_W - 196.0;
    let y = ARENA_Y + ARENA_H - 118.0;
    (x, y, 104.0, 104.0)
}

/// Five skill buttons fanned above the fire button (kept inside the arena
/// frame so no button ever overlaps the telemetry panel).
pub fn skill_button(k: usize) -> (f32, f32, f32, f32) {
    let (fx, fy, fw, _) = fire_button();
    let w = 58.0;
    let h = 48.0;
    let cx = fx + fw * 0.5;
    let cy = fy - 24.0;
    // fan: tighter arc, offsets left->right above the fire button
    let offs = [(-128.0, -16.0), (-68.0, -32.0), (0.0, -40.0), (68.0, -32.0), (128.0, -16.0)];
    let (ox, oy) = offs[k];
    (cx + ox - w * 0.5, cy + oy, w, h)
}

pub struct TouchState {
    move_stick: Option<Stick>,
    aim_stick: Option<Stick>,
    /// Touches currently down (for pinch / pan / tap detection).
    down: Vec<(u64, (f32, f32))>,
    /// Start of a potential tap (design coords + time).
    tap_start: Option<(u64, (f32, f32))>,
    /// A confirmed tap waiting to be consumed as a click.
    tap: Option<(f32, f32)>,
    /// FIRE button held.
    fire_held: bool,
    /// Pinch state: previous distance between the two fingers.
    pinch_dist: Option<f32>,
    /// Pan anchor (single-finger camera pan when not piloting).
    pan_anchor: Option<(f32, f32)>,
}

impl Default for TouchState {
    fn default() -> Self {
        Self::new()
    }
}

impl TouchState {
    pub fn new() -> Self {
        Self {
            move_stick: None,
            aim_stick: None,
            down: Vec::new(),
            tap_start: None,
            tap: None,
            fire_held: false,
            pinch_dist: None,
            pan_anchor: None,
        }
    }

    /// Hull drive vector from the move stick (throttle, steer), -1..1 each.
    pub fn drive(&self) -> (f32, f32) {
        match &self.move_stick {
            Some(s) => {
                let (dx, dy) = s.vec();
                // stick up (negative dy) = forward
                (-dy, dx)
            }
            None => (0.0, 0.0),
        }
    }

    /// Turret slew rate from the aim stick.
    pub fn turret(&self) -> f32 {
        match &self.aim_stick {
            Some(s) => {
                let (dx, _dy) = s.vec();
                dx
            }
            None => 0.0,
        }
    }

    pub fn fire(&self) -> bool {
        self.fire_held
    }

    /// A confirmed tap to be treated as a mouse click (design coords).
    pub fn consume_tap(&mut self) -> Option<(f32, f32)> {
        self.tap.take()
    }
}

fn in_rect(x: f32, y: f32, r: (f32, f32, f32, f32)) -> bool {
    x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3
}

/// Per-frame touch handling. `p` maps backing pixels -> design space.
pub fn update(app: &mut App, p: &Painter) {
    let piloting = app.player.is_some();
    let touches = touches();

    // Convert to design coords.
    let t: Vec<(u64, TouchPhase, f32, f32)> = touches
        .iter()
        .map(|e| (e.id, e.phase, (e.position.x - p.ox) / p.s, (e.position.y - p.oy) / p.s))
        .collect();

    for (id, phase, dx, dy) in t {
        let id = id as u64;
        match phase {
            TouchPhase::Started => {
                app.touch.down.push((id, (dx, dy)));
                app.touch.tap_start = Some((id, (dx, dy)));
                // A touch that begins on any HUD control (header buttons,
                // cards, the control deck) is UI interaction — never a
                // camera pan / stick.
                let on_ui = app.ui.hit(dx, dy).is_some();
                if piloting {
                    // button hit-tests first
                    let fire = fire_button();
                    if in_rect(dx, dy, fire) {
                        app.touch.fire_held = true;
                        continue;
                    }
                    let mut hit_skill = false;
                    for k in 0..5 {
                        if in_rect(dx, dy, skill_button(k)) {
                            app.player_skills[k] = true;
                            hit_skill = true;
                        }
                    }
                    if hit_skill {
                        continue;
                    }
                }
                // stick zones: left-bottom vs right-bottom of the battle view
                let in_left = dx < ARENA_X + 560.0 && dy > ARENA_Y + ARENA_H - 360.0;
                let in_right = dx > ARENA_X + ARENA_W - 560.0 && dy > ARENA_Y + ARENA_H - 360.0;
                if piloting && in_left && app.touch.move_stick.is_none() {
                    app.touch.move_stick = Some(Stick {
                        id,
                        base: (dx, dy),
                        pos: (dx, dy),
                    });
                } else if piloting && in_right && app.touch.aim_stick.is_none() {
                    app.touch.aim_stick = Some(Stick {
                        id,
                        base: (dx, dy),
                        pos: (dx, dy),
                    });
                } else if !piloting && !on_ui {
                    // free camera pan anchor (only for battlefield touches;
                    // engagement happens after the drag leaves tap radius)
                    app.touch.pan_anchor = Some((dx, dy));
                }
            }
            TouchPhase::Moved => {
                if let Some(s) = app.touch.move_stick.as_mut() {
                    if s.id == id {
                        s.pos = (dx, dy);
                    }
                }
                if let Some(s) = app.touch.aim_stick.as_mut() {
                    if s.id == id {
                        s.pos = (dx, dy);
                    }
                }
                for d in app.touch.down.iter_mut() {
                    if d.0 == id {
                        d.1 = (dx, dy);
                    }
                }
                // pinch zoom with exactly two fingers
                if app.touch.down.len() == 2 {
                    let (a, b) = (
                        app.touch.down[0].1,
                        app.touch.down[1].1,
                    );
                    let dist = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
                    if let Some(prev) = app.touch.pinch_dist {
                        let factor = dist / prev.max(1.0);
                        if app.camera.mode == CamMode::Free {
                            app.camera.free_zoom = (app.camera.free_zoom * factor).clamp(0.55, 3.4);
                        }
                    }
                    app.touch.pinch_dist = Some(dist);
                    app.touch.pan_anchor = None;
                } else if !piloting {
                    // single finger drag: pan the free camera — but only
                    // once the finger has clearly left the tap radius, so
                    // taps on HUD controls never jerk the camera.
                    if let Some((ax, ay)) = app.touch.pan_anchor {
                        let moved = ((dx - ax).powi(2) + (dy - ay).powi(2)).sqrt();
                        if moved > 18.0 {
                            if app.camera.mode != CamMode::Free {
                                app.camera.mode = CamMode::Free;
                            }
                            let scale = View::new(&app.camera, tanksim::Vec2::ZERO).scale;
                            app.camera.free_center.x =
                                (app.camera.free_center.x - (dx - ax) / scale).clamp(0.0, tanksim::WORLD_W);
                            app.camera.free_center.y =
                                (app.camera.free_center.y - (dy - ay) / scale).clamp(0.0, tanksim::WORLD_H);
                            app.touch.pan_anchor = Some((dx, dy));
                        }
                    }
                }
            }
            TouchPhase::Stationary => {}
            TouchPhase::Ended | TouchPhase::Cancelled => {
                app.touch.down.retain(|d| d.0 != id);
                if app.touch.move_stick.as_ref().map(|s| s.id) == Some(id) {
                    app.touch.move_stick = None;
                }
                if app.touch.aim_stick.as_ref().map(|s| s.id) == Some(id) {
                    app.touch.aim_stick = None;
                }
                if app.touch.fire_held {
                    // only release if the finger was the fire one; simplest:
                    // release when any finger lifts that started on the button.
                    let fire = fire_button();
                    if let Some((sid, (sx, sy))) = app.touch.tap_start {
                        if sid == id && in_rect(sx, sy, fire) {
                            app.touch.fire_held = false;
                        }
                    }
                }
                // Tap detection: quick release near the start, no drag.
                if let Some((sid, (sx, sy))) = app.touch.tap_start {
                    if sid == id {
                        let dist = ((dx - sx).powi(2) + (dy - sy).powi(2)).sqrt();
                        if dist < 16.0 && app.touch.down.is_empty() {
                            app.touch.tap = Some((dx, dy));
                        }
                    }
                    app.touch.tap_start = None;
                }
                if app.touch.down.is_empty() {
                    app.touch.pinch_dist = None;
                    app.touch.pan_anchor = None;
                    app.touch.fire_held = false;
                }
            }
        }
    }
}

/// Merge touch input into the player control (called from
/// `build_player_control`).
pub fn apply_drive(app: &App, throttle: &mut f32, steer: &mut f32, turret: &mut f32, fire: &mut bool) {
    let (t, s) = app.touch.drive();
    if t.abs() > 0.05 || s.abs() > 0.05 {
        *throttle = t;
        *steer = s;
    }
    let tur = app.touch.turret();
    if tur.abs() > 0.05 {
        *turret = tur;
    }
    if app.touch.fire() {
        *fire = true;
    }
}

// ---------------------------------------------------------------------------
// Drawing the on-screen controls.
// ---------------------------------------------------------------------------

fn stick_base_color() -> Color {
    Color::new(0.29, 0.44, 0.53, 0.4)
}

pub fn draw_controls(app: &App, p: &Painter) {
    if app.player.is_none() {
        return;
    }
    // move stick
    if let Some(s) = app.touch.move_stick.as_ref() {
        p.circle_lines(s.base.0, s.base.1, STICK_R, 2.0, stick_base_color());
        p.circle_lines(s.base.0, s.base.1, STICK_R * 0.55, 1.0, Color::new(0.29, 0.44, 0.53, 0.45));
        // knob, clamped to the ring
        let (dx, dy) = (s.pos.0 - s.base.0, s.pos.1 - s.base.1);
        let len = (dx * dx + dy * dy).sqrt();
        let k = if len > STICK_R { STICK_R / len } else { 1.0 };
        p.circle(
            s.base.0 + dx * k,
            s.base.1 + dy * k,
            30.0,
            Color::new(0.29, 0.44, 0.53, 0.55),
        );
        p.circle_lines(s.base.0 + dx * k, s.base.1 + dy * k, 30.0, 2.0, col(C_CYAN, 0.85));
    } else {
        // hint ring in the left thumb zone (bright enough to read over
        // grass/terrain, still clearly secondary to the live stick)
        let (hx, hy) = (ARENA_X + 150.0, ARENA_Y + ARENA_H - 130.0);
        p.circle_lines(hx, hy, 58.0, 1.6, col(C_CYAN, 0.4));
        p.circle_lines(hx, hy, 44.0, 1.0, col(C_CYAN, 0.22));
        p.text_center(&app.fonts.semi, "驱动", hx, hy - 6.0, 13.0, col(C_TEXT, 0.6));
        p.text_center(&app.fonts.mono, "MOVE", hx, hy + 10.0, 7.0, col(C_DIM, 0.7));
    }
    // aim stick hint / active
    if let Some(s) = app.touch.aim_stick.as_ref() {
        p.circle_lines(s.base.0, s.base.1, STICK_R, 2.0, stick_base_color());
        let (dx, dy) = (s.pos.0 - s.base.0, s.pos.1 - s.base.1);
        let len = (dx * dx + dy * dy).sqrt();
        let k = if len > STICK_R { STICK_R / len } else { 1.0 };
        p.circle(s.base.0 + dx * k, s.base.1 + dy * k, 26.0, Color::new(0.85, 0.6, 0.25, 0.5));
        p.circle_lines(s.base.0 + dx * k, s.base.1 + dy * k, 26.0, 2.0, col(C_ORANGE, 0.8));
    }
    // fire button
    {
        let (fx, fy, fw, fh) = fire_button();
        let held = app.touch.fire();
        p.round_rect(fx, fy, fw, fh, 0.5, if held {
            col(C_RED, 0.45)
        } else {
            Color::new(0.80, 0.55, 0.48, 0.5)
        });
        p.round_lines(fx, fy, fw, fh, 0.5, 2.0, if held { col(C_RED, 0.9) } else { col(C_RED, 0.6) });
        p.text_center(&app.fonts.semi, "开火", fx + fw * 0.5, fy + fh * 0.5 - 18.0, 17.0, col(C_TEXT, 0.95));
        p.text_center(&app.fonts.mono, "FIRE", fx + fw * 0.5, fy + fh * 0.5 + 4.0, 7.5, col(C_TEXT, 0.75));
    }
    // skill buttons with readiness + cooldown
    if let Some(pid) = app.player {
        let t = &app.world.tanks[pid];
        for k in 0..5 {
            let (x, y, w, h) = skill_button(k);
            let ready = t.skill_ready(k);
            let active = t.skill_t[k] > 0.0;
            let base = if active {
                col(C_GREEN, 0.30)
            } else if ready > 0.999 {
                Color::new(0.55, 0.62, 0.58, 0.72)
            } else {
                Color::new(0.90, 0.87, 0.80, 0.75)
            };
            p.round_rect(x, y, w, h, 0.4, base);
            p.round_lines(x, y, w, h, 0.4, 1.4, if ready > 0.999 || active {
                col(C_CYAN, 0.6)
            } else {
                col(C_BORDER, 0.7)
            });
            p.text_center(
                &app.fonts.semi,
                SKILL_LABELS[k],
                x + w * 0.5,
                y + h * 0.5 - 11.0,
                12.0,
                col(C_TEXT, if ready > 0.999 { 0.9 } else { 0.45 }),
            );
            // cooldown sweep bar
            p.rect(x + 4.0, y + h - 8.0, (w - 8.0) * ready, 3.0, col(C_CYAN, 0.55 * ready));
        }
        // exit-pilot hint
        p.text_center(
            &app.fonts.semi,
            "亲征中 · 再按亲征键可解除",
            ARENA_X + ARENA_W * 0.5,
            ARENA_Y + 24.0,
            11.0,
            col(C_RED, 0.8),
        );
        p.text_center(
            &app.fonts.mono,
            "PILOT MODE · TAP PILOT TO RELEASE",
            ARENA_X + ARENA_W * 0.5,
            ARENA_Y + 38.0,
            7.0,
            col(C_DIM, 0.75),
        );
    }
}
