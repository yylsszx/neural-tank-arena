use macroquad::prelude::*;
use tanksim::nn::{HIDDEN, OUTPUTS};
use tanksim::Vec2;

use crate::theme::*;
use crate::App;

pub fn pause_rect() -> Rect {
    Rect::new(1636.0, 28.0, 44.0, 40.0)
}
pub fn speed_rect() -> Rect {
    Rect::new(1688.0, 28.0, 54.0, 40.0)
}
pub fn sound_rect() -> Rect {
    Rect::new(1750.0, 28.0, 44.0, 40.0)
}
pub fn restart_rect() -> Rect {
    Rect::new(1802.0, 28.0, 70.0, 40.0)
}
/// PILOT button (possess / release the focused tank; finger-friendly).
pub fn pilot_rect() -> Rect {
    Rect::new(1520.0, 28.0, 104.0, 40.0)
}

/// True when the viewport cannot show the full 1920-wide design (tablets):
/// the side panel would be cut off, so HUD elements fold into the battle
/// view instead.
///
/// NOTE: with the Painter's min() letterbox the full design width is always
/// visible on any aspect ratio (wider/taller windows just get letterbox
/// bars), so this never triggers in practice. Kept as the hook for a future
/// portrait-first layout; the portrait case itself is handled by the rotate
/// hint instead.
pub fn compact(_p: &Painter) -> bool {
    false
}

pub fn card_rect(i: usize) -> Rect {
    Rect::new(
        CARD_X,
        CARD_Y + i as f32 * (CARD_H + CARD_GAP),
        CARD_W,
        CARD_H,
    )
}

fn hover(p: &Painter, r: Rect) -> bool {
    let (mx, my) = mouse_position();
    let x = (mx - p.ox) / p.s;
    let y = (my - p.oy) / p.s;
    x >= r.x && y >= r.y && x <= r.x + r.w && y <= r.y + r.h
}

pub fn draw_hud(app: &App, p: &Painter) {
    // Portrait screens: the battle is landscape-first; ask for a turn
    // rather than rendering a cramped sliver of the battlefield.
    let aspect = screen_width() / screen_height().max(1.0);
    if aspect < 0.95 && app.started {
        draw_rotate_hint(app, p);
        return;
    }
    draw_header(app, p);
    draw_panel(app, p);
    draw_footer(app, p);
}

/// Rotate-device hint for portrait viewports (tablets held upright).
fn draw_rotate_hint(app: &App, p: &Painter) {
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
    p.text_center(
        &app.fonts.bold,
        "ROTATE TO LANDSCAPE",
        cx,
        cy + r + 66.0,
        34.0,
        col(C_TEXT, 0.95),
    );
    p.text_center(
        &app.fonts.mono,
        "THE BATTLEFIELD IS WIDE · TURN YOUR DEVICE SIDEWAYS",
        cx,
        cy + r + 106.0,
        11.0,
        col(C_DIM, 0.9),
    );
}

fn draw_header(app: &App, p: &Painter) {
    p.rect(0.0, 0.0, BASE_W, HEADER_H, col(0x05080F, 0.98));
    p.rect(0.0, HEADER_H - 1.0, BASE_W, 1.0, col(C_BORDER, 0.9));
    p.rect(36.0, 24.0, 3.0, 48.0, col(C_CYAN, 0.9));
    p.text(
        &app.fonts.bold,
        "NEURAL TANK ARENA",
        54.0,
        18.0,
        38.0,
        col(C_TEXT, 1.0),
    );
    p.text(
        &app.fonts.mono,
        "AUTONOMOUS ARMORED DIVISION // 8 INDEPENDENT POLICIES",
        56.0,
        64.0,
        10.0,
        col(C_DIM, 0.95),
    );

    // neural-core heartbeat block
    let core_x = 760.0;
    p.text(
        &app.fonts.semi,
        "NEURAL CORES",
        core_x,
        24.0,
        11.0,
        col(C_DIM, 0.9),
    );
    p.text(
        &app.fonts.mono,
        "8 / 8 ONLINE",
        core_x,
        40.0,
        12.5,
        col(C_GREEN, 0.9),
    );
    for i in 0..8 {
        let v = app.outputs[i].iter().fold(0.0f32, |a, b| a.max(b.abs()));
        let h = 4.0 + v * 18.0;
        let c = tank_color(i);
        p.rect(
            core_x + i as f32 * 14.0,
            70.0 - h,
            8.0,
            h,
            Color::new(c.r, c.g, c.b, 0.65),
        );
        p.rect(
            core_x + i as f32 * 14.0,
            70.0,
            8.0,
            1.0,
            Color::new(c.r, c.g, c.b, 0.2),
        );
    }

    // round + clock
    let sx = 1040.0;
    p.text(
        &app.fonts.semi,
        &format!("ROUND {:02}", app.world.round),
        sx,
        16.0,
        11.0,
        col(C_DIM, 0.9),
    );
    let state = if app.world.round_over.is_some() {
        ("SECTOR CLOSED", col(C_ORANGE, 0.95))
    } else if app.paused {
        ("PAUSED", col(C_ORANGE, 0.95))
    } else {
        ("LIVE", col(C_GREEN, 0.95))
    };
    let blink = if (app.clock * 2.0).sin() > -0.3 {
        1.0
    } else {
        0.35
    };
    p.circle(
        sx + 138.0,
        21.0,
        3.0,
        Color::new(state.1.r, state.1.g, state.1.b, blink),
    );
    p.text(&app.fonts.mono, state.0, sx + 146.0, 16.0, 9.0, state.1);

    let t = app.world.round_time.max(0.0);
    let mm = (t as u32) / 60;
    let ss = (t as u32) % 60;
    let time_col = if t < 20.0 {
        col(C_RED, 1.0)
    } else {
        col(C_TEXT, 1.0)
    };
    p.text(
        &app.fonts.bold,
        &format!("{:02}:{:02}", mm, ss),
        sx,
        32.0,
        34.0,
        time_col,
    );
    p.text(
        &app.fonts.mono,
        &format!("FIRST TO {} KILLS", app.world.target_kills),
        sx,
        72.0,
        9.5,
        col(C_DIM, 0.9),
    );
    p.text(
        &app.fonts.mono,
        &format!("SECTOR {:04X}", (app.world.map_seed & 0xFFFF) as u16),
        sx + 130.0,
        72.0,
        9.5,
        col(C_DIMMER, 0.9),
    );

    // live perf readout (toggle in the dev console; AUTO tier is resolved
    // from the measured framerate so the chip doubles as proof the
    // quality governor is working)
    if app.dev.show_fps {
        let tier = ["HIGH", "BALANCED", "LITE"][app.dev.resolved as usize % 3];
        p.text_right(
            &app.fonts.mono,
            &format!("{:.0} FPS", app.fps),
            1894.0,
            26.0,
            13.0,
            col(C_TEXT, 0.92),
        );
        p.text_right(
            &app.fonts.mono,
            &format!("FX {}  ·  EVO {}/F", tier, crate::evo_budget(app)),
            1894.0,
            46.0,
            8.0,
            col(C_DIM, 0.9),
        );
    }

    // buttons
    for (rect, icon, active) in [
        (
            pilot_rect(),
            Icon::Text(if app.player.is_some() {
                "RELEASE".to_string()
            } else {
                "PILOT".to_string()
            }),
            app.player.is_some(),
        ),
        (pause_rect(), Icon::Pause(app.paused), app.paused),
        (
            speed_rect(),
            Icon::Text(format!("{:.2}×", app.speed)),
            app.speed > 1.0,
        ),
        (
            sound_rect(),
            Icon::Sound(app.sfx.as_ref().map(|s| s.enabled).unwrap_or(false)),
            false,
        ),
        (restart_rect(), Icon::Restart, false),
    ] {
        draw_button(app, p, rect, icon, active, hover(p, rect));
    }
}

enum Icon {
    Pause(bool),
    Text(String),
    Sound(bool),
    Restart,
}

fn draw_button(app: &App, p: &Painter, r: Rect, icon: Icon, active: bool, hovered: bool) {
    let bg = if active {
        col(0x123242, 0.95)
    } else if hovered {
        col(0x152234, 0.95)
    } else {
        col(0x0C1523, 0.9)
    };
    let border = if active {
        col(C_CYAN, 0.55)
    } else if hovered {
        col(C_CYAN, 0.35)
    } else {
        col(C_BORDER, 0.9)
    };
    p.round_rect(r.x, r.y, r.w, r.h, 0.22, bg);
    p.round_lines(r.x, r.y, r.w, r.h, 0.22, 1.0, border);
    let cx = r.x + r.w * 0.5;
    let cy = r.y + r.h * 0.5;
    match icon {
        Icon::Pause(paused) => {
            let c = col(C_TEXT, 0.9);
            if paused {
                p.tri(
                    Vec2::new(cx - 4.0, cy - 7.0),
                    Vec2::new(cx + 7.0, cy),
                    Vec2::new(cx - 4.0, cy + 7.0),
                    c,
                );
            } else {
                p.rect(cx - 5.0, cy - 7.0, 3.5, 14.0, c);
                p.rect(cx + 1.5, cy - 7.0, 3.5, 14.0, c);
            }
        }
        Icon::Text(txt) => {
            p.text_center(&app.fonts.mono, &txt, cx, cy - 7.0, 14.0, col(C_TEXT, 0.9));
        }
        Icon::Sound(on) => {
            let c = if on {
                col(C_CYAN, 0.9)
            } else {
                col(C_DIMMER, 0.9)
            };
            p.tri(
                Vec2::new(cx - 7.0, cy - 4.0),
                Vec2::new(cx - 2.0, cy - 4.0),
                Vec2::new(cx - 2.0, cy + 7.0),
                c,
            );
            p.rect(cx - 8.0, cy - 4.0, 2.0, 11.0, c);
            p.line(cx + 1.0, cy, cx + 5.0, cy - 5.0, 1.2, c);
            p.line(cx + 1.0, cy, cx + 5.0, cy + 5.0, 1.2, c);
            if !on {
                p.line(cx - 8.0, cy - 8.0, cx + 8.0, cy + 8.0, 1.4, col(C_RED, 0.8));
            }
        }
        Icon::Restart => {
            let c = col(C_TEXT, 0.85);
            for k in 0..5 {
                let a0 = -1.9 + k as f32 * 0.62;
                let a1 = a0 + 0.38;
                p.line(
                    cx + a0.cos() * 7.0,
                    cy + a0.sin() * 7.0,
                    cx + a1.cos() * 7.0,
                    cy + a1.sin() * 7.0,
                    1.6,
                    c,
                );
            }
            p.tri(
                Vec2::new(cx + 7.0, cy - 3.0),
                Vec2::new(cx + 7.0, cy + 5.0),
                Vec2::new(cx + 1.0, cy + 1.0),
                c,
            );
        }
    }
}

fn draw_panel(app: &App, p: &Painter) {
    // The Painter letterboxes the 1920x1080 design into any window, so the
    // side panel is always fully visible (even on tablets); only portrait
    // viewports get the rotate hint instead.
    let _ = compact(p);
    p.round_rect(
        PANEL_X,
        PANEL_Y,
        PANEL_W,
        PANEL_H,
        0.035,
        col(C_PANEL, 0.94),
    );
    p.round_lines(
        PANEL_X,
        PANEL_Y,
        PANEL_W,
        PANEL_H,
        0.035,
        1.0,
        col(C_BORDER, 0.85),
    );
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
    let blink = if (app.clock * 2.4).sin() > 0.0 {
        1.0
    } else {
        0.35
    };
    p.circle(
        PANEL_X + PANEL_W - 42.0,
        PANEL_Y + 22.0,
        3.0,
        Color::new(0.3, 1.0, 0.6, blink),
    );
    p.text(
        &app.fonts.mono,
        "LIVE",
        PANEL_X + PANEL_W - 34.0,
        PANEL_Y + 18.0,
        9.5,
        col(C_GREEN, 0.9),
    );
    p.line(
        PANEL_X + 14.0,
        PANEL_Y + 44.0,
        PANEL_X + PANEL_W - 14.0,
        PANEL_Y + 44.0,
        1.0,
        col(C_BORDER, 0.8),
    );

    let max_kills = app.world.tanks.iter().map(|t| t.kills).max().unwrap_or(0);
    // The panel fits ten stacked cards; extra spawns are folded into the count.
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
    // Warden model provenance line (click it in the dev console for more).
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

fn draw_card(app: &App, p: &Painter, i: usize, max_kills: u32) {
    let r = card_rect(i);
    let t = &app.world.tanks[i];
    let c = tank_color(i);
    let focused = app.focus == Some(i);
    let alive = t.alive;

    p.round_rect(
        r.x,
        r.y,
        r.w,
        r.h,
        0.06,
        col(C_PANEL_2, if focused { 0.98 } else { 0.82 }),
    );
    p.round_lines(
        r.x,
        r.y,
        r.w,
        r.h,
        0.06,
        if focused { 1.6 } else { 1.0 },
        if focused {
            col(C_CYAN, 0.7)
        } else {
            col(C_BORDER, 0.75)
        },
    );
    p.rect(
        r.x + 1.0,
        r.y + 8.0,
        3.0,
        r.h - 16.0,
        Color::new(c.r, c.g, c.b, if alive { 0.9 } else { 0.25 }),
    );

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

    // health + reload + skill readiness
    let hx = r.x + 12.0;
    let hw = r.w - 24.0;
    let frac = (t.hp / app.world.tuning.tank_hp).clamp(0.0, 1.0);
    p.rect(hx, r.y + 30.0, hw, 4.4, Color::new(0.0, 0.0, 0.0, 0.55));
    p.rect(
        hx,
        r.y + 30.0,
        hw * frac,
        4.4,
        if alive {
            hp_col(frac)
        } else {
            col(0x333944, 0.5)
        },
    );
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
            let base = Color::new(0.0, 0.0, 0.0, 0.5);
            p.rect(px, r.y + 39.5, pip_w, 1.4, base);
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
        p.text(
            &app.fonts.mono,
            labels[k],
            x,
            r.y + 43.5,
            6.5,
            col(C_DIM, 0.75),
        );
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
    let hidden_label = format!("HIDDEN {}", HIDDEN);
    p.text(
        &app.fonts.mono,
        &hidden_label,
        hx,
        r.y + 64.0,
        7.0,
        col(C_DIMMER, 0.85),
    );
    let cell_w = (hw - (HIDDEN as f32 - 1.0) * 0.9) / HIDDEN as f32;
    for j in 0..HIDDEN {
        let v = app.hidden[i][j];
        let a = v.abs().clamp(0.0, 1.0);
        let color = if v >= 0.0 {
            Color::new(0.23, 0.91, 1.0, a * 0.9)
        } else {
            Color::new(1.0, 0.36, 0.62, a * 0.9)
        };
        p.rect(
            hx + j as f32 * (cell_w + 0.9),
            r.y + 73.0,
            cell_w,
            10.0,
            color,
        );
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
        let label = format!("RESPAWN  {:.1}s", t.respawn_timer.max(0.0));
        p.text_center(
            &app.fonts.mono,
            &label,
            r.x + r.w * 0.5,
            r.y + 32.0,
            10.0,
            col(C_RED, 0.95),
        );
        let pct = t.respawn_bar();
        p.rect(
            r.x + 60.0,
            r.y + 49.0,
            r.w - 120.0,
            2.0,
            Color::new(0.0, 0.0, 0.0, 0.6),
        );
        p.rect(
            r.x + 60.0,
            r.y + 49.0,
            (r.w - 120.0) * pct,
            2.0,
            col(C_RED, 0.7),
        );
    }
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

/// Tablet mini-card strip: eight compact chips along the bottom of the
/// battle view (callsign, hp bar, kills), plus the Warden status tail.
fn draw_footer(app: &App, p: &Painter) {
    p.rect(0.0, FOOTER_Y, BASE_W, BASE_H - FOOTER_Y, col(0x05080F, 0.8));
    p.line(
        32.0,
        FOOTER_Y,
        BASE_W - 32.0,
        FOOTER_Y,
        1.0,
        col(C_BORDER, 0.5),
    );
    p.text(
        &app.fonts.mono,
        "1-8 INSPECT  ·  ` / TAB DEV CONSOLE  ·  P PILOT  ·  Z CAMERA  ·  SPACE PAUSE  ·  F SPEED  ·  R RESTART  ·  M AUDIO",
        32.0,
        FOOTER_Y + 18.0,
        9.5,
        col(C_DIM, 0.9),
    );
    let right = format!(
        "RUST/WASM  ·  5 TERRAIN ARCHETYPES  ·  94-INPUT POLICIES  ·  LIVE EVOLUTION READY  ·  {} FPS",
        app.fps as u32
    );
    p.text_right(
        &app.fonts.mono,
        &right,
        BASE_W - 32.0,
        FOOTER_Y + 18.0,
        9.5,
        col(C_DIMMER, 0.9),
    );
}

pub fn draw_pause_overlay(app: &App, p: &Painter) {
    p.rect(
        ARENA_X,
        ARENA_Y,
        ARENA_W,
        ARENA_H,
        Color::new(0.01, 0.02, 0.04, 0.62),
    );
    let cx = ARENA_X + ARENA_W * 0.5;
    let cy = ARENA_Y + ARENA_H * 0.46;
    p.rect(cx - 7.0, cy - 80.0, 5.0, 26.0, col(C_CYAN, 0.9));
    p.rect(cx + 2.0, cy - 80.0, 5.0, 26.0, col(C_CYAN, 0.9));
    p.text_center(
        &app.fonts.bold,
        "SIMULATION PAUSED",
        cx,
        cy - 32.0,
        36.0,
        col(C_TEXT, 0.96),
    );
    p.text_center(
        &app.fonts.mono,
        "PRESS SPACE TO RESUME",
        cx,
        cy + 26.0,
        11.0,
        col(C_DIM, 0.9),
    );
}

pub fn draw_intro(app: &App, p: &Painter) {
    p.rect(0.0, 0.0, BASE_W, BASE_H, Color::new(0.01, 0.02, 0.035, 0.9));
    // decorative neural graph
    let mut nodes = [(0.0f32, 0.0f32); 16];
    for (i, n) in nodes.iter_mut().enumerate() {
        let a = i as f32 * 2.399;
        let rx = 470.0 + (i as f32 * 37.0) % 980.0;
        let ry = 190.0 + (i as f32 * 53.0) % 500.0;
        let _ = a;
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
        p.circle(
            n.0,
            n.1,
            1.7,
            Color::new(0.23, 0.9, 1.0, 0.12 + pulse * 0.2),
        );
    }

    let cx = BASE_W * 0.5;
    p.text_center(
        &app.fonts.mono,
        "TACTICAL NEURAL SIMULATION",
        cx,
        218.0,
        12.0,
        col(C_CYAN, 0.8),
    );
    p.text_center(
        &app.fonts.bold,
        "NEURAL TANK ARENA",
        cx,
        246.0,
        72.0,
        col(C_TEXT, 1.0),
    );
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
        p.rect(
            x + 1.0,
            y + 10.0,
            3.0,
            chip_h - 20.0,
            Color::new(c.r, c.g, c.b, 0.9),
        );
        p.text(
            &app.fonts.semi,
            CALLSIGNS[i],
            x + 16.0,
            y + 10.0,
            18.0,
            Color::new(c.r, c.g, c.b, 1.0),
        );
        p.text(
            &app.fonts.mono,
            &format!("NT-{:02} · POLICY {:02}", i + 1, i + 1),
            x + 16.0,
            y + 33.0,
            8.5,
            col(C_DIM, 0.9),
        );
        p.circle(
            x + chip_w - 18.0,
            y + 18.0,
            3.0,
            Color::new(c.r, c.g, c.b, 0.8),
        );
    }

    // metrics
    let metrics = [
        (format!("{}", app.brains.len()), "INDEPENDENT MODELS"),
        (format!("{}", app.meta.params), "PARAMETERS EACH"),
        (format!("{}", app.meta.generations), "PPO ITERS"),
        (
            app.warden
                .as_ref()
                .map(|_| "1".to_string())
                .unwrap_or_else(|| "0".to_string()),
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
            if label.starts_with("CLOUD") {
                warden_col(0.95)
            } else {
                col(C_TEXT, 0.95)
            },
        );
        p.text_center(
            &app.fonts.mono,
            label,
            x + mw * 0.5,
            642.0,
            8.5,
            col(C_DIM, 0.9),
        );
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
    p.text_center(
        &app.fonts.bold,
        "CLICK TO DEPLOY",
        cx,
        by + 12.0,
        27.0,
        col(C_TEXT, 1.0),
    );
    p.text_center(
        &app.fonts.mono,
        "TAP  /  CLICK  /  SPACE",
        cx,
        by + 44.0,
        8.5,
        col(C_DIM, 0.9),
    );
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
        "AUDIO LINK ACTIVATES ON DEPLOY",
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
