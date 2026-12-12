//! Full-screen overlays: the pause card (now with real buttons instead of a
//! "press space" dead end), the deployment intro, and the portrait rotate
//! hint.

use macroquad::prelude::*;

use crate::theme::*;
use crate::App;

use super::widgets::*;

/// Portrait screens: the battle is landscape-first; ask for a turn rather
/// than rendering a cramped sliver of the battlefield.
pub fn draw_rotate_hint(app: &App, p: &Painter) {
    p.rect(0.0, 0.0, BASE_W, BASE_H, Color::new(0.01, 0.02, 0.04, 0.92));
    let cx = BASE_W * 0.5;
    let cy = BASE_H * 0.5;
    // spinning device glyph
    let wob = (app.clock * 2.0).sin() * 0.14;
    let r = 74.0;
    p.round_lines(cx - r * 0.62, cy - r, r * 1.24, r * 2.0, 0.2, 3.0, col(C_CYAN, 0.6));
    p.round_rect(
        cx - r * 0.5,
        cy - r * 0.86 + wob * 40.0,
        r,
        r * 1.72,
        0.18,
        Color::new(0.05, 0.16, 0.22, 0.85),
    );
    p.text_center(&app.fonts.bold, "ROTATE TO LANDSCAPE", cx, cy + r + 66.0, 34.0, col(C_TEXT, 0.95));
    p.text_center(
        &app.fonts.mono,
        "THE BATTLEFIELD IS WIDE · TURN YOUR DEVICE SIDEWAYS",
        cx,
        cy + r + 106.0,
        11.0,
        col(C_DIM, 0.9),
    );
}

pub fn draw_pause(app: &mut App, p: &Painter) {
    p.rect(ARENA_X, ARENA_Y, ARENA_W, ARENA_H, Color::new(0.01, 0.02, 0.04, 0.62));
    let cx = ARENA_X + ARENA_W * 0.5;
    let cy = ARENA_Y + ARENA_H * 0.44;

    p.rect(cx - 7.0, cy - 80.0, 5.0, 26.0, col(C_CYAN, 0.9));
    p.rect(cx + 2.0, cy - 80.0, 5.0, 26.0, col(C_CYAN, 0.9));
    p.text_center(&app.fonts.bold, "SIMULATION PAUSED", cx, cy - 32.0, 36.0, col(C_TEXT, 0.96));
    p.text_center(
        &app.fonts.mono,
        "THE LEAGUE HOLDS ITS BREATH",
        cx,
        cy + 4.0,
        11.0,
        col(C_DIM, 0.9),
    );

    // ---- real, clickable actions ------------------------------------------
    // resume (primary) + restart / deck (secondary)
    let bw = 224.0;
    let bh = 52.0;
    let bx = cx - bw * 0.5;
    let by = cy + 40.0;
    let pulse = 0.5 + 0.5 * (app.clock * 2.2).sin();
    let r = Rect::new(bx, by, bw, bh);
    app.ui.reg(wid::OV_RESUME, r);
    btn_bg(app, p, wid::OV_RESUME, r, false);
    p.round_lines(bx - 2.0, by - 2.0, bw + 4.0, bh + 4.0, 0.26, 1.0 + pulse * 0.6, col(C_CYAN, 0.16 + pulse * 0.14));
    p.text_center(&app.fonts.bold, "RESUME", cx, by + bh * 0.5 - 13.0, 22.0, col(C_TEXT, 1.0));
    p.text_center(&app.fonts.mono, "SPACE", cx, by + bh - 13.0, 8.0, col(C_DIM, 0.9));

    let sw = 224.0;
    let sh = 44.0;
    let sy = by + bh + 14.0;
    let r1 = Rect::new(cx - sw - 7.0, sy, sw, sh);
    row_btn(app, p, wid::OV_RESTART, r1, "RESTART MATCH [R]", false);
    let r2 = Rect::new(cx + 7.0, sy, sw, sh);
    row_btn(app, p, wid::OV_DECK, r2, "CONTROL DECK [`]", app.dev.open);
}

pub fn draw_intro(app: &mut App, p: &Painter) {
    p.rect(0.0, 0.0, BASE_W, BASE_H, Color::new(0.01, 0.02, 0.035, 0.9));
    // decorative neural graph
    let mut nodes = [(0.0f32, 0.0f32); 16];
    for (i, n) in nodes.iter_mut().enumerate() {
        let rx = 470.0 + (i as f32 * 37.0) % 980.0;
        let ry = 190.0 + (i as f32 * 53.0) % 500.0;
        *n = (rx, ry);
    }
    for i in 0..nodes.len() {
        for j in i + 1..nodes.len() {
            let dx = nodes[i].0 - nodes[j].0;
            let dy = nodes[i].1 - nodes[j].1;
            if dx * dx + dy * dy < 210.0 * 210.0 {
                let pulse = 0.5 + 0.5 * (app.clock * 0.8 + i as f32 * 0.7 + j as f32 * 0.3).sin();
                p.line(
                    nodes[i].0,
                    nodes[i].1,
                    nodes[j].0,
                    nodes[j].1,
                    0.8,
                    Color::new(0.23, 0.9, 1.0, 0.035 + pulse * 0.03),
                );
            }
        }
    }
    for (i, n) in nodes.iter().enumerate() {
        let pulse = 0.5 + 0.5 * (app.clock * 1.4 + i as f32).sin();
        p.circle(n.0, n.1, 1.7, Color::new(0.23, 0.9, 1.0, 0.12 + pulse * 0.2));
    }

    let cx = BASE_W * 0.5;
    p.text_center(&app.fonts.mono, "TACTICAL NEURAL SIMULATION", cx, 218.0, 12.0, col(C_CYAN, 0.8));
    p.text_center(&app.fonts.bold, "NEURAL TANK ARENA", cx, 246.0, 72.0, col(C_TEXT, 1.0));
    p.line(cx - 250.0, 338.0, cx - 40.0, 338.0, 1.0, col(C_CYAN, 0.4));
    p.line(cx + 40.0, 338.0, cx + 250.0, 338.0, 1.0, col(C_CYAN, 0.4));
    p.circle(cx, 338.0, 3.0, col(C_CYAN, 0.8));
    p.text_center(
        &app.fonts.semi,
        "EIGHT TANKS  ·  EIGHT BRAINS  ·  ONE AI ORDER-KEEPER",
        cx,
        356.0,
        19.0,
        col(C_TEXT, 0.9),
    );
    p.text_center(
        &app.fonts.medium,
        "Every hull is driven by its own tiny policy network, trained with league PPO self-play.",
        cx,
        388.0,
        12.5,
        col(C_DIM, 0.95),
    );
    p.text_center(
        &app.fonts.medium,
        "The WARDEN - a cloud-delivered AI model - patrols to keep the battle honest.",
        cx,
        408.0,
        12.5,
        warden_col(0.8),
    );

    // roster
    let chip_w = 224.0;
    let chip_h = 58.0;
    let gap = 12.0;
    let total_w = 4.0 * chip_w + 3.0 * gap;
    let start_x = cx - total_w * 0.5;
    for i in 0..8 {
        let row = i / 4;
        let col_i = i % 4;
        let x = start_x + col_i as f32 * (chip_w + gap);
        let y = 436.0 + row as f32 * (chip_h + 12.0);
        let c = tank_color(i);
        p.round_rect(x, y, chip_w, chip_h, 0.14, col(0x0B1420, 0.88));
        p.round_lines(x, y, chip_w, chip_h, 0.14, 1.0, col(C_BORDER, 0.8));
        p.rect(x + 1.0, y + 10.0, 3.0, chip_h - 20.0, Color::new(c.r, c.g, c.b, 0.9));
        p.text(&app.fonts.semi, CALLSIGNS[i], x + 16.0, y + 10.0, 18.0, Color::new(c.r, c.g, c.b, 1.0));
        p.text(
            &app.fonts.mono,
            &format!("NT-{:02} · POLICY {:02}", i + 1, i + 1),
            x + 16.0,
            y + 33.0,
            8.5,
            col(C_DIM, 0.9),
        );
        p.circle(x + chip_w - 18.0, y + 18.0, 3.0, Color::new(c.r, c.g, c.b, 0.8));
    }

    // metrics
    let metrics = [
        (format!("{}", app.brains.len()), "INDEPENDENT MODELS"),
        (format!("{}", app.meta.params), "PARAMETERS EACH"),
        (format!("{}", app.meta.generations), "PPO ITERS"),
        (
            app.warden.as_ref().map(|_| "1".to_string()).unwrap_or_else(|| "0".to_string()),
            "CLOUD WARDEN MODEL",
        ),
    ];
    let mw = 230.0;
    let mstart = cx - (mw * metrics.len() as f32 + 24.0 * (metrics.len() as f32 - 1.0)) * 0.5;
    for (i, (v, label)) in metrics.iter().enumerate() {
        let x = mstart + i as f32 * (mw + 12.0);
        p.text_center(
            &app.fonts.bold,
            v,
            x + mw * 0.5,
            606.0,
            30.0,
            if label.starts_with("CLOUD") { warden_col(0.95) } else { col(C_TEXT, 0.95) },
        );
        p.text_center(&app.fonts.mono, label, x + mw * 0.5, 642.0, 8.5, col(C_DIM, 0.9));
    }

    // CTA
    let bw = 360.0;
    let bh = 62.0;
    let bx = cx - bw * 0.5;
    let by = 700.0;
    let pulse = 0.5 + 0.5 * (app.clock * 2.2).sin();
    p.round_rect(bx, by, bw, bh, 0.2, Color::new(0.03, 0.12, 0.16, 0.9));
    p.round_lines(
        bx,
        by,
        bw,
        bh,
        0.2,
        1.4 + pulse * 0.8,
        Color::new(0.23, 0.91, 1.0, 0.45 + pulse * 0.4),
    );
    p.text_center(&app.fonts.bold, "CLICK TO DEPLOY", cx, by + 12.0, 27.0, col(C_TEXT, 1.0));
    p.text_center(&app.fonts.mono, "TAP  /  CLICK  /  SPACE", cx, by + 44.0, 8.5, col(C_DIM, 0.9));
    p.text_center(
        &app.fonts.mono,
        "1-8 INSPECT   ·   SPACE PAUSE   ·   F SPEED   ·   R RESTART   ·   M AUDIO",
        cx,
        800.0,
        9.0,
        col(C_DIMMER, 0.9),
    );
    p.text_center(
        &app.fonts.mono,
        "AUDIO LINK ACTIVATES ON DEPLOY  ·  OPEN THE CONTROL DECK ANYTIME WITH ` / TAB",
        cx,
        824.0,
        8.0,
        col(C_DIMMER, 0.7),
    );

    // corner brackets
    let ccol = col(C_CYAN, 0.35);
    for (x, y, sx, sy) in [
        (40.0f32, 120.0f32, 1.0f32, 1.0f32),
        (BASE_W - 40.0, 120.0, -1.0, 1.0),
        (40.0, BASE_H - 40.0, 1.0, -1.0),
        (BASE_W - 40.0, BASE_H - 40.0, -1.0, -1.0),
    ] {
        p.line(x, y, x + 34.0 * sx, y, 1.5, ccol);
        p.line(x, y, x, y + 34.0 * sy, 1.5, ccol);
    }
}
