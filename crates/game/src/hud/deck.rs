//! The control deck 指挥台 — the v7 classical rebuild.
//!
//! v6 made every control registered and clickable but squeezed it all into
//! a 340px sliver with 9px type — "开发者面板太小". v7 answers with a 560px
//! paper plate, bilingual two-line chrome (CN lead + EN caption), 44px+
//! hit targets and a real model-link section for the Warden's small
//! model (presets, custom URL via a safe DOM dialog, local file).
//!
//! Geometry lives in const/pure functions; the drag handler, the renderer
//! and the tests all consume the same numbers.

use macroquad::prelude::*;

use crate::i18n as ix;
use crate::theme::*;
use crate::App;
use crate::dev::{DriveMode, Quality, SLIDERS};

use super::widgets::*;

pub const DECK_W: f32 = 560.0;
pub const DECK_X: f32 = ARENA_X + ARENA_W - DECK_W - 14.0;
pub const DECK_Y: f32 = ARENA_Y + 14.0;
pub const PAD: f32 = 16.0;
/// Tab strip height (two-line pills + insets).
const TAB_H: f32 = 54.0;
/// Content row pitch (toggle rows).
pub const ROW_H: f32 = 34.0;
/// Deck button height (two-line CN/EN).
pub const BTN_H: f32 = 46.0;

pub const TABS: [ix::Bi; 6] = [
    ix::TAB_SIM,
    ix::TAB_VIEW,
    ix::TAB_UNITS,
    ix::TAB_TUNE,
    ix::TAB_EVO,
    ix::TAB_WARDEN,
];
pub const SPEEDS: [f32; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];

/// Height of one tab's content block.
pub fn content_h(tab: u8) -> f32 {
    [
        190.0, // SIM
        232.0, // VIEW
        116.0 + 168.0, // UNITS (+ driver block v8)
        402.0, // TUNE
        148.0 + 254.0, // EVO (+ fleet-pack link v9)
        460.0, // WARDEN
    ][tab as usize % 6]
}

/// Full deck panel height for the active tab.
pub fn panel_h(tab: u8) -> f32 {
    TAB_H + 6.0 + content_h(tab) + 24.0
}

/// Y of the first content row inside the deck.
pub fn content_y() -> f32 {
    DECK_Y + TAB_H + 6.0
}

/// Slider row geometry: (full row rect, track x, track w) — shared by the
/// renderer, the click setter and the drag handler.
pub fn slider_geom(i: u8) -> (Rect, f32, f32) {
    let y = content_y() + i as f32 * 34.0;
    let r = Rect::new(DECK_X + PAD, y, DECK_W - PAD * 2.0, 34.0);
    let tx = DECK_X + PAD + 108.0 + 10.0;
    let tw = DECK_W - PAD * 2.0 - 108.0 - 66.0 - 14.0;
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

    // ---- tab strip: two-line bilingual pills ----------------------------
    let ty = y + 8.0;
    let close_w = 30.0;
    let inner = DECK_W - PAD * 2.0 - close_w - 8.0;
    let pill_w = (inner - 5.0 * 6.0) / 6.0;
    let mut tx = x + PAD;
    for (i, label) in TABS.iter().enumerate() {
        let tr = Rect::new(tx, ty, pill_w, 38.0);
        let active = app.dev.tab == i as u8;
        app.ui.reg(wid::tab(i as u8), tr);
        let hov = app.ui.hovered(wid::tab(i as u8));
        let bg = if active {
            col(C_BTN_ACTIVE, 0.98)
        } else if hov {
            col(C_BTN_HOVER, 0.99)
        } else {
            col(0xEDE7D9, 0.95)
        };
        p.round_rect(tr.x, tr.y, tr.w, tr.h, 0.2, bg);
        p.round_lines(
            tr.x,
            tr.y,
            tr.w,
            tr.h,
            0.2,
            1.1,
            if active { col(C_CYAN, 0.85) } else if hov { col(C_CYAN, 0.5) } else { col(C_BORDER, 0.95) },
        );
        p.text_center(
            &app.fonts.semi,
            label.cn,
            tr.x + tr.w * 0.5,
            tr.y + 4.0,
            14.5,
            col(C_TEXT, if active { 0.98 } else { 0.85 }),
        );
        p.text_center(
            &app.fonts.mono,
            label.en,
            tr.x + tr.w * 0.5,
            tr.y + 22.5,
            8.5,
            col(C_DIM, 0.95),
        );
        // active tab underline — a small 黛青 brushstroke
        if active {
            p.line(tr.x + 12.0, tr.y + tr.h - 3.0, tr.x + tr.w - 12.0, tr.y + tr.h - 3.0, 2.0, col(C_CYAN, 0.9));
        }
        tx += pill_w + 6.0;
    }
    // close button
    let cr = Rect::new(x + DECK_W - PAD - close_w, ty, close_w, 38.0);
    app.ui.reg(wid::DK_CLOSE, cr);
    btn_bg(app, p, wid::DK_CLOSE, cr, false);
    let ccx = cr.x + cr.w * 0.5;
    let ccy = cr.y + cr.h * 0.5;
    p.line(ccx - 6.0, ccy - 6.0, ccx + 6.0, ccy + 6.0, 1.8, col(C_TEXT, 0.8));
    p.line(ccx + 6.0, ccy - 6.0, ccx - 6.0, ccy + 6.0, 1.8, col(C_TEXT, 0.8));
    // divider under the tabs
    p.line(x + PAD, y + TAB_H - 4.0, x + DECK_W - PAD, y + TAB_H - 4.0, 1.2, col(C_BORDER, 0.9));

    match app.dev.tab {
        0 => draw_sim(app, p, x),
        1 => draw_view(app, p, x),
        2 => draw_units(app, p, x),
        3 => draw_tune(app, p, x),
        4 => draw_evo(app, p, x),
        _ => draw_warden(app, p, x),
    }

    // footer hint (bilingual, tiny)
    p.text(
        &app.fonts.semi,
        "` / TAB 关 · G 生车 · K 诛 · 滑杆即拖即改",
        x + PAD,
        y + h - 16.0,
        11.0,
        col(C_DIM, 1.0),
    );
    p.text_right(
        &app.fonts.mono,
        "CLOSE · SPAWN · KILL · LIVE",
        x + DECK_W - PAD,
        y + h - 16.0,
        8.0,
        col(C_DIMMER, 0.95),
    );
}

fn row_y(i: u8) -> f32 {
    content_y() + i as f32 * (ROW_H + 6.0)
}

fn tier_cn(resolved: u8) -> &'static str {
    ["高", "中", "简"][resolved as usize % 3]
}

// ---- SIM tab --------------------------------------------------------------

fn draw_sim(app: &mut App, p: &Painter, x: f32) {
    let cy = content_y();
    let inner = DECK_W - PAD * 2.0;
    let half = (inner - 10.0) * 0.5;
    let pausing = !app.paused;
    row_btn(
        app,
        p,
        wid::DK_PAUSE,
        Rect::new(x + PAD, cy, half, BTN_H),
        if pausing { &ix::PAUSE } else { &ix::RESUME },
        app.paused,
    );
    row_btn(app, p, wid::DK_STEP, Rect::new(x + PAD + half + 10.0, cy, half, BTN_H), &ix::STEP, false);
    // speed row: five numeral chips
    let mut sx = x + PAD;
    let sw = (inner - 4.0 * 8.0) / 5.0;
    for (i, v) in SPEEDS.iter().enumerate() {
        let r = Rect::new(sx, cy + BTN_H + 10.0, sw, 44.0);
        chip_btn(app, p, wid::dk_speed(i as u8), r, &format!("{}×", v), (app.speed - v).abs() < 1e-3, 15.0);
        sx += sw + 8.0;
    }
    // slow motion toggle
    toggle_row(app, p, wid::DK_SLOWMO, x + PAD, cy + BTN_H + 64.0, inner, app.dev.slowmo, &ix::SLOWMO);
    // status readout + frame meter
    let sy = cy + BTN_H + 64.0 + 42.0;
    p.text(
        &app.fonts.semi,
        &format!(
            "{} {:.0} FPS · {} {} · {} {}/帧",
            ix::STATUS_FPS.cn,
            app.fps,
            ix::FX_TIER.cn,
            tier_cn(app.dev.resolved),
            ix::EVO_TIER.cn,
            crate::evo_budget(app)
        ),
        x + PAD,
        sy,
        12.5,
        col(C_TEXT, 0.9),
    );
    p.text(
        &app.fonts.mono,
        &format!("FPS · FX {} · EVO {}/F", tier_cn(app.dev.resolved), crate::evo_budget(app)),
        x + PAD,
        sy + 15.0,
        8.0,
        col(C_DIM, 0.95),
    );
    let f = (app.fps / 60.0).clamp(0.0, 1.0);
    p.rect(x + PAD, sy + 26.0, inner, 5.0, col(0xD8CFBC, 0.9));
    let bar_col = if f > 0.9 {
        col(C_GREEN, 0.9)
    } else if f > 0.6 {
        col(C_ORANGE, 0.9)
    } else {
        col(C_RED, 0.9)
    };
    p.rect(x + PAD, sy + 26.0, inner * f, 5.0, bar_col);
}

// ---- VIEW tab -------------------------------------------------------------

fn draw_view(app: &mut App, p: &Painter, x: f32) {
    let inner = DECK_W - PAD * 2.0;
    toggle_row(app, p, wid::DK_VISION, x + PAD, row_y(0), inner, app.dev.show_all_vision, &ix::VISION_CONES);
    toggle_row(app, p, wid::DK_OBS, x + PAD, row_y(1), inner, app.dev.show_observations, &ix::OBS_VECTOR);
    toggle_row(app, p, wid::DK_GRID, x + PAD, row_y(2), inner, app.dev.show_grid, &ix::GRID);
    toggle_row(app, p, wid::DK_FPS, x + PAD, row_y(3), inner, app.dev.show_fps, &ix::FPS_METER);
    // FX quality tier
    let qy = row_y(4);
    p.text(&app.fonts.semi, &format!("{} ·", ix::FX_QUALITY.cn), x + PAD, qy + 8.0, 14.0, col(C_TEXT, 0.92));
    p.text(
        &app.fonts.mono,
        ix::FX_QUALITY.en,
        x + PAD,
        qy + 26.0,
        8.0,
        col(C_DIM, 0.95),
    );
    let mut qx = x + PAD + 108.0;
    let qw = (inner - 108.0 - 3.0 * 8.0) / 4.0;
    for (i, q) in [Quality::Auto, Quality::High, Quality::Balanced, Quality::Lite].iter().enumerate() {
        let r = Rect::new(qx, qy, qw, 44.0);
        let (cn, en) = q.label();
        chip_btn_bi(app, p, wid::dk_qual(i as u8), r, cn, en, app.dev.quality == *q);
        qx += qw + 8.0;
    }
    // resolved status
    let sy = qy + 54.0;
    let parts = app.fx.particle_count();
    p.text(
        &app.fonts.semi,
        &format!("现行 {} · 粒 {}/{}", tier_cn(app.dev.resolved), parts, app.fx.cap),
        x + PAD,
        sy,
        12.0,
        col(C_TEXT, 0.9),
    );
    p.text(
        &app.fonts.mono,
        &format!("ACTIVE {} · PART {}/{}", tier_cn(app.dev.resolved), parts, app.fx.cap),
        x + PAD,
        sy + 14.0,
        8.0,
        col(C_DIM, 0.95),
    );
}

// ---- UNITS tab ------------------------------------------------------------

fn draw_units(app: &mut App, p: &Painter, x: f32) {
    let cy = content_y();
    let inner = DECK_W - PAD * 2.0;
    let half = (inner - 10.0) * 0.5;
    row_btn(app, p, wid::DK_SPAWN, Rect::new(x + PAD, cy, half, BTN_H), &ix::SPAWN, false);
    row_btn(app, p, wid::DK_REVIVE, Rect::new(x + PAD + half + 10.0, cy, half, BTN_H), &ix::REVIVE, false);
    // human drive mode toggle (easy / classic)
    let drive_label = match app.dev.drive {
        DriveMode::Easy => &ix::DRIVE_MODE,
        DriveMode::Classic => &ix::DRIVE_CLASSIC,
    };
    toggle_row(app, p, wid::DK_DRIVE, x + PAD, cy + BTN_H + 10.0, inner, app.dev.drive == DriveMode::Easy, drive_label);
    // ---- driver block (v8): who steers each hull ----------------------------
    let dy = cy + BTN_H + 10.0 + 44.0 + 44.0 + 10.0;
    let cur = app.drivers.first().copied().unwrap_or(crate::Driver::Hybrid);
    let all_cn = format!("{} · {}", ix::DRIVER_ALL.cn, cur.label().cn);
    let all_en = format!("{} · {}", ix::DRIVER_ALL.en, cur.label().en);
    row_btn_dyn(app, p, wid::DK_DRV_ALL, Rect::new(x + PAD, dy, half, BTN_H), &all_cn, &all_en, false);
    let fid = app.focus.unwrap_or(0).min(app.drivers.len().saturating_sub(1));
    let fdrv = app.drivers.get(fid).copied().unwrap_or(crate::Driver::Hybrid);
    let fcn = format!(
        "{} · {} · {}",
        ix::DRIVER_FOCUS.cn,
        crate::i18n::CALLSIGN_CN[fid],
        fdrv.label().cn
    );
    let fen = format!(
        "{} · {} · {}",
        ix::DRIVER_FOCUS.en,
        crate::theme::CALLSIGNS[fid],
        fdrv.label().en
    );
    row_btn_dyn(app, p, wid::DK_DRV_FOCUS, Rect::new(x + PAD + half + 10.0, dy, half, BTN_H), &fcn, &fen, false);
    // driver note (CN lead, EN caption)
    p.text(&app.fonts.semi, ix::DRIVER_NOTE.cn, x + PAD, dy + BTN_H + 8.0, 11.0, col(C_DIM, 0.95));
    p.text(&app.fonts.mono, ix::DRIVER_NOTE.en, x + PAD, dy + BTN_H + 22.0, 7.0, col(C_DIMMER, 0.9));

    // status readout
    let sy = dy + BTN_H + 40.0;
    p.text(
        &app.fonts.semi,
        &format!(
            "阵中 {} 车 · 守卫 {}",
            app.world.tanks.len(),
            if app.world.tuning.warden_enabled { "在场" } else { "未出" }
        ),
        x + PAD,
        sy,
        12.5,
        col(C_TEXT, 0.9),
    );
    p.text(
        &app.fonts.mono,
        &format!("FIELD {} / 10 · WARDEN {}", app.world.tanks.len(), if app.world.tuning.warden_enabled { "ON" } else { "OFF" }),
        x + PAD,
        sy + 15.0,
        8.0,
        col(C_DIM, 0.95),
    );
}

// ---- TUNE tab -------------------------------------------------------------

fn draw_tune(app: &mut App, p: &Painter, x: f32) {
    for i in 0..SLIDERS.len() {
        let id = wid::slider(i as u8);
        let (r, tx, tw) = slider_geom(i as u8);
        app.ui.reg(id, r);
        let t = SLIDERS[i];
        let (cn, en) = t.label();
        let (lo, hi) = t.range();
        let v = t.get(&app.world.tuning).clamp(lo, hi);
        let f = (v - lo) / (hi - lo);
        let hov = app.ui.hovered(id);
        if hov {
            p.round_rect(r.x, r.y, r.w, r.h, 0.18, col(C_CYAN, 0.07));
        }
        // bilingual label block
        p.text(&app.fonts.semi, cn, r.x, r.y + 5.5, 13.0, col(C_TEXT, 0.9));
        p.text(&app.fonts.mono, en, r.x, r.y + 22.0, 8.0, col(C_DIM, 0.95));
        // track
        p.rect(tx, r.y + 14.0, tw, 6.0, col(0xD8CFBC, 0.95));
        p.rect(tx, r.y + 14.0, tw * f, 6.0, col(C_ORANGE, 0.9));
        // knob (+ halo while hovered/dragged)
        let knob = if app.dev.sel_slider == Some(i as u8) || hov { 5.5 } else { 4.0 };
        if hov || app.dev.sel_slider == Some(i as u8) {
            p.circle(tx + tw * f, r.y + 17.0, knob + 4.0, col(C_CYAN, 0.15));
        }
        p.circle(tx + tw * f, r.y + 17.0, knob, col(C_TEXT, 0.95));
        // quarter ticks (reads like a ruled instrument)
        for q in 1..4 {
            p.rect(tx + tw * q as f32 * 0.25, r.y + 14.0, 1.2, 6.0, col(C_DECK_BG, 0.95));
        }
        p.text_right(
            &app.fonts.mono,
            &format!("{:>5.1}", v),
            x + DECK_W - PAD,
            r.y + 9.0,
            11.5,
            col(C_TEXT, 0.92),
        );
    }
    let ry = content_y() + SLIDERS.len() as f32 * 34.0 + 8.0;
    row_btn(app, p, wid::DK_TUNE_RESET, Rect::new(x + PAD, ry, 190.0, BTN_H), &ix::RESET_DEFAULTS, false);
    p.text_right(
        &app.fonts.semi,
        ix::TUNE_LIVE.cn,
        x + DECK_W - PAD,
        ry + 13.0,
        11.0,
        col(C_DIM, 1.0),
    );
    p.text_right(
        &app.fonts.mono,
        ix::TUNE_LIVE.en,
        x + DECK_W - PAD,
        ry + 28.0,
        8.0,
        col(C_DIMMER, 0.95),
    );
}

// ---- EVO tab --------------------------------------------------------------

/// Same-origin official fleet pack (the 8-brain league checkpoint served
/// beside the wasm; copied into dist by build_web.sh).
pub const FLEET_OFFICIAL_PATH: &str = "./weights.json";
/// Fleet-pack preset URLs on the open CDNs (GitHub as origin).
pub const JSDELIVR_WEIGHTS_URL: &str =
    "https://cdn.jsdelivr.net/gh/yylsszx/neural-tank-arena@main/assets/weights.json";
pub const GITHUB_RAW_WEIGHTS_URL: &str =
    "https://raw.githubusercontent.com/yylsszx/neural-tank-arena/main/assets/weights.json";

fn draw_evo(app: &mut App, p: &Painter, x: f32) {
    let cy = content_y();
    let inner = DECK_W - PAD * 2.0;
    let half = (inner - 10.0) * 0.5;
    row_btn(
        app,
        p,
        wid::DK_EVO_ON,
        Rect::new(x + PAD, cy, half, BTN_H),
        if app.dev.evolve_enabled { &ix::EVOLVING } else { &ix::EVOLVE_ON },
        app.dev.evolve_enabled,
    );
    row_btn(app, p, wid::DK_EVO_SAVE, Rect::new(x + PAD + half + 10.0, cy, half, BTN_H), &ix::SAVE_BRAINS, false);
    let (gen, prog, matches_done) = match app.evolution.as_ref() {
        Some(e) => (e.generation, e.match_progress(), e.matches_done),
        None => (app.dev.evolve_start_gen, 0.0, 0),
    };
    p.text(
        &app.fonts.semi,
        &format!("世代 {} · 战 {} · 局", gen, matches_done),
        x + PAD,
        cy + BTN_H + 12.0,
        12.5,
        col(C_TEXT, 0.9),
    );
    p.text(
        &app.fonts.mono,
        &format!("GEN {} · BATTLES {} · MATCH", gen, matches_done),
        x + PAD,
        cy + BTN_H + 27.0,
        8.0,
        col(C_DIM, 0.95),
    );
    p.rect(x + PAD, cy + BTN_H + 38.0, inner, 5.0, col(0xD8CFBC, 0.9));
    p.rect(x + PAD, cy + BTN_H + 38.0, inner * prog, 5.0, col(C_GREEN, 0.85));
    row_btn(app, p, wid::DK_EVO_RESET, Rect::new(x + PAD, cy + BTN_H + 52.0, 190.0, BTN_H), &ix::RESET_FACTORY, false);

    // -- FLEET PACK LINK (v9): whole-league model hot-swap -----------------
    // one section, three entry ways: preset cloud copies, ?pack=<url> at
    // boot, or a picked local BrainPack JSON.
    let fy = cy + BTN_H + 52.0 + BTN_H + 14.0;
    p.text(&app.fonts.semi, ix::F_LINK_TITLE.cn, x + PAD, fy + 2.0, 13.5, col(C_TEXT, 0.95));
    p.text(&app.fonts.mono, ix::F_LINK_TITLE.en, x + PAD + 150.0, fy + 7.0, 7.0, col(C_DIM, 0.95));
    p.line(x + PAD, fy + 22.0, x + DECK_W - PAD, fy + 22.0, 1.0, col(C_BORDER, 0.8));
    let ey = fy + 28.0;
    p.text(&app.fonts.medium, ix::F_EXPLAIN_1, x + PAD, ey, 11.5, col(C_TEXT, 0.92));
    p.text(&app.fonts.medium, ix::F_EXPLAIN_2, x + PAD, ey + 16.0, 11.5, col(C_TEXT, 0.92));
    p.text(&app.fonts.mono, ix::F_EXPLAIN_EN, x + PAD, ey + 32.0, 7.5, col(C_DIM, 0.95));

    let py = ey + 46.0;
    row_btn(app, p, wid::DK_F_P_OFFICIAL, Rect::new(x + PAD, py, half, 44.0), &ix::F_PRESET_OFFICIAL, false);
    row_btn(app, p, wid::DK_F_P_JSDELIVR, Rect::new(x + PAD + half + 10.0, py, half, 44.0), &ix::F_PRESET_JSDELIVR, false);
    row_btn(app, p, wid::DK_F_P_GITHUB, Rect::new(x + PAD, py + 52.0, half, 44.0), &ix::F_PRESET_GITHUB, false);
    row_btn(app, p, wid::DK_F_PICK, Rect::new(x + PAD + half + 10.0, py + 52.0, half, 44.0), &ix::F_PRESET_FILE, false);

    let ny = py + 108.0;
    p.text(&app.fonts.semi, ix::F_LINK_NOTE.cn, x + PAD, ny, 11.0, col(C_DIM, 1.0));
    p.text(&app.fonts.mono, ix::F_LINK_NOTE.en, x + PAD, ny + 13.0, 7.5, col(C_DIMMER, 0.95));
    p.text_right(&app.fonts.mono, "?pack= · 本地即选", x + DECK_W - PAD, ny + 13.0, 7.5, col(C_DIMMER, 0.95));

    // -- what the fleet is currently running -------------------------------
    let sy = ny + 30.0;
    p.text(
        &app.fonts.semi,
        &format!("{} · {} · {} 代", app.fleet_origin, app.meta.params, app.meta.generations),
        x + PAD,
        sy,
        12.0,
        col(C_TEXT, 0.9),
    );
    p.text(
        &app.fonts.mono,
        &format!("FIELDING {} · {} PARAMS", app.fleet_origin_en, app.meta.params),
        x + PAD,
        sy + 15.0,
        8.0,
        col(C_DIM, 0.95),
    );
}

// ---- WARDEN tab -----------------------------------------------------------

/// Preset URL served by the open jsDelivr CDN (GitHub as origin).
pub const JSDELIVR_GUARDIAN_URL: &str =
    "https://cdn.jsdelivr.net/gh/yylsszx/neural-tank-arena@main/assets/guardian.json";
/// Preset URL straight at the GitHub raw origin.
pub const GITHUB_RAW_GUARDIAN_URL: &str =
    "https://raw.githubusercontent.com/yylsszx/neural-tank-arena/main/assets/guardian.json";

fn draw_warden(app: &mut App, p: &Painter, x: f32) {
    let cy = content_y();
    let inner = DECK_W - PAD * 2.0;
    let half = (inner - 10.0) * 0.5;

    // -- what is this small model? (the honest explainer) -----------------
    p.text(&app.fonts.medium, ix::W_EXPLAIN_1, x + PAD, cy, 12.0, col(C_TEXT, 0.92));
    p.text(&app.fonts.medium, ix::W_EXPLAIN_2, x + PAD, cy + 16.5, 12.0, col(C_TEXT, 0.92));
    p.text(&app.fonts.medium, ix::W_EXPLAIN_3, x + PAD, cy + 33.0, 12.0, col(C_TEXT, 0.92));
    p.text(&app.fonts.mono, ix::W_EXPLAIN_EN, x + PAD, cy + 48.0, 8.0, col(C_DIM, 0.95));

    // -- fielded toggle + model source actions ---------------------------
    let y1 = cy + 58.0;
    toggle_row(app, p, wid::DK_W_ON, x + PAD, y1, inner, app.world.tuning.warden_enabled, &ix::W_ON);
    let y2 = y1 + ROW_H + 8.0;
    row_btn(app, p, wid::DK_W_RELOAD, Rect::new(x + PAD, y2, half, BTN_H), &ix::W_RELOAD, false);
    row_btn(app, p, wid::DK_W_EMBED, Rect::new(x + PAD + half + 10.0, y2, half, BTN_H), &ix::W_EMBED, false);

    // -- MODEL LINK: presets + custom URL + local file --------------------
    let ly = y2 + BTN_H + 10.0;
    p.text(&app.fonts.semi, ix::W_LINK_TITLE.cn, x + PAD, ly + 2.0, 13.5, col(C_TEXT, 0.95));
    p.text(&app.fonts.mono, ix::W_LINK_TITLE.en, x + PAD + 96.0, ly + 7.0, 7.0, col(C_DIM, 0.95));
    p.line(x + PAD, ly + 22.0, x + DECK_W - PAD, ly + 22.0, 1.0, col(C_BORDER, 0.8));
    let py = ly + 28.0;
    row_btn(app, p, wid::DK_W_P_OFFICIAL, Rect::new(x + PAD, py, half, 44.0), &ix::W_PRESET_OFFICIAL, false);
    row_btn(app, p, wid::DK_W_P_JSDELIVR, Rect::new(x + PAD + half + 10.0, py, half, 44.0), &ix::W_PRESET_JSDELIVR, false);
    row_btn(app, p, wid::DK_W_P_GITHUB, Rect::new(x + PAD, py + 52.0, half, 44.0), &ix::W_PRESET_GITHUB, false);
    row_btn(app, p, wid::DK_W_P_CUSTOM, Rect::new(x + PAD + half + 10.0, py + 52.0, half, 44.0), &ix::W_PRESET_CUSTOM, false);
    row_btn(app, p, wid::DK_W_PICK, Rect::new(x + PAD, py + 104.0, inner, 44.0), &ix::W_PRESET_FILE, false);
    // the safety note + the tiny preset URLs (so the open-platform links
    // are visible right where they are used)
    let ny = py + 156.0;
    p.text(&app.fonts.semi, ix::W_LINK_NOTE.cn, x + PAD, ny, 11.0, col(C_DIM, 1.0));
    p.text(&app.fonts.mono, ix::W_LINK_NOTE.en, x + PAD, ny + 13.0, 7.5, col(C_DIMMER, 0.95));
    p.text_right(
        &app.fonts.mono,
        "jsdelivr · github · 本站",
        x + DECK_W - PAD,
        ny + 13.0,
        7.5,
        col(C_DIMMER, 0.95),
    );

    // -- enforcement heat --------------------------------------------------
    let hy = ny + 30.0;
    p.text(&app.fonts.semi, &format!("{} ·", ix::W_HEAT.cn), x + PAD, hy + 8.0, 13.0, col(C_TEXT, 0.92));
    p.text(&app.fonts.mono, ix::W_HEAT.en, x + PAD, hy + 25.0, 8.0, col(C_DIM, 0.95));
    let mut hx = x + PAD + 108.0;
    let hw = (inner - 108.0 - 2.0 * 8.0) / 3.0;
    for (i, v) in [0.5f32, 1.0, 1.5].iter().enumerate() {
        let r = Rect::new(hx, hy, hw, 44.0);
        chip_btn(app, p, wid::dk_heat(i as u8), r, &format!("{}×", v), (app.world.tuning.warden_aggression - v).abs() < 1e-3, 14.0);
        hx += hw + 8.0;
    }

    // -- model status ------------------------------------------------------
    let sy = hy + 54.0;
    match app.warden.as_ref() {
        Some(w) => {
            let state = match app.world.warden_index() {
                Some(i) if app.world.tanks[i].alive => ix::W_FIELD_ACTIVE.cn,
                Some(_) => ix::W_REDEPLOYING.cn,
                None => ix::W_BENCHED.cn,
            };
            p.text(
                &app.fonts.semi,
                &format!("模型 {} · {} · {:.0}µs/决 · {} 决", w.source, state, w.infer_us, w.decisions),
                x + PAD,
                sy,
                12.0,
                col(C_TEXT, 0.9),
            );
            p.text(&app.fonts.mono, &w.origin, x + PAD, sy + 15.0, 8.0, col(C_DIM, 0.95));
        }
        None => {
            p.text(&app.fonts.semi, ix::W_MISSING.cn, x + PAD, sy, 12.0, col(C_RED, 0.95));
            p.text(&app.fonts.mono, ix::W_MISSING.en, x + PAD, sy + 15.0, 8.0, col(C_RED, 0.85));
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
        // 5 speed chips + gaps must fit the inner width
        let inner = DECK_W - PAD * 2.0;
        let need = 5.0 * ((inner - 32.0) / 5.0) + 32.0;
        assert!(need <= inner + 0.01);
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
    fn warden_tab_presets_fit_the_plate() {
        // the preset grid + status must stay inside content_h(5)
        let content_bottom = content_y() + content_h(5);
        // status block ends at hy + 54 + 26 (see draw_warden)
        let hy = content_y() + 58.0 + ROW_H + 8.0 + BTN_H + 10.0 + 28.0 + 156.0 + 30.0;
        assert!(hy + 54.0 + 26.0 <= content_bottom + 0.5, "warden status block overflows");
    }

    #[test]
    fn evo_tab_fleet_link_fits_the_plate() {
        // fleet section (see draw_evo): the last status line ends at
        // fy + 28 + 46 + 108 + 30 + 15 (+ one line height) below cy.
        let cy = content_y();
        let fy = cy + BTN_H + 52.0 + BTN_H + 14.0;
        let bottom = fy + 28.0 + 46.0 + 108.0 + 30.0 + 15.0 + 10.0;
        assert!(
            bottom <= cy + content_h(4) + 0.5,
            "fleet link block {} overflows evo content {}",
            bottom - cy,
            content_h(4)
        );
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
