//! The control deck — the v6 replacement for the old developer console.
//!
//! The v5 console stacked every block in one ~700px column that buried the
//! battle, and four of its buttons (STEP / REVIVE / SAVE BRAINS / USE
//! EMBEDDED) had hit zones nowhere near where they were drawn, because the
//! geometry table reused the `y` slot to smuggle x-offsets. The deck is:
//!
//! * **Tabbed** — SIM / VIEW / UNITS / TUNE / EVO / WARDEN, one compact
//!   page at a time so the battle stays visible behind it.
//! * **Registered** — every control is drawn through the widget registry,
//!   so what you see is exactly what you can click.
//! * **Geometry-pure** — all layout lives in `const`/pure functions; the
//!   drag handler and the renderer consume the same numbers.

use macroquad::prelude::*;

use crate::theme::*;
use crate::App;
use crate::dev::{Quality, SLIDERS};

use super::widgets::*;

pub const DECK_W: f32 = 340.0;
pub const DECK_X: f32 = ARENA_X + ARENA_W - DECK_W - 14.0;
pub const DECK_Y: f32 = ARENA_Y + 14.0;
pub const PAD: f32 = 10.0;
/// Tab strip height (8px inset + 26px pills).
const TAB_H: f32 = 34.0;

pub const TABS: [&str; 6] = ["SIM", "VIEW", "UNITS", "TUNE", "EVO", "WARD"];
pub const SPEEDS: [f32; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];

/// Height of one tab's content block.
pub fn content_h(tab: u8) -> f32 {
    [118.0, 166.0, 62.0, 278.0, 112.0, 178.0][tab as usize % 6]
}

/// Full deck panel height for the active tab.
pub fn panel_h(tab: u8) -> f32 {
    TAB_H + 6.0 + content_h(tab) + 22.0
}

/// Y of the first content row inside the deck.
pub fn content_y() -> f32 {
    DECK_Y + TAB_H + 6.0
}

/// Slider row geometry: (full row rect, track x, track w) — shared by the
/// renderer, the click setter and the drag handler.
pub fn slider_geom(i: u8) -> (Rect, f32, f32) {
    let y = content_y() + i as f32 * 24.0;
    let r = Rect::new(DECK_X + PAD, y, DECK_W - PAD * 2.0, 24.0);
    let tx = DECK_X + PAD + 92.0 + 8.0;
    let tw = DECK_W - PAD * 2.0 - 92.0 - 44.0 - 12.0;
    (r, tx, tw)
}

/// Set slider `i` from a pointer x (clamped onto its track).
pub fn set_slider_from_x(app: &mut App, i: u8, bx: f32) {
    let (_, tx, tw) = slider_geom(i);
    let f = ((bx - tx) / tw).clamp(0.0, 1.0);
    if let Some(t) = SLIDERS.get(i as usize) {
        let (lo, hi) = t.range();
        t.set(&mut app.world.tuning, lo + f * (hi - lo));
    }
}

/// Held-button slider dragging (runs every frame while a slider is held).
pub fn drag(app: &mut App) {
    let Some(idx) = app.dev.sel_slider else {
        return;
    };
    if !is_mouse_button_down(MouseButton::Left) {
        app.dev.sel_slider = None;
        return;
    }
    let p = Painter::new();
    let (mx, _) = mouse_position();
    set_slider_from_x(app, idx, (mx - p.ox) / p.s);
}

fn smooth(t: f32) -> f32 {
    t.clamp(0.0, 1.0) * t.clamp(0.0, 1.0) * (3.0 - 2.0 * t.clamp(0.0, 1.0))
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

pub fn draw(app: &mut App, p: &Painter) {
    if app.dev.open_t < 0.03 {
        return;
    }
    let e = smooth(app.dev.open_t);
    let x = DECK_X + (1.0 - e) * 36.0;
    let y = DECK_Y;
    let h = panel_h(app.dev.tab);
    let r = Rect::new(x, y, DECK_W, h);

    // plate + background swallow (clicks on the plate never leak through)
    app.ui.reg(wid::DECK_BG, r);
    deck_plate(p, x, y, DECK_W, h);

    // ---- tab strip -------------------------------------------------------
    let ty = y + 8.0;
    let mut tx = x + PAD;
    for (i, label) in TABS.iter().enumerate() {
        let tr = Rect::new(tx, ty, 45.0, 26.0);
        let active = app.dev.tab == i as u8;
        app.ui.reg(wid::tab(i as u8), tr);
        let hov = app.ui.hovered(wid::tab(i as u8));
        let bg = if active {
            col(C_BTN_ACTIVE, 0.98)
        } else if hov {
            col(C_BTN_HOVER, 0.95)
        } else {
            col(0x0A1019, 0.9)
        };
        p.round_rect(tr.x, tr.y, tr.w, tr.h, 0.2, bg);
        p.round_lines(
            tr.x,
            tr.y,
            tr.w,
            tr.h,
            0.2,
            1.0,
            if active { col(C_CYAN, 0.6) } else if hov { col(C_CYAN, 0.35) } else { col(C_BORDER, 0.9) },
        );
        p.text_center(
            &app.fonts.mono,
            label,
            tr.x + tr.w * 0.5,
            tr.y + tr.h * 0.5 - 5.5,
            9.5,
            if active { col(C_CYAN, 0.98) } else { col(C_TEXT, 0.82) },
        );
        // active tab underline
        if active {
            p.line(tr.x + 8.0, tr.y + tr.h - 2.0, tr.x + tr.w - 8.0, tr.y + tr.h - 2.0, 2.0, col(C_CYAN, 0.8));
        }
        tx += 45.0 + 4.0;
    }
    // close button
    let cr = Rect::new(x + DECK_W - PAD - 26.0, ty, 26.0, 26.0);
    app.ui.reg(wid::DK_CLOSE, cr);
    btn_bg(app, p, wid::DK_CLOSE, cr, false);
    let ccx = cr.x + cr.w * 0.5;
    let ccy = cr.y + cr.h * 0.5;
    p.line(ccx - 5.0, ccy - 5.0, ccx + 5.0, ccy + 5.0, 1.6, col(C_TEXT, 0.8));
    p.line(ccx + 5.0, ccy - 5.0, ccx - 5.0, ccy + 5.0, 1.6, col(C_TEXT, 0.8));
    // divider under the tabs
    p.line(x + PAD, y + TAB_H - 2.0, x + DECK_W - PAD, y + TAB_H - 2.0, 1.0, col(C_BORDER, 0.7));

    match app.dev.tab {
        0 => draw_sim(app, p, x),
        1 => draw_view(app, p, x),
        2 => draw_units(app, p, x),
        3 => draw_tune(app, p, x),
        4 => draw_evo(app, p, x),
        _ => draw_warden(app, p, x),
    }

    // footer hint
    p.text(
        &app.fonts.mono,
        "` / TAB close · G spawn at cursor · K kill focus",
        x + PAD,
        y + h - 15.0,
        8.0,
        col(C_DIMMER, 0.95),
    );
}

fn row_y(i: u8) -> f32 {
    content_y() + i as f32 * 26.0
}

// ---- SIM tab --------------------------------------------------------------

fn draw_sim(app: &mut App, p: &Painter, x: f32) {
    let cy = content_y();
    let inner = DECK_W - PAD * 2.0; // 320
    let half = (inner - 6.0) * 0.5; // 157
    row_btn(app, p, wid::DK_PAUSE, Rect::new(x + PAD, cy, half, 30.0), if app.paused { "RESUME" } else { "PAUSE" }, app.paused);
    row_btn(app, p, wid::DK_STEP, Rect::new(x + PAD + half + 6.0, cy, half, 30.0), "STEP >", false);
    // speed row
    let mut sx = x + PAD;
    for (i, v) in SPEEDS.iter().enumerate() {
        let r = Rect::new(sx, cy + 34.0, 56.0, 30.0);
        row_btn(app, p, wid::dk_speed(i as u8), r, &format!("{}x", v), (app.speed - v).abs() < 1e-3);
        sx += 62.0;
    }
    // slow motion toggle
    toggle_row(app, p, wid::DK_SLOWMO, x + PAD, cy + 70.0, inner, app.dev.slowmo, "kill-cam slow motion");
    // status readout
    let tier = ["HIGH", "BALANCED", "LITE"][app.dev.resolved as usize % 3];
    p.text(
        &app.fonts.mono,
        &format!(
            "{:.0} FPS · FX {} · EVO {}/F",
            app.fps,
            tier,
            crate::evo_budget(app)
        ),
        x + PAD,
        cy + 98.0,
        9.0,
        col(C_TEXT, 0.8),
    );
    let f = (app.fps / 60.0).clamp(0.0, 1.0);
    p.rect(x + PAD, cy + 108.0, inner, 4.0, Color::new(0.0, 0.0, 0.0, 0.6));
    let (rc, gc, bc) = if f > 0.9 {
        (0.42f32, 1.0f32, 0.66f32)
    } else if f > 0.6 {
        (1.0, 0.81, 0.26)
    } else {
        (1.0, 0.36, 0.44)
    };
    p.rect(x + PAD, cy + 108.0, inner * f, 4.0, Color::new(rc, gc, bc, 0.85));
}

// ---- VIEW tab -------------------------------------------------------------

fn draw_view(app: &mut App, p: &Painter, x: f32) {
    let inner = DECK_W - PAD * 2.0;
    toggle_row(app, p, wid::DK_VISION, x + PAD, row_y(0), inner, app.dev.show_all_vision, "vision cones (all units)");
    toggle_row(app, p, wid::DK_OBS, x + PAD, row_y(1), inner, app.dev.show_observations, "focus observation vector");
    toggle_row(app, p, wid::DK_GRID, x + PAD, row_y(2), inner, app.dev.show_grid, "tactical grid overlay");
    toggle_row(app, p, wid::DK_FPS, x + PAD, row_y(3), inner, app.dev.show_fps, "fps + load meter");
    // FX quality tier
    let qy = row_y(3) + 30.0;
    p.text(&app.fonts.mono, "FX QUALITY", x + PAD, qy + 2.0, 8.5, col(C_DIM, 0.85));
    let mut qx = x + PAD + 78.0;
    for (i, q) in [Quality::Auto, Quality::High, Quality::Balanced, Quality::Lite].iter().enumerate() {
        let r = Rect::new(qx, qy, 54.0, 26.0);
        row_btn(app, p, wid::dk_qual(i as u8), r, q.label(), app.dev.quality == *q);
        qx += 58.0;
    }
    // resolved status
    let sy = qy + 32.0;
    let tier = ["HIGH", "BALANCED", "LITE"][app.dev.resolved as usize % 3];
    let parts = app.fx.particle_count();
    p.text(
        &app.fonts.mono,
        &format!("ACTIVE {} · PART {}/{}", tier, parts, app.fx.cap),
        x + PAD,
        sy,
        9.0,
        col(C_TEXT, 0.8),
    );
}

// ---- UNITS tab ------------------------------------------------------------

fn draw_units(app: &mut App, p: &Painter, x: f32) {
    let cy = content_y();
    let inner = DECK_W - PAD * 2.0;
    let half = (inner - 6.0) * 0.5;
    row_btn(app, p, wid::DK_SPAWN, Rect::new(x + PAD, cy, half, 30.0), "SPAWN AT CURSOR", false);
    row_btn(app, p, wid::DK_REVIVE, Rect::new(x + PAD + half + 6.0, cy, half, 30.0), "REVIVE ALL", false);
    p.text(
        &app.fonts.mono,
        &format!(
            "FIELD {} / 10 UNITS · WARDEN {}",
            app.world.tanks.len(),
            if app.world.tuning.warden_enabled { "ON" } else { "OFF" }
        ),
        x + PAD,
        cy + 40.0,
        9.0,
        col(C_TEXT, 0.8),
    );
}

// ---- TUNE tab -------------------------------------------------------------

fn draw_tune(app: &mut App, p: &Painter, x: f32) {
    for i in 0..SLIDERS.len() {
        let id = wid::slider(i as u8);
        let (r, tx, tw) = slider_geom(i as u8);
        app.ui.reg(id, r);
        let t = SLIDERS[i];
        let (lo, hi) = t.range();
        let v = t.get(&app.world.tuning).clamp(lo, hi);
        let f = (v - lo) / (hi - lo);
        let hov = app.ui.hovered(id);
        if hov {
            p.round_rect(r.x, r.y, r.w, r.h, 0.18, col(C_CYAN, 0.05));
        }
        p.text(&app.fonts.mono, t.label(), r.x, r.y + 4.0, 9.0, col(C_TEXT, 0.8));
        // track
        p.rect(tx, r.y + 9.0, tw, 4.0, Color::new(0.0, 0.0, 0.0, 0.6));
        p.rect(tx, r.y + 9.0, tw * f, 4.0, col(C_ORANGE, 0.9));
        // knob (+ halo while hovered/dragged)
        let knob = if app.dev.sel_slider == Some(i as u8) || hov { 3.6 } else { 2.6 };
        if hov || app.dev.sel_slider == Some(i as u8) {
            p.circle(tx + tw * f, r.y + 11.0, knob + 3.0, col(C_CYAN, 0.14));
        }
        p.circle(tx + tw * f, r.y + 11.0, knob, col(C_TEXT, 0.95));
        p.text_right(
            &app.fonts.mono,
            &format!("{:>4.1}", v),
            x + DECK_W - PAD,
            r.y + 4.0,
            9.0,
            col(C_TEXT, 0.9),
        );
    }
    let ry = content_y() + SLIDERS.len() as f32 * 24.0 + 6.0;
    row_btn(app, p, wid::DK_TUNE_RESET, Rect::new(x + PAD, ry, 150.0, 30.0), "RESET DEFAULTS", false);
    p.text_right(
        &app.fonts.mono,
        "live · no restart needed",
        x + DECK_W - PAD,
        ry + 10.0,
        8.0,
        col(C_DIMMER, 0.9),
    );
}

// ---- EVO tab --------------------------------------------------------------

fn draw_evo(app: &mut App, p: &Painter, x: f32) {
    let cy = content_y();
    let inner = DECK_W - PAD * 2.0;
    let half = (inner - 6.0) * 0.5;
    row_btn(app, p, wid::DK_EVO_ON, Rect::new(x + PAD, cy, half, 30.0), if app.dev.evolve_enabled { "EVOLVING" } else { "EVOLVE ON" }, app.dev.evolve_enabled);
    row_btn(app, p, wid::DK_EVO_SAVE, Rect::new(x + PAD + half + 6.0, cy, half, 30.0), "SAVE BRAINS", false);
    let (gen, prog, matches_done) = match app.evolution.as_ref() {
        Some(e) => (e.generation, e.match_progress(), e.matches_done),
        None => (app.dev.evolve_start_gen, 0.0, 0),
    };
    p.text(
        &app.fonts.mono,
        &format!("GEN {} · BATTLES {} · MATCH", gen, matches_done),
        x + PAD,
        cy + 40.0,
        9.0,
        col(C_TEXT, 0.8),
    );
    p.rect(x + PAD, cy + 52.0, inner, 4.0, Color::new(0.0, 0.0, 0.0, 0.6));
    p.rect(x + PAD, cy + 52.0, inner * prog, 4.0, col(C_GREEN, 0.85));
    row_btn(app, p, wid::DK_EVO_RESET, Rect::new(x + PAD, cy + 62.0, 150.0, 30.0), "RESET FACTORY", false);
}

// ---- WARDEN tab -----------------------------------------------------------

fn draw_warden(app: &mut App, p: &Painter, x: f32) {
    let cy = content_y();
    let inner = DECK_W - PAD * 2.0;
    let half = (inner - 6.0) * 0.5;
    toggle_row(app, p, wid::DK_W_ON, x + PAD, cy, inner, app.world.tuning.warden_enabled, "warden fielded (AI model)");
    row_btn(app, p, wid::DK_W_RELOAD, Rect::new(x + PAD, cy + 28.0, half, 30.0), "RELOAD CLOUD", false);
    row_btn(app, p, wid::DK_W_EMBED, Rect::new(x + PAD + half + 6.0, cy + 28.0, half, 30.0), "USE EMBEDDED", false);
    row_btn(app, p, wid::DK_W_PICK, Rect::new(x + PAD, cy + 62.0, inner, 30.0), "PICK MODEL FILE (ANY BRAIN JSON)", false);
    // enforcement heat
    let hy = cy + 98.0;
    p.text(&app.fonts.mono, "enforcement heat", x + PAD, hy + 5.0, 9.0, col(C_TEXT, 0.8));
    let mut hx = x + PAD + 100.0;
    for (i, v) in [0.5f32, 1.0, 1.5].iter().enumerate() {
        let r = Rect::new(hx, hy, 56.0, 30.0);
        row_btn(app, p, wid::dk_heat(i as u8), r, &format!("{}x", v), (app.world.tuning.warden_aggression - v).abs() < 1e-3);
        hx += 62.0;
    }
    // model status
    let sy = cy + 134.0;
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
                x + PAD,
                sy,
                9.0,
                col(C_TEXT, 0.8),
            );
            p.text(&app.fonts.mono, &w.origin, x + PAD, sy + 12.0, 7.5, col(C_DIM, 0.85));
        }
        None => {
            p.text(
                &app.fonts.mono,
                "MODEL MISSING · train --mode warden",
                x + PAD,
                sy,
                9.0,
                col(C_RED, 0.9),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Geometry self-checks (pure, run under `cargo test -p game`)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_and_content_fit_the_arena() {
        for tab in 0u8..6 {
            let h = panel_h(tab);
            // deck stays inside the battle frame and never touches the
            // telemetry panel on the right
            assert!(DECK_X + DECK_W < PANEL_X, "deck overlaps side panel");
            assert!(DECK_Y + h < ARENA_Y + ARENA_H, "tab {} too tall", tab);
            // content rows must land inside the plate
            assert!(content_y() + content_h(tab) <= DECK_Y + h + 0.5);
        }
    }

    #[test]
    fn speed_row_fits() {
        // 5 speed buttons + gaps must fit the inner width
        let need = 5.0 * 56.0 + 4.0 * 6.0;
        assert!(need <= DECK_W - PAD * 2.0);
    }

    #[test]
    fn sliders_stay_on_their_tracks() {
        for i in 0..10u8 {
            let (r, tx, tw) = slider_geom(i);
            assert!(tx >= r.x);
            assert!(tx + tw <= r.x + r.w);
            assert!(tw > 100.0);
        }
    }

    #[test]
    fn tuning_roundtrip_via_slider_fraction() {
        let mut t = tanksim::Tuning::default();
        let s = SLIDERS[0]; // max speed
        let (lo, hi) = s.range();
        s.set(&mut t, hi);
        assert_eq!(s.get(&t), hi);
        s.set(&mut t, lo);
        assert_eq!(s.get(&t), lo);
    }
}
