//! Right-hand telemetry panel 战况遥测 — one refined card per fielded
//! policy: callsign (with its Chinese gloss), K/D, accuracy, hull, reload,
//! five skill pips, the nine live policy outputs and the hidden-layer
//! activation strip. Cards are click-to-inspect (registered widgets, the
//! same geometry drawn + hit).

use macroquad::prelude::*;
use tanksim::nn::{HIDDEN, OUTPUTS};
use tanksim::Vec2;

use crate::i18n as ix;
use crate::theme::*;
use crate::App;

use super::widgets::*;

pub fn card_rect(i: usize) -> Rect {
    Rect::new(
        CARD_X,
        CARD_Y + i as f32 * (CARD_H + CARD_GAP),
        CARD_W,
        CARD_H,
    )
}

fn hp_col(f: f32) -> Color {
    if f > 0.62 {
        col(C_GREEN, 1.0)
    } else if f > 0.32 {
        col(C_ORANGE, 1.0)
    } else {
        col(C_RED, 1.0)
    }
}

pub fn draw(app: &mut App, p: &Painter) {
    // panel plate
    p.round_rect(PANEL_X, PANEL_Y, PANEL_W, PANEL_H, 0.035, col(C_PANEL, 0.97));
    p.round_lines(PANEL_X, PANEL_Y, PANEL_W, PANEL_H, 0.035, 1.0, col(C_BORDER, 0.9));
    // header
    p.rect(PANEL_X, PANEL_Y + 20.0, 3.0, 26.0, col(C_CYAN, 0.8));
    p.text(
        &app.fonts.semi,
        &format!("{} ·", ix::TELEMETRY.cn),
        PANEL_X + 18.0,
        PANEL_Y + 16.0,
        16.0,
        col(C_TEXT, 0.95),
    );
    p.text(
        &app.fonts.mono,
        ix::TRAINED.cn,
        PANEL_X + 18.0,
        PANEL_Y + 35.0,
        9.0,
        col(C_DIM, 0.95),
    );
    let blink = if (app.clock * 2.4).sin() > 0.0 { 1.0 } else { 0.4 };
    p.circle(PANEL_X + PANEL_W - 42.0, PANEL_Y + 22.0, 3.0, Color::new(0.34, 0.45, 0.29, blink));
    p.text(&app.fonts.semi, ix::P_LIVE.cn, PANEL_X + PANEL_W - 34.0, PANEL_Y + 17.0, 11.0, col(C_GREEN, 0.95));
    p.line(
        PANEL_X + 14.0,
        PANEL_Y + 46.0,
        PANEL_X + PANEL_W - 14.0,
        PANEL_Y + 46.0,
        1.0,
        col(C_BORDER, 0.85),
    );

    let max_kills = app.world.tanks.iter().map(|t| t.kills).max().unwrap_or(0);
    let shown = app.world.tanks.len().min(8);
    for i in 0..shown {
        draw_card(app, p, i, max_kills);
    }
    if app.world.tanks.len() > 8 {
        p.text_center(
            &app.fonts.semi,
            &format!("{} {}", ix::P_EXTRA.cn, app.world.tanks.len() - 8),
            PANEL_X + PANEL_W * 0.5,
            CARD_Y + 8.0 * (CARD_H + CARD_GAP) + 4.0,
            10.0,
            col(C_DIM, 0.9),
        );
    }

    // panel footer
    p.text(
        &app.fonts.semi,
        &format!(
            "{} 脑 · 每脑 {} 参 · {} 代",
            app.brains.len(),
            app.meta.params,
            app.meta.generations
        ),
        PANEL_X + 16.0,
        PANEL_Y + PANEL_H - 36.0,
        10.5,
        col(C_DIM, 1.0),
    );
    // live evolution strip (v8): generation + hidden-battle progress,
    // always visible in the telemetry footer
    if let Some(evo) = app.evolution.as_ref() {
        let gen = if app.dev.evolve_enabled {
            evo.generation
        } else {
            app.dev.evolve_start_gen
        };
        p.text(
            &app.fonts.semi,
            &format!("天演 {} 代 · {} 战", gen, evo.matches_done),
            PANEL_X + 16.0,
            PANEL_Y + PANEL_H - 58.0,
            10.5,
            col(C_GREEN, 1.0),
        );
        let bw = PANEL_W - 32.0;
        let prog = evo.match_progress();
        p.rect(PANEL_X + 16.0, PANEL_Y + PANEL_H - 44.0, bw, 3.0, col(0xE2DAC8, 1.0));
        p.rect(PANEL_X + 16.0, PANEL_Y + PANEL_H - 44.0, bw * prog, 3.0, col(C_GREEN, 0.85));
    }
    if let Some(w) = app.warden.as_ref() {
        p.text(
            &app.fonts.semi,
            &format!("{} {} · {:.0}µs/决", ix::WARDEN_CN, w.source, w.infer_us),
            PANEL_X + 16.0,
            PANEL_Y + PANEL_H - 21.0,
            10.5,
            warden_col(0.95),
        );
    }
    p.text_right(
        &app.fonts.mono,
        "60 HZ",
        PANEL_X + PANEL_W - 16.0,
        PANEL_Y + PANEL_H - 36.0,
        9.0,
        col(C_DIMMER, 0.95),
    );
}

fn draw_card(app: &mut App, p: &Painter, i: usize, max_kills: u32) {
    let r = card_rect(i);
    let id = wid::card(i);
    let t = &app.world.tanks[i];
    let c = tank_color(i);
    let focused = app.focus == Some(i);
    let alive = t.alive;
    let hov = app.ui.hovered(id);
    let press = app.ui.press_of(id);

    app.ui.reg(id, r);

    p.round_rect(r.x, r.y, r.w, r.h, 0.06, col(C_PANEL_2, if focused { 0.99 } else { 0.9 }));
    p.round_lines(
        r.x,
        r.y,
        r.w,
        r.h,
        0.06,
        if focused { 1.6 } else { 1.0 },
        if focused {
            col(C_CYAN, 0.8)
        } else if hov {
            col(C_CYAN, 0.4)
        } else {
            col(C_BORDER, 0.85)
        },
    );
    if press > 0.0 {
        p.round_rect(r.x, r.y, r.w, r.h, 0.06, Color::new(0.29, 0.44, 0.53, 0.10 * press));
    }
    // left accent bar in the unit's colour
    p.rect(
        r.x + 1.0,
        r.y + 8.0,
        3.0,
        r.h - 16.0,
        Color::new(c.r, c.g, c.b, if alive { 0.9 } else { 0.3 }),
    );
    // focus sheen along the card top
    if focused {
        p.line(r.x + 8.0, r.y + 1.0, r.x + r.w - 8.0, r.y + 1.0, 1.2, col(C_CYAN, 0.4));
    }

    if t.kills == max_kills && max_kills > 0 {
        // leader pennant — a small 朱红 flag
        p.tri(
            Vec2::new(r.x + r.w - 132.0, r.y + 10.0),
            Vec2::new(r.x + r.w - 132.0, r.y + 18.0),
            Vec2::new(r.x + r.w - 124.0, r.y + 14.0),
            col(C_ORANGE, 0.95),
        );
    }

    // callsign: CN lead, EN as the small gloss beside it
    p.text(
        &app.fonts.bold,
        ix::CALLSIGN_CN[i],
        r.x + 14.0,
        r.y + 6.0,
        16.0,
        Color::new(c.r, c.g, c.b, if alive { 1.0 } else { 0.5 }),
    );
    let nw = p.text_w(&app.fonts.bold, ix::CALLSIGN_CN[i], 16.0);
    p.text(
        &app.fonts.mono,
        CALLSIGNS[i],
        r.x + 18.0 + nw,
        r.y + 11.0,
        8.5,
        Color::new(c.r, c.g, c.b, if alive { 0.8 } else { 0.4 }),
    );
    let drv = app
        .drivers
        .get(i)
        .copied()
        .unwrap_or(crate::Driver::Hybrid)
        .label();
    p.text(
        &app.fonts.mono,
        &format!("NT-{:02} · {} {}", i + 1, drv.cn, drv.en),
        r.x + 20.0,
        r.y + 24.0,
        8.5,
        col(C_DIM, if alive { 0.95 } else { 0.4 }),
    );
    p.text_right(
        &app.fonts.mono,
        &format!("K {:02}  D {:02}", t.kills, t.deaths),
        r.x + r.w - 12.0,
        r.y + 6.0,
        11.0,
        col(C_TEXT, if alive { 0.92 } else { 0.45 }),
    );
    p.text_right(
        &app.fonts.mono,
        &format!("ACC {:>3.0}%  EV {:02}", t.accuracy() * 100.0, t.evades),
        r.x + r.w - 12.0,
        r.y + 21.0,
        8.5,
        col(C_DIM, if alive { 0.9 } else { 0.35 }),
    );

    // hull + reload + skill readiness
    let hx = r.x + 12.0;
    let hw = r.w - 24.0;
    let frac = (t.hp / app.world.tuning.tank_hp).clamp(0.0, 1.0);
    p.rect(hx, r.y + 30.0, hw, 4.4, col(0xD8CFBC, 0.95));
    p.rect(
        hx,
        r.y + 30.0,
        hw * frac,
        4.4,
        if alive { hp_col(frac) } else { col(0xBDB6A6, 0.6) },
    );
    // quarter ticks on the hull bar (reads like a real gauge)
    for k in 1..4 {
        p.rect(hx + hw * k as f32 * 0.25, r.y + 30.0, 1.0, 4.4, col(C_PANEL, 0.95));
    }
    let ready = 1.0 - (t.cooldown / app.world.tuning.fire_cooldown).clamp(0.0, 1.0);
    p.rect(
        hx,
        r.y + 36.6,
        hw * ready,
        1.4,
        Color::new(c.r, c.g, c.b, if alive { 0.5 } else { 0.2 }),
    );
    // skill cooldown micro-bars (dash/shield/repair/smoke/emp)
    {
        let pip_w = (hw - 4.0 * 2.0) / 5.0;
        for k in 0..5 {
            let px = hx + k as f32 * (pip_w + 2.0);
            let sready = t.skill_ready(k);
            p.rect(px, r.y + 39.5, pip_w, 1.4, col(0xD8CFBC, 0.9));
            let pip_col = [
                Color::new(0.60, 0.47, 0.24, 1.0),   // dash 缃黄
                Color::new(0.34, 0.45, 0.29, 1.0),   // shield 竹青
                Color::new(0.34, 0.45, 0.29, 1.0),   // repair 竹青
                Color::new(0.60, 0.56, 0.47, 1.0),   // smoke 素灰
                Color::new(0.63, 0.41, 0.23, 1.0),   // emp 赭
            ][k];
            p.rect(
                px,
                r.y + 39.5,
                pip_w * sready,
                1.4,
                Color::new(
                    pip_col.r * (0.4 + 0.6 * sready),
                    pip_col.g * (0.4 + 0.6 * sready),
                    pip_col.b * (0.4 + 0.6 * sready),
                    if alive { 0.8 } else { 0.3 },
                ),
            );
        }
    }

    // policy outputs
    let labels = ["THR", "STR", "TUR", "FIR", "DSH", "SHD", "REP", "SMK", "EMP"];
    let col_w = (hw - 8.0 * 1.5) / 9.0;
    for k in 0..OUTPUTS {
        let x = hx + k as f32 * (col_w + 1.5);
        p.text(&app.fonts.mono, labels[k], x, r.y + 43.5, 6.5, col(C_DIM, 0.8));
        let bar_y = r.y + 54.0;
        p.rect(x, bar_y, col_w, 3.4, col(0xD8CFBC, 0.85));
        let v = app.outputs[i][k].clamp(-1.0, 1.0);
        if k >= 3 {
            // boolean heads (fire + five skills): fill right from centre
            let vv = ((v + 1.0) * 0.5).clamp(0.0, 1.0);
            p.rect(x, bar_y, col_w * vv, 3.4, Color::new(c.r, c.g, c.b, 0.9));
        } else {
            let cx = x + col_w * 0.5;
            let half = col_w * 0.5 * v;
            if half >= 0.0 {
                p.rect(cx, bar_y, half, 3.4, Color::new(c.r, c.g, c.b, 0.9));
            } else {
                p.rect(cx + half, bar_y, -half, 3.4, col(C_RED, 0.85));
            }
            p.rect(cx, bar_y - 1.0, 1.0, 5.4, Color::new(0.2, 0.19, 0.17, 0.25));
        }
    }

    // hidden layer activation strip
    p.text(&app.fonts.mono, &format!("HIDDEN {}", HIDDEN), hx, r.y + 64.0, 7.5, col(C_DIMMER, 0.95));
    let cell_w = (hw - (HIDDEN as f32 - 1.0) * 0.9) / HIDDEN as f32;
    for j in 0..HIDDEN {
        let v = app.hidden[i][j];
        let a = v.abs().clamp(0.0, 1.0);
        // positive = 黛青, negative = 朱砂
        let color = if v >= 0.0 {
            Color::new(0.29, 0.44, 0.53, a * 0.9)
        } else {
            Color::new(0.64, 0.23, 0.20, a * 0.9)
        };
        p.rect(hx + j as f32 * (cell_w + 0.9), r.y + 73.0, cell_w, 10.0, color);
    }
    p.rect_lines(hx, r.y + 73.0, hw, 10.0, 0.8, col(C_BORDER, 0.6));

    if !alive {
        p.round_rect(
            r.x + 1.0,
            r.y + 1.0,
            r.w - 2.0,
            r.h - 2.0,
            0.06,
            Color::new(0.945, 0.93, 0.88, 0.72),
        );
        p.text_center(
            &app.fonts.semi,
            &format!("{} {:.1}s", "复起", t.respawn_timer.max(0.0)),
            r.x + r.w * 0.5,
            r.y + 28.0,
            13.0,
            col(C_RED, 0.95),
        );
        p.text_center(
            &app.fonts.mono,
            &format!("RESPAWN {:.1}s", t.respawn_timer.max(0.0)),
            r.x + r.w * 0.5,
            r.y + 44.0,
            8.0,
            col(C_DIM, 0.9),
        );
        let pct = t.respawn_bar();
        p.rect(r.x + 60.0, r.y + 56.0, r.w - 120.0, 2.0, col(0xD8CFBC, 0.9));
        p.rect(r.x + 60.0, r.y + 56.0, (r.w - 120.0) * pct, 2.0, col(C_RED, 0.8));
    }
}
