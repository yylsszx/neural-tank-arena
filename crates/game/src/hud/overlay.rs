//! Full-screen overlays: the pause card 演武暂停, the deployment intro 出阵,
//! and the portrait rotate hint — all bilingual, all classical.

use macroquad::prelude::*;

use crate::i18n as ix;
use crate::theme::*;
use crate::App;

use super::widgets::*;

/// Portrait screens: the battle is landscape-first; ask for a turn rather
/// than rendering a cramped sliver of the battlefield.
pub fn draw_rotate_hint(app: &App, p: &Painter) {
    p.rect(0.0, 0.0, BASE_W, BASE_H, paper_wash(0.96));
    let cx = BASE_W * 0.5;
    let cy = BASE_H * 0.5;
    // gently swaying device glyph
    let wob = (app.clock * 2.0).sin() * 0.14;
    let r = 74.0;
    p.round_lines(cx - r * 0.62, cy - r, r * 1.24, r * 2.0, 0.2, 3.0, col(C_BORDER, 1.0));
    p.round_rect(
        cx - r * 0.5,
        cy - r * 0.86 + wob * 40.0,
        r,
        r * 1.72,
        0.18,
        col(C_PANEL, 0.95),
    );
    p.text_center(&app.fonts.bold, ix::R_TITLE.cn, cx, cy + r + 60.0, 34.0, col(C_TEXT, 1.0));
    p.text_center(&app.fonts.mono, ix::R_TITLE.en, cx, cy + r + 98.0, 10.0, col(C_DIM, 0.95));
    p.text_center(
        &app.fonts.semi,
        ix::R_SUB.cn,
        cx,
        cy + r + 118.0,
        14.0,
        col(C_DIM, 0.95),
    );
    p.text_center(&app.fonts.mono, ix::R_SUB.en, cx, cy + r + 136.0, 7.5, col(C_DIMMER, 0.9));
}

pub fn draw_pause(app: &mut App, p: &Painter) {
    p.rect(ARENA_X, ARENA_Y, ARENA_W, ARENA_H, paper_wash(0.55));
    let cx = ARENA_X + ARENA_W * 0.5;
    let cy = ARENA_Y + ARENA_H * 0.44;

    p.rect(cx - 7.0, cy - 80.0, 5.0, 26.0, col(C_CYAN, 0.9));
    p.rect(cx + 2.0, cy - 80.0, 5.0, 26.0, col(C_CYAN, 0.9));
    p.text_center(&app.fonts.bold, ix::O_PAUSE.cn, cx, cy - 34.0, 38.0, col(C_TEXT, 1.0));
    p.text_center(&app.fonts.mono, ix::O_PAUSE.en, cx, cy + 8.0, 10.0, col(C_DIM, 0.95));
    p.text_center(&app.fonts.semi, ix::O_SUB.cn, cx, cy + 30.0, 14.0, col(C_DIM, 0.9));

    // ---- real, clickable actions ------------------------------------------
    // resume (primary) + restart / deck (secondary)
    let bw = 260.0;
    let bh = 56.0;
    let bx = cx - bw * 0.5;
    let by = cy + 52.0;
    let pulse = 0.5 + 0.5 * (app.clock * 2.2).sin();
    let r = Rect::new(bx, by, bw, bh);
    app.ui.reg(wid::OV_RESUME, r);
    btn_bg(app, p, wid::OV_RESUME, r, false);
    p.round_lines(bx - 2.0, by - 2.0, bw + 4.0, bh + 4.0, 0.26, 1.0 + pulse * 0.6, col(C_CYAN, 0.2 + pulse * 0.16));
    p.text_center(&app.fonts.semi, ix::O_RESUME.cn, cx, by + bh * 0.5 - 16.0, 20.0, col(C_TEXT, 1.0));
    p.text_center(&app.fonts.mono, "SPACE 空格", cx, by + bh - 15.0, 8.0, col(C_DIM, 0.95));

    let sw = 260.0;
    let sh = 48.0;
    let sy = by + bh + 14.0;
    let r1 = Rect::new(cx - sw - 7.0, sy, sw, sh);
    row_btn(app, p, wid::OV_RESTART, r1, &ix::O_RESTART, false);
    let r2 = Rect::new(cx + 7.0, sy, sw, sh);
    row_btn(app, p, wid::OV_DECK, r2, &ix::O_DECK, app.dev.open);
}

pub fn draw_intro(app: &mut App, p: &Painter) {
    p.rect(0.0, 0.0, BASE_W, BASE_H, col(C_BG, 0.97));
    // decorative neural constellation — faint 黛青 ink dots and threads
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
                    Color::new(0.29, 0.44, 0.53, 0.06 + pulse * 0.05),
                );
            }
        }
    }
    for (i, n) in nodes.iter().enumerate() {
        let pulse = 0.5 + 0.5 * (app.clock * 1.4 + i as f32).sin();
        p.circle(n.0, n.1, 1.7, Color::new(0.29, 0.44, 0.53, 0.18 + pulse * 0.25));
    }

    let cx = BASE_W * 0.5;
    // seal mark: a 朱红 seal beside the kicker
    let seal_x = cx - 470.0;
    let seal_y = 196.0;
    p.round_rect(seal_x, seal_y, 30.0, 30.0, 0.14, col(C_RED, 0.92));
    p.text_center(&app.fonts.semi, "演", seal_x + 15.0, seal_y + 6.5, 15.0, col(C_BG, 0.98));
    p.text_center(&app.fonts.semi, "武", seal_x + 15.0, seal_y + 19.5, 15.0, col(C_BG, 0.98));

    p.text_center(&app.fonts.semi, ix::I_KICKER.cn, cx, 200.0, 15.0, col(C_CYAN, 0.95));
    p.text_center(&app.fonts.mono, ix::I_KICKER.en, cx, 222.0, 8.0, col(C_DIM, 0.95));
    p.text_center(&app.fonts.bold, ix::TITLE.cn, cx, 240.0, 64.0, col(C_TEXT, 1.0));
    p.text_center(&app.fonts.mono, ix::TITLE.en, cx, 318.0, 11.0, col(C_DIM, 0.98));
    p.line(cx - 250.0, 338.0, cx - 40.0, 338.0, 1.0, col(C_BORDER, 1.0));
    p.line(cx + 40.0, 338.0, cx + 250.0, 338.0, 1.0, col(C_BORDER, 1.0));
    p.circle(cx, 338.0, 3.0, col(C_RED, 0.85));
    p.text_center(
        &app.fonts.semi,
        "八车 · 八脑 · 一位执法之守卫",
        cx,
        352.0,
        19.0,
        col(C_TEXT, 0.95),
    );
    p.text_center(
        &app.fonts.mono,
        "EIGHT TANKS · EIGHT BRAINS · ONE AI ORDER-KEEPER",
        cx,
        374.0,
        7.5,
        col(C_DIM, 0.95),
    );
    p.text_center(
        &app.fonts.medium,
        ix::I_LINE1.cn,
        cx,
        392.0,
        13.0,
        col(C_DIM, 0.98),
    );
    p.text_center(
        &app.fonts.medium,
        ix::I_LINE2.cn,
        cx,
        412.0,
        13.0,
        warden_col(0.95),
    );

    // roster: callsign + Chinese gloss chips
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
        p.round_rect(x, y, chip_w, chip_h, 0.14, col(C_PANEL, 0.95));
        p.round_lines(x, y, chip_w, chip_h, 0.14, 1.0, col(C_BORDER, 0.9));
        p.rect(x + 1.0, y + 10.0, 3.0, chip_h - 20.0, Color::new(c.r, c.g, c.b, 0.9));
        p.text(&app.fonts.semi, CALLSIGNS[i], x + 16.0, y + 10.0, 17.0, Color::new(c.r, c.g, c.b, 1.0));
        let cw = p.text_w(&app.fonts.semi, CALLSIGNS[i], 17.0);
        p.text(&app.fonts.semi, &format!("· {}", ix::CALLSIGN_CN[i]), x + 20.0 + cw, y + 13.0, 12.0, Color::new(c.r, c.g, c.b, 0.9));
        p.text(
            &app.fonts.mono,
            &format!("NT-{:02} · 兵策 {:02} · POLICY {:02}", i + 1, i + 1, i + 1),
            x + 16.0,
            y + 34.0,
            8.0,
            col(C_DIM, 0.9),
        );
        p.circle(x + chip_w - 18.0, y + 18.0, 3.0, Color::new(c.r, c.g, c.b, 0.85));
    }

    // metrics
    let metrics = [
        (format!("{}", app.brains.len()), &ix::I_M_MODELS),
        (format!("{}", app.meta.params), &ix::I_M_PARAMS),
        (format!("{}", app.meta.generations), &ix::I_M_ITERS),
        (
            app.warden.as_ref().map(|_| "1".to_string()).unwrap_or_else(|| "0".to_string()),
            &ix::I_M_WARDEN,
        ),
    ];
    let mw = 230.0;
    let mstart = cx - (mw * metrics.len() as f32 + 24.0 * (metrics.len() as f32 - 1.0)) * 0.5;
    for (i, (v, label)) in metrics.iter().enumerate() {
        let x = mstart + i as f32 * (mw + 12.0);
        let label_col = if label.cn.contains("守卫") { warden_col(0.95) } else { col(C_TEXT, 0.95) };
        p.text_center(&app.fonts.bold, v, x + mw * 0.5, 606.0, 30.0, label_col);
        p.text_center(&app.fonts.semi, label.cn, x + mw * 0.5, 642.0, 12.0, col(C_DIM, 0.95));
        p.text_center(&app.fonts.mono, label.en, x + mw * 0.5, 658.0, 6.5, col(C_DIMMER, 0.9));
    }

    // CTA — 出阵
    let bw = 360.0;
    let bh = 64.0;
    let bx = cx - bw * 0.5;
    let by = 700.0;
    let pulse = 0.5 + 0.5 * (app.clock * 2.2).sin();
    p.round_rect(bx, by, bw, bh, 0.2, col(C_PANEL, 0.98));
    p.round_lines(
        bx,
        by,
        bw,
        bh,
        0.2,
        1.4 + pulse * 0.8,
        Color::new(0.29, 0.44, 0.53, 0.55 + pulse * 0.35),
    );
    p.text_center(&app.fonts.bold, ix::I_DEPLOY.cn, cx, by + 12.0, 26.0, col(C_TEXT, 1.0));
    p.text_center(&app.fonts.mono, ix::I_DEPLOY.en, cx, by + 46.0, 8.0, col(C_DIM, 0.95));
    p.text_center(
        &app.fonts.semi,
        &format!("1-8 查看 · SPACE 暂停 · F 调速 · R 重开 · M 音律"),
        cx,
        792.0,
        11.0,
        col(C_DIM, 0.95),
    );
    p.text_center(
        &app.fonts.mono,
        "1-8 INSPECT · SPACE PAUSE · F SPEED · R RESTART · M AUDIO",
        cx,
        808.0,
        7.0,
        col(C_DIMMER, 0.9),
    );
    p.text_center(
        &app.fonts.semi,
        "部阵之后音律方启 · ` / TAB 随时开指挥台",
        cx,
        826.0,
        10.0,
        col(C_DIMMER, 0.95),
    );

    // corner brackets — ink hairlines instead of neon
    let ccol = col(C_BORDER, 1.0);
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
