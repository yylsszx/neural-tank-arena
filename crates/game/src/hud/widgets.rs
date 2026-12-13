//! Unified widget registry — the single source of truth for every
//! interactive element on screen.
//!
//! The v5 console drew its buttons from one geometry table and hit-tested
//! them from another, and the two drifted apart (x-offsets were stuffed
//! into the y slot of four buttons) leaving dead or phantom click zones.
//! Everything here is registered once per frame by the exact same code
//! path that draws it, so a visible control and its click zone can never
//! disagree again.
//!
//! Immediate-mode flow per frame:
//!   1. `frame_begin` clears the registry (input keeps using last frame's
//!      geometry — at most one frame stale, imperceptible).
//!   2. every drawing helper registers its rect + widget id while drawing.
//!   3. `frame_end` resolves the topmost hovered widget from fresh geometry.
//! Input handling between frames hit-tests the registry and dispatches one
//! `activate()` — mouse, touch and keyboard all funnel into the same call,
//! so parity between the three is guaranteed by construction.

use macroquad::prelude::*;
use tanksim::Vec2 as TVec;

use crate::i18n::Bi;
use crate::theme::*;
use crate::App;

/// Tooltip appears after the pointer rests this long on one control.
pub const TIP_DELAY: f32 = 0.45;

// ---- widget ids -----------------------------------------------------------
pub mod wid {
    // header cluster (right-aligned, always visible once deployed)
    pub const DEV: u16 = 1; // control deck toggle
    pub const PILOT: u16 = 2; // possess / release the focused tank
    pub const PAUSE: u16 = 3;
    pub const STEP: u16 = 4; // single simulation tick
    pub const SPEED: u16 = 5; // cycle 0.25x .. 4x
    pub const CAM: u16 = 6; // overview / follow / free
    pub const VISION: u16 = 7; // all-unit vision cones
    pub const SOUND: u16 = 8;
    pub const RESTART: u16 = 9; // new match

    // pause overlay
    pub const OV_RESUME: u16 = 14;
    pub const OV_RESTART: u16 = 15;
    pub const OV_DECK: u16 = 16;

    // telemetry cards in the side panel
    const CARD0: u16 = 20;
    pub fn card(i: usize) -> u16 {
        CARD0 + i as u16
    }
    pub fn card_of(w: u16) -> Option<usize> {
        (CARD0..CARD0 + 8).contains(&w).then(|| (w - CARD0) as usize)
    }

    // control deck: background swallow + tab pills
    pub const DECK_BG: u16 = 30;
    const TAB0: u16 = 31;
    pub fn tab(i: u8) -> u16 {
        TAB0 + i as u16
    }
    pub fn tab_of(w: u16) -> Option<u8> {
        (TAB0..TAB0 + 6).contains(&w).then(|| (w - TAB0) as u8)
    }

    // deck · SIM tab
    pub const DK_PAUSE: u16 = 40;
    pub const DK_STEP: u16 = 41;
    pub const DK_SLOWMO: u16 = 42;
    pub const DK_SPD0: u16 = 43;
    pub fn dk_speed(i: u8) -> u16 {
        DK_SPD0 + i as u16
    }

    // deck · VIEW tab
    pub const DK_VISION: u16 = 50;
    pub const DK_OBS: u16 = 51;
    pub const DK_GRID: u16 = 52;
    pub const DK_FPS: u16 = 53;
    pub const DK_QUAL0: u16 = 54;
    pub fn dk_qual(i: u8) -> u16 {
        DK_QUAL0 + i as u16
    }

    // deck · UNITS tab
    pub const DK_SPAWN: u16 = 60;
    pub const DK_REVIVE: u16 = 61;
    pub const DK_DRIVE: u16 = 62; // easy / classic human drive mode

    // deck · TUNE tab
    pub const DK_TUNE_RESET: u16 = 63;
    const SLIDER0: u16 = 300;
    pub fn slider(i: u8) -> u16 {
        SLIDER0 + i as u16
    }
    pub fn slider_of(w: u16) -> Option<u8> {
        (SLIDER0..SLIDER0 + 10).contains(&w).then(|| (w - SLIDER0) as u8)
    }

    // deck · EVOLVE tab
    pub const DK_EVO_ON: u16 = 70;
    pub const DK_EVO_SAVE: u16 = 71;
    pub const DK_EVO_RESET: u16 = 72;

    // deck · WARDEN tab
    pub const DK_W_ON: u16 = 80;
    pub const DK_W_RELOAD: u16 = 81;
    pub const DK_W_EMBED: u16 = 82;
    pub const DK_W_PICK: u16 = 83;
    pub const DK_W_HEAT0: u16 = 84;
    pub fn dk_heat(i: u8) -> u16 {
        DK_W_HEAT0 + i as u16
    }
    // model-link presets: official cloud / jsDelivr / GitHub raw / custom
    // URL (opens the safe DOM dialog) / local file
    pub const DK_W_P_OFFICIAL: u16 = 92;
    pub const DK_W_P_JSDELIVR: u16 = 93;
    pub const DK_W_P_GITHUB: u16 = 94;
    pub const DK_W_P_CUSTOM: u16 = 95;
    pub const DK_W_P_FILE: u16 = 96;

    // deck chrome
    pub const DK_CLOSE: u16 = 90;

    // ladder page (v8)
    pub const LAD_RESET: u16 = 110;
    pub const LAD_CLOSE: u16 = 111;

    // deck · EVO tab fleet-pack link (v9): official 8-brain cloud copy /
    // jsDelivr / GitHub raw / local file — whole-league hot-swap
    pub const DK_F_P_OFFICIAL: u16 = 112;
    pub const DK_F_P_JSDELIVR: u16 = 113;
    pub const DK_F_P_GITHUB: u16 = 114;
    pub const DK_F_PICK: u16 = 115;

    // deck · UNITS tab drivers (v8)
    pub const DK_DRV_ALL: u16 = 97;
    pub const DK_DRV_FOCUS: u16 = 98;
}

const MAX_PRESS: usize = 320; // covers SLIDER9 + 1

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

/// Per-frame interactive-element registry + hover/press animation state.
pub struct Ui {
    widgets: Vec<(u16, Rect)>,
    /// Topmost widget under the pointer (resolved at frame end).
    hover: Option<u16>,
    /// Seconds the same widget has been hovered (drives tooltips).
    hover_t: f32,
    /// Pointer position in design space.
    ptr: (f32, f32),
    /// Click-pulse brightness per widget id, decaying after each press.
    press: [f32; MAX_PRESS],
    dt: f32,
}

impl Default for Ui {
    fn default() -> Self {
        Self::new()
    }
}

impl Ui {
    pub fn new() -> Self {
        Self {
            widgets: Vec::with_capacity(80),
            hover: None,
            hover_t: 0.0,
            ptr: (-9999.0, -9999.0),
            press: [0.0; MAX_PRESS],
            dt: 0.0,
        }
    }

    /// Clear the registry and advance the press animations. Called first in
    /// `hud::draw`.
    pub fn frame_begin(&mut self, p: &Painter, dt: f32) {
        self.widgets.clear();
        self.dt = dt;
        for v in self.press.iter_mut() {
            if *v > 0.0 {
                *v = (*v - dt * 5.0).max(0.0);
            }
        }
        let (mx, my) = mouse_position();
        self.ptr = ((mx - p.ox) / p.s, (my - p.oy) / p.s);
    }

    /// Register a drawn control: the ONLY place geometry enters the system.
    #[inline]
    pub fn reg(&mut self, id: u16, r: Rect) {
        debug_assert!((id as usize) < MAX_PRESS, "widget id beyond press table");
        self.widgets.push((id, r));
    }

    /// Resolve the topmost hovered widget from the freshly drawn registry.
    pub fn frame_end(&mut self) {
        #[cfg(feature = "nta-debug-pointer")]
        if let Some(h) = self.hover {
            println!("[nta-ui] ptr=({:.1},{:.1}) hover={} hover_t={:.2}", self.ptr.0, self.ptr.1, h, self.hover_t);
        }
        let top = self.topmost(self.ptr.0, self.ptr.1);
        if top != self.hover {
            self.hover = top;
            self.hover_t = 0.0;
        } else if top.is_some() {
            self.hover_t = (self.hover_t + self.dt).min(9.0);
        }
    }

    /// Topmost widget containing a point (drawn last wins, so overlays sit
    /// above the HUD beneath them).
    fn topmost(&self, x: f32, y: f32) -> Option<u16> {
        self.widgets
            .iter()
            .rev()
            .find(|(_, r)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
            .map(|(w, _)| *w)
    }

    /// Hit-test a pointer press (mouse or confirmed touch tap).
    pub fn hit(&self, x: f32, y: f32) -> Option<u16> {
        self.topmost(x, y)
    }

    #[inline]
    pub fn hovered(&self, id: u16) -> bool {
        self.hover == Some(id)
    }

    #[inline]
    pub fn hover_t(&self) -> f32 {
        self.hover_t
    }

    #[inline]
    pub fn hover_id(&self) -> Option<u16> {
        self.hover
    }

    #[inline]
    pub fn press_of(&self, id: u16) -> f32 {
        self.press[id as usize]
    }

    /// Flash a control after its action fired (visual press feedback).
    #[inline]
    pub fn pulse(&mut self, id: u16) {
        self.press[id as usize] = 1.0;
    }

    #[inline]
    pub fn rect_of(&self, id: u16) -> Option<Rect> {
        self.widgets
            .iter()
            .rev()
            .find(|(w, _)| *w == id)
            .map(|(_, r)| *r)
    }
}

// ---------------------------------------------------------------------------
// Shared control chrome — classical paper buttons with 黛青 hover discipline
// ---------------------------------------------------------------------------

/// Button corner-radius (fraction of half the min side) and height.
pub const BTN_R: f32 = 0.26;
pub const BTN_H: f32 = 40.0;

/// Base chrome for a clickable control: paper ground, ink hairline, hover
/// wash and press flash — one look for the whole HUD.
pub fn btn_bg(app: &App, p: &Painter, id: u16, r: Rect, active: bool) {
    let hov = app.ui.hovered(id);
    let press = app.ui.press_of(id);
    let bg = if active {
        col(C_BTN_ACTIVE, 0.98)
    } else if hov {
        col(C_BTN_HOVER, 0.99)
    } else {
        col(C_BTN_BG, 0.96)
    };
    p.round_rect(r.x, r.y, r.w, r.h, BTN_R, bg);
    if hov {
        p.round_lines(r.x, r.y, r.w, r.h, BTN_R, 1.6, col(C_CYAN, 0.7));
        p.round_lines(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, BTN_R, 1.0, col(C_CYAN, 0.16));
    } else {
        p.round_lines(
            r.x,
            r.y,
            r.w,
            r.h,
            BTN_R,
            1.0,
            if active { col(C_CYAN, 0.75) } else { col(C_BORDER, 0.95) },
        );
    }
    // top catch-light — a thin paper sheen
    p.line(
        r.x + 4.0,
        r.y + 1.2,
        r.x + r.w - 4.0,
        r.y + 1.2,
        1.0,
        Color::new(1.0, 1.0, 1.0, if hov { 0.5 } else { 0.28 }),
    );
    if press > 0.0 {
        p.round_rect(r.x, r.y, r.w, r.h, BTN_R, Color::new(0.29, 0.44, 0.53, 0.20 * press));
    }
}

/// Deck row button — bilingual two-line chrome (CN lead, EN caption),
/// registers itself for hit-testing.
pub fn row_btn(app: &mut App, p: &Painter, id: u16, r: Rect, label: &Bi, active: bool) {
    app.ui.reg(id, r);
    let hov = app.ui.hovered(id);
    let press = app.ui.press_of(id);
    let bg = if active {
        col(C_BTN_ACTIVE, 0.98)
    } else if hov {
        col(C_BTN_HOVER, 0.99)
    } else {
        col(0xEDE7D9, 0.97)
    };
    p.round_rect(r.x, r.y, r.w, r.h, 0.22, bg);
    p.round_lines(
        r.x,
        r.y,
        r.w,
        r.h,
        0.22,
        1.1,
        if active {
            col(C_CYAN, 0.75)
        } else if hov {
            col(C_CYAN, 0.6)
        } else {
            col(C_BORDER, 1.0)
        },
    );
    if press > 0.0 {
        p.round_rect(r.x, r.y, r.w, r.h, 0.22, Color::new(0.29, 0.44, 0.53, 0.20 * press));
    }
    // CN at centre, EN as the small caption beneath
    let cn_y = r.y + r.h * 0.5 - 16.0;
    let en_y = cn_y + 17.0;
    p.text_center(
        &app.fonts.semi,
        label.cn,
        r.x + r.w * 0.5,
        cn_y,
        14.5,
        col(C_TEXT, if active { 0.98 } else { 0.9 }),
    );
    p.text_center(
        &app.fonts.mono,
        label.en,
        r.x + r.w * 0.5,
        en_y,
        8.5,
        col(C_DIM, 0.95),
    );
}

/// Compact single-line deck button (for pure-numeral chips like speed steps).
pub fn chip_btn(app: &mut App, p: &Painter, id: u16, r: Rect, label: &str, active: bool, size: f32) {
    app.ui.reg(id, r);
    let hov = app.ui.hovered(id);
    let press = app.ui.press_of(id);
    let bg = if active {
        col(C_BTN_ACTIVE, 0.98)
    } else if hov {
        col(C_BTN_HOVER, 0.99)
    } else {
        col(0xEDE7D9, 0.97)
    };
    p.round_rect(r.x, r.y, r.w, r.h, 0.22, bg);
    p.round_lines(
        r.x,
        r.y,
        r.w,
        r.h,
        0.22,
        1.1,
        if active {
            col(C_CYAN, 0.75)
        } else if hov {
            col(C_CYAN, 0.6)
        } else {
            col(C_BORDER, 1.0)
        },
    );
    if press > 0.0 {
        p.round_rect(r.x, r.y, r.w, r.h, 0.22, Color::new(0.29, 0.44, 0.53, 0.20 * press));
    }
    p.text_center(
        &app.fonts.mono,
        label,
        r.x + r.w * 0.5,
        r.y + r.h * 0.5 - size * 0.62,
        size,
        col(C_TEXT, if active { 0.98 } else { 0.88 }),
    );
}

/// Bilingual two-line chip: CN lead + EN caption (quality tiers etc.).
pub fn chip_btn_bi(app: &mut App, p: &Painter, id: u16, r: Rect, cn: &str, en: &str, active: bool) {
    app.ui.reg(id, r);
    let hov = app.ui.hovered(id);
    let press = app.ui.press_of(id);
    let bg = if active {
        col(C_BTN_ACTIVE, 0.98)
    } else if hov {
        col(C_BTN_HOVER, 0.99)
    } else {
        col(0xEDE7D9, 0.97)
    };
    p.round_rect(r.x, r.y, r.w, r.h, 0.22, bg);
    p.round_lines(
        r.x,
        r.y,
        r.w,
        r.h,
        0.22,
        1.1,
        if active {
            col(C_CYAN, 0.75)
        } else if hov {
            col(C_CYAN, 0.6)
        } else {
            col(C_BORDER, 1.0)
        },
    );
    if press > 0.0 {
        p.round_rect(r.x, r.y, r.w, r.h, 0.22, Color::new(0.29, 0.44, 0.53, 0.20 * press));
    }
    p.text_center(
        &app.fonts.semi,
        cn,
        r.x + r.w * 0.5,
        r.y + r.h * 0.5 - 15.0,
        14.0,
        col(C_TEXT, if active { 0.98 } else { 0.88 }),
    );
    p.text_center(
        &app.fonts.mono,
        en,
        r.x + r.w * 0.5,
        r.y + r.h * 0.5 + 3.5,
        8.5,
        col(C_DIM, if active { 0.98 } else { 0.92 }),
    );
}

/// Toggle row with a glowing checkbox. Registers the whole row.
/// Label is bilingual: CN lead + EN caption inline.
/// Same chrome as row_btn but with runtime-built labels (driver states are
/// formatted at draw time, so they cannot live in the static Bi table).
pub fn row_btn_dyn(app: &mut App, p: &Painter, id: u16, r: Rect, cn: &str, en: &str, active: bool) {
    app.ui.reg(id, r);
    let hov = app.ui.hovered(id);
    let press = app.ui.press_of(id);
    let bg = if active {
        col(C_BTN_ACTIVE, 0.98)
    } else if hov {
        col(C_BTN_HOVER, 0.99)
    } else {
        col(0xEDE7D9, 0.97)
    };
    p.round_rect(r.x, r.y, r.w, r.h, 0.22, bg);
    p.round_lines(
        r.x,
        r.y,
        r.w,
        r.h,
        0.22,
        1.1,
        if active {
            col(C_CYAN, 0.75)
        } else if hov {
            col(C_CYAN, 0.6)
        } else {
            col(C_BORDER, 1.0)
        },
    );
    if press > 0.0 {
        p.round_rect(r.x, r.y, r.w, r.h, 0.22, Color::new(0.29, 0.44, 0.53, 0.20 * press));
    }
    // CN at centre, EN as the small caption beneath
    let cn_y = r.y + r.h * 0.5 - 16.0;
    let en_y = cn_y + 17.0;
    p.text_center(&app.fonts.semi, cn, r.x + r.w * 0.5, cn_y, 13.5, col(C_TEXT, 0.96));
    p.text_center(&app.fonts.mono, en, r.x + r.w * 0.5, en_y, 7.0, col(C_DIM, 0.95));
}

pub fn toggle_row(app: &mut App, p: &Painter, id: u16, x: f32, y: f32, w: f32, on: bool, label: &Bi) {
    app.ui.reg(id, Rect::new(x, y, w, 34.0));
    let hov = app.ui.hovered(id);
    let press = app.ui.press_of(id);
    let c = if on { col(C_GREEN, 0.95) } else { col(C_DIM, 0.9) };
    // checkbox — a classical open square that fills when on
    p.rect_lines(x, y + 6.0, 18.0, 18.0, 1.3, if hov { col(C_CYAN, 0.8) } else { c });
    if on {
        p.rect(x + 4.5, y + 10.5, 9.0, 9.0, col(C_GREEN, 0.92));
    }
    p.text(
        &app.fonts.semi,
        label.cn,
        x + 30.0,
        y + 6.0,
        14.5,
        col(C_TEXT, if on { 0.95 } else { 0.75 }),
    );
    let cn_w = p.text_w(&app.fonts.semi, label.cn, 14.5);
    p.text(
        &app.fonts.mono,
        label.en,
        x + 30.0 + cn_w + 8.0,
        y + 11.0,
        8.5,
        col(C_DIM, 0.95),
    );
    if press > 0.0 {
        p.rect_lines(x, y + 6.0, 18.0, 18.0, 1.7, Color::new(0.29, 0.44, 0.53, 0.6 * press));
    }
    if hov {
        p.line(x + 30.0, y + 29.0, x + 30.0 + 150.0, y + 29.0, 1.0, col(C_CYAN, 0.28));
    }
}

// ---------------------------------------------------------------------------
// Vector icons (kept tiny: every glyph is <= 8 primitives)
// ---------------------------------------------------------------------------

pub fn icon_pause(p: &Painter, cx: f32, cy: f32, s: f32, c: Color) {
    p.rect(cx - s * 0.26, cy - s * 0.5, s * 0.2, s, c);
    p.rect(cx + s * 0.06, cy - s * 0.5, s * 0.2, s, c);
}

pub fn icon_play(p: &Painter, cx: f32, cy: f32, s: f32, c: Color) {
    p.tri(
        TVec::new(cx - s * 0.34, cy - s * 0.5),
        TVec::new(cx + s * 0.5, cy),
        TVec::new(cx - s * 0.34, cy + s * 0.5),
        c,
    );
}

/// Frame-step: pause bar + play head.
pub fn icon_step(p: &Painter, cx: f32, cy: f32, s: f32, c: Color) {
    p.rect(cx - s * 0.55, cy - s * 0.5, s * 0.18, s, c);
    p.tri(
        TVec::new(cx - s * 0.22, cy - s * 0.5),
        TVec::new(cx + s * 0.55, cy),
        TVec::new(cx - s * 0.22, cy + s * 0.5),
        c,
    );
}

/// Terminal chevron for the control-deck toggle.
pub fn icon_terminal(p: &Painter, cx: f32, cy: f32, s: f32, c: Color) {
    p.line(cx - s * 0.5, cy - s * 0.35, cx - s * 0.1, cy, 1.4, c);
    p.line(cx - s * 0.5, cy + s * 0.35, cx - s * 0.1, cy, 1.4, c);
    p.line(cx - s * 0.05, cy + s * 0.4, cx + s * 0.5, cy + s * 0.4, 1.4, c);
}

/// Camera body + lens.
pub fn icon_cam(p: &Painter, cx: f32, cy: f32, s: f32, c: Color) {
    p.round_rect(cx - s * 0.52, cy - s * 0.34, s * 1.04, s * 0.72, 0.25, Color::new(c.r, c.g, c.b, 0.22));
    p.round_lines(cx - s * 0.52, cy - s * 0.34, s * 1.04, s * 0.72, 0.25, 1.2, c);
    p.circle_lines(cx, cy, s * 0.2, 1.2, c);
    p.rect(cx - s * 0.12, cy - s * 0.48, s * 0.24, s * 0.16, c);
}

/// Vision glyph: eye outline + pupil.
pub fn icon_eye(p: &Painter, cx: f32, cy: f32, s: f32, c: Color) {
    let steps = 7;
    for k in 0..steps {
        let a0 = std::f32::consts::PI * 0.15 + k as f32 / steps as f32 * std::f32::consts::PI * 0.7;
        let a1 = std::f32::consts::PI * 0.15 + (k + 1) as f32 / steps as f32 * std::f32::consts::PI * 0.7;
        p.line(cx + a0.cos() * s * 0.5, cy - a0.sin() * s * 0.34, cx + a1.cos() * s * 0.5, cy - a1.sin() * s * 0.34, 1.3, c);
        p.line(cx + (-a0).cos() * s * 0.5, cy + a0.sin() * s * 0.34, cx + (-a1).cos() * s * 0.5, cy + a1.sin() * s * 0.34, 1.3, c);
    }
    p.circle(cx, cy, s * 0.14, c);
}

pub fn icon_speaker(p: &Painter, cx: f32, cy: f32, s: f32, on: bool) {
    let c = if on { col(C_CYAN, 0.95) } else { col(C_DIMMER, 0.95) };
    p.tri(
        TVec::new(cx - s * 0.5, cy - s * 0.2),
        TVec::new(cx - s * 0.18, cy - s * 0.2),
        TVec::new(cx - s * 0.18, cy + s * 0.28),
        c,
    );
    p.rect(cx - s * 0.56, cy - s * 0.2, s * 0.14, s * 0.48, c);
    p.line(cx - s * 0.08, cy + s * 0.04, cx + s * 0.12, cy - s * 0.2, 1.2, c);
    p.line(cx - s * 0.08, cy + s * 0.04, cx + s * 0.12, cy + s * 0.28, 1.2, c);
    if on {
        p.line(cx + s * 0.22, cy + s * 0.04, cx + s * 0.42, cy - s * 0.2, 1.2, c);
        p.line(cx + s * 0.22, cy + s * 0.04, cx + s * 0.42, cy + s * 0.28, 1.2, c);
    } else {
        p.line(cx - s * 0.55, cy - s * 0.38, cx + s * 0.5, cy + s * 0.42, 1.4, col(C_RED, 0.85));
    }
}

pub fn icon_restart(p: &Painter, cx: f32, cy: f32, s: f32, c: Color) {
    for k in 0..5 {
        let a0 = -1.9 + k as f32 * 0.62;
        let a1 = a0 + 0.38;
        p.line(
            cx + a0.cos() * s * 0.5,
            cy + a0.sin() * s * 0.5,
            cx + a1.cos() * s * 0.5,
            cy + a1.sin() * s * 0.5,
            1.6,
            c,
        );
    }
    p.tri(
        TVec::new(cx + s * 0.5, cy - s * 0.24),
        TVec::new(cx + s * 0.5, cy + s * 0.34),
        TVec::new(cx + s * 0.04, cy + s * 0.05),
        c,
    );
}

// ---------------------------------------------------------------------------
// Panel chrome
// ---------------------------------------------------------------------------

/// The control-deck backdrop: paper plate with a 黛青 top hairline and
/// ink-wash drop shadow edge.
pub fn deck_plate(p: &Painter, x: f32, y: f32, w: f32, h: f32) {
    // soft ink shadow under the plate (drawn as a slightly offset paper-dark wash)
    p.round_rect(x + 2.5, y + 3.0, w, h, 0.05, Color::new(0.62, 0.57, 0.47, 0.25));
    p.round_rect(x, y, w, h, 0.05, col(C_DECK_BG, 0.97));
    p.round_lines(x, y, w, h, 0.05, 1.4, col(C_BORDER, 1.0));
    p.line(x + 16.0, y, x + w - 16.0, y, 1.6, col(C_CYAN, 0.55));
}
