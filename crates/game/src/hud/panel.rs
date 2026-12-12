//! Right-hand telemetry panel: one refined card per fielded policy —
//! callsign, K/D, accuracy, hull integrity, reload, five skill pips, the
//! nine live policy outputs and the hidden-layer activation strip. Cards
//! are click-to-inspect (registered widgets, same geometry drawn + hit).

use macroquad::prelude::*;
use tanksim::nn::{HIDDEN, OUTPUTS};
use tanksim::Vec2;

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
    p.round_rect(PANEL_X, PANEL_Y, PANEL_W, PANEL_H, 0.035, col(C_PANEL, 0.94));
    p.round_lines(PANEL_X, PANEL_Y, PANEL_W, PANEL_H, 0.035, 1.0, col(C_BORDER, 0.85));
    // header
    p.rect(PANEL_X, PANEL_Y + 20.0, 3.0, 26.0, col(C_CYAN, 0.75));
    p.text(
        &app.fonts.semi,
        "MODEL TELEMETRY",
        PANEL_X + 18.0,
        PANEL_Y + 16.0,
        15.0,
        col(C_TEXT, 0.95),
    );
    p.text(
        &app.fonts.mono,
        "LEAGUE PPO TRAINED",
        PANEL_X + 18.0,
        PANEL_Y + 34.0,
        8.5,
        col(C_DIM, 0.85),
    );
    let blink = if (app.clock * 2.4).sin() > 0.0 { 1.0 } else { 0.35 };
    p.circle(PANEL_X + PANEL_W - 42.0, PANEL_Y + 22.0, 3.0, Color::new(0.3, 1.0, 0.6, blink));
    p.text(&app.fonts.mono, "LIVE", PANEL_X + PANEL_W - 34.0, PANEL_Y + 18.0, 9.5, col(C_GREEN, 0.9));
    p.line(
        PANEL_X + 14.0,
        PANEL_Y + 44.0,
        PANEL_X + PANEL_W - 14.0,
        PANEL_Y + 44.0,
        1.0,
        col(C_BORDER, 0.8),
    );

    let max_kills = app.world.tanks.iter().map(|t| t.kills).max().unwrap_or(0);
    let shown = app.world.tanks.len().min(8);
    for i in 0..shown {
        draw_card(app, p, i, max_kills);
    }
    if app.world.tanks.len() > 8 {
        p.text_center(
            &app.fonts.mono,
            &format!("+ {} EXTRA UNITS DEPLOYED", app.world.tanks.len() - 8),
            PANEL_X + PANEL_W * 0.5,
            CARD_Y + 8.0 * (CARD_H + CARD_GAP) + 4.0,
            9.0,
            col(C_DIM, 0.9),
        );
    }

    // panel footer
    p.text(
        &app.fonts.mono,
        &format!(
            "{} MODELS · {} PARAMS EACH · {} GEN",
            app.brains.len(),
            app.meta.params,
            app.meta.generations
        ),
        PANEL_X + 16.0,
        PANEL_Y + PANEL_H - 34.0,
        8.5,
        col(C_DIMMER, 0.95),
    );
    if let Some(w) = app.warden.as_ref() {
        p.text(
            &app.fonts.mono,
            &format!("WARDEN {} · {:.0}µs/dec", w.source, w.infer_us),
            PANEL_X + 16.0,
            PANEL_Y + PANEL_H - 21.0,
            8.5,
            warden_col(0.9),
        );
    }
    p.text_right(
        &app.fonts.mono,
        "60 HZ",
        PANEL_X + PANEL_W - 16.0,
        PANEL_Y + PANEL_H - 34.0,
        8.5,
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

    p.round_rect(r.x, r.y, r.w, r.h, 0.06, col(C_PANEL_2, if focused { 0.98 } else { 0.82 }));
    p.round_lines(
        r.x,
        r.y,
        r.w,
        r.h,
        0.06,
        if focused { 1.6 } else { 1.0 },
        if focused {
            col(C_CYAN, 0.7)
        } else if hov {
            col(C_CYAN, 0.35)
        } else {
            col(C_BORDER, 0.75)
        },
    );
    if press > 0.0 {
        p.round_rect(r.x, r.y, r.w, r.h, 0.06, Color::new(0.62, 0.92, 1.0, 0.10 * press));
    }
    // left accent bar in the unit's colour
    p.rect(
        r.x + 1.0,
        r.y + 8.0,
        3.0,
        r.h - 16.0,
        Color::new(c.r, c.g, c.b, if alive { 0.9 } else { 0.25 }),
    );
    // focus sheen along the card top
    if focused {
        p.line(r.x + 8.0, r.y + 1.0, r.x + r.w - 8.0, r.y + 1.0, 1.2, col(C_CYAN, 0.35));
    }

    if t.kills == max_kills && max_kills > 0 {
        p.tri(
            Vec2::new(r.x + r.w - 126.0, r.y + 9.0),
            Vec2::new(r.x + r.w - 117.0, r.y + 9.0),
            Vec2::new(r.x + r.w - 121.5, r.y + 2.0),
            col(C_ORANGE, 0.95),
        );
    }

    p.text(
        &app.fonts.semi,
        CALLSIGNS[i],
        r.x + 14.0,
        r.y + 6.0,
        16.0,
        Color::new(c.r, c.g, c.b, if alive { 1.0 } else { 0.5 }),
    );
    let nw = p.text_w(&app.fonts.semi, CALLSIGNS[i], 16.0);
    p.text(
        &app.fonts.mono,
        &format!("NT-{:02}", i + 1),
        r.x + 20.0 + nw,
        r.y + 10.0,
        8.5,
        col(C_DIM, if alive { 0.9 } else { 0.4 }),
    );
    p.text_right(
        &app.fonts.mono,
        &format!("K {:02}  D {:02}", t.kills, t.deaths),
        r.x + r.w - 12.0,
        r.y + 6.0,
        10.5,
        Color::new(0.85, 0.9, 1.0, if alive { 0.9 } else { 0.45 }),
    );
    p.text_right(
        &app.fonts.mono,
        &format!("ACC {:>3.0}%  EV {:02}", t.accuracy() * 100.0, t.evades),
        r.x + r.w - 12.0,
        r.y + 20.0,
        8.0,
        col(C_DIM, if alive { 0.8 } else { 0.35 }),
    );

    // hull + reload + skill readiness
    let hx = r.x + 12.0;
    let hw = r.w - 24.0;
    let frac = (t.hp / app.world.tuning.tank_hp).clamp(0.0, 1.0);
    p.rect(hx, r.y + 30.0, hw, 4.4, Color::new(0.0, 0.0, 0.0, 0.55));
    p.rect(
        hx,
        r.y + 30.0,
        hw * frac,
        4.4,
        if alive { hp_col(frac) } else { col(0x333944, 0.5) },
    );
    // quarter ticks on the hull bar (reads like a real gauge)
    for k in 1..4 {
        p.rect(hx + hw * k as f32 * 0.25, r.y + 30.0, 1.0, 4.4, Color::new(0.0, 0.0, 0.0, 0.35));
    }
    let ready = 1.0 - (t.cooldown / app.world.tuning.fire_cooldown).clamp(0.0, 1.0);
    p.rect(
        hx,
        r.y + 36.6,
        hw * ready,
        1.4,
        Color::new(c.r, c.g, c.b, if alive { 0.45 } else { 0.18 }),
    );
    // skill cooldown micro-bars (dash/shield/repair/smoke/emp)
    {
        let pip_w = (hw - 4.0 * 2.0) / 5.0;
        for k in 0..5 {
            let px = hx + k as f32 * (pip_w + 2.0);
            let sready = t.skill_ready(k);
            p.rect(px, r.y + 39.5, pip_w, 1.4, Color::new(0.0, 0.0, 0.0, 0.5));
            let pip_col = [
                Color::new(1.0, 0.92, 0.5, 1.0),
                Color::new(0.42, 1.0, 0.66, 1.0),
                Color::new(0.42, 1.0, 0.66, 1.0),
                Color::new(0.75, 0.8, 0.9, 1.0),
                Color::new(1.0, 0.68, 0.3, 1.0),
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
                    if alive { 0.75 } else { 0.25 },
                ),
            );
        }
    }

    // policy outputs
    let labels = ["THR", "STR", "TUR", "FIR", "DSH", "SHD", "REP", "SMK", "EMP"];
    let col_w = (hw - 8.0 * 1.5) / 9.0;
    for k in 0..OUTPUTS {
        let x = hx + k as f32 * (col_w + 1.5);
        p.text(&app.fonts.mono, labels[k], x, r.y + 43.5, 6.5, col(C_DIM, 0.75));
        let bar_y = r.y + 54.0;
        p.rect(x, bar_y, col_w, 3.4, Color::new(0.0, 0.0, 0.0, 0.5));
        let v = app.outputs[i][k].clamp(-1.0, 1.0);
        if k >= 3 {
            // boolean heads (fire + five skills): fill right from centre
            let vv = ((v + 1.0) * 0.5).clamp(0.0, 1.0);
            p.rect(x, bar_y, col_w * vv, 3.4, Color::new(c.r, c.g, c.b, 0.85));
        } else {
            let cx = x + col_w * 0.5;
            let half = col_w * 0.5 * v;
            if half >= 0.0 {
                p.rect(cx, bar_y, half, 3.4, Color::new(c.r, c.g, c.b, 0.85));
            } else {
                p.rect(cx + half, bar_y, -half, 3.4, col(C_RED, 0.8));
            }
            p.rect(cx, bar_y - 1.0, 1.0, 5.4, Color::new(1.0, 1.0, 1.0, 0.14));
        }
    }

    // hidden layer activation strip
    p.text(&app.fonts.mono, &format!("HIDDEN {}", HIDDEN), hx, r.y + 64.0, 7.0, col(C_DIMMER, 0.85));
    let cell_w = (hw - (HIDDEN as f32 - 1.0) * 0.9) / HIDDEN as f32;
    for j in 0..HIDDEN {
        let v = app.hidden[i][j];
        let a = v.abs().clamp(0.0, 1.0);
        let color = if v >= 0.0 {
            Color::new(0.23, 0.91, 1.0, a * 0.9)
        } else {
            Color::new(1.0, 0.36, 0.62, a * 0.9)
        };
        p.rect(hx + j as f32 * (cell_w + 0.9), r.y + 73.0, cell_w, 10.0, color);
    }
    p.rect_lines(hx, r.y + 73.0, hw, 10.0, 0.8, col(C_BORDER, 0.5));

    if !alive {
        p.round_rect(
            r.x + 1.0,
            r.y + 1.0,
            r.w - 2.0,
            r.h - 2.0,
            0.06,
            Color::new(0.02, 0.03, 0.05, 0.55),
        );
        p.text_center(
            &app.fonts.mono,
            &format!("RESPAWN  {:.1}s", t.respawn_timer.max(0.0)),
            r.x + r.w * 0.5,
            r.y + 32.0,
            10.0,
            col(C_RED, 0.95),
        );
        let pct = t.respawn_bar();
        p.rect(r.x + 60.0, r.y + 49.0, r.w - 120.0, 2.0, Color::new(0.0, 0.0, 0.0, 0.6));
        p.rect(r.x + 60.0, r.y + 49.0, (r.w - 120.0) * pct, 2.0, col(C_RED, 0.7));
    }
}
