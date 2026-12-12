//! Top command bar. The v5 header exposed five actions; everything else
//! (camera, vision, grid, step, the console) was keyboard-only, which is
//! why the UI felt like buttons had "gone missing". The v6 cluster shows
//! nine always-interactive controls with hover glow and delayed tooltips,
//! each bound to the same action the matching hotkey triggers.

use macroquad::prelude::*;

use crate::theme::*;
use crate::App;

use super::widgets::*;

/// Right edge of the button cluster (leaves the round/clock block clear).
const CLUSTER_RIGHT: f32 = 1888.0;
/// Vertical placement inside the 96px header strip.
const BTN_Y: f32 = 28.0;

/// The whole command cluster as one pure geometry table — drawing, tooltips
/// and hit-testing all consume this exact list.
pub fn cluster() -> [(u16, Rect); 9] {
    let h = BTN_H;
    let y = BTN_Y;
    let g = 10.0;
    // left to right: deck, pilot, pause, step, speed, cam, vision, sound, restart
    let ids = [
        wid::DEV,
        wid::PILOT,
        wid::PAUSE,
        wid::STEP,
        wid::SPEED,
        wid::CAM,
        wid::VISION,
        wid::SOUND,
        wid::RESTART,
    ];
    let rw = [46.0, 106.0, 46.0, 46.0, 52.0, 46.0, 46.0, 46.0, 46.0];
    let total: f32 = rw.iter().sum::<f32>() + g * 8.0;
    let mut x = CLUSTER_RIGHT - total;
    let mut out = [(0u16, Rect::new(0.0, 0.0, 0.0, 0.0)); 9];
    for i in 0..9 {
        out[i] = (ids[i], Rect::new(x, y, rw[i], h));
        x += rw[i] + g;
    }
    out
}

/// Tooltip copy for a header control: (title, key hint).
pub fn tooltip(id: u16) -> Option<(&'static str, &'static str)> {
    use wid::*;
    Some(match id {
        DEV => ("CONTROL DECK", "` / TAB"),
        PILOT => ("PILOT FOCUSED TANK", "P · WASD + MOUSE"),
        PAUSE => ("PAUSE / RESUME", "SPACE"),
        STEP => ("FRAME STEP", "."),
        SPEED => ("SIM SPEED", "F"),
        CAM => ("CAMERA MODE", "Z"),
        VISION => ("VISION CONES", "V"),
        SOUND => ("AUDIO", "M"),
        RESTART => ("NEW MATCH", "R"),
        OV_RESUME => ("RESUME", "SPACE"),
        OV_RESTART => ("NEW MATCH", "R"),
        OV_DECK => ("CONTROL DECK", "` / TAB"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cluster_is_ordered_tight_and_clear_of_the_clock() {
        let c = cluster();
        // intended order: deck .. restart, restart flush against the right edge
        assert_eq!(c[0].0, wid::DEV, "deck toggle must open the cluster");
        assert_eq!(c[8].0, wid::RESTART);
        let (_, last) = c[8];
        assert!((last.x + last.w - CLUSTER_RIGHT).abs() < 0.5);
        // no overlaps, all inside the header strip, 10px rhythm
        for w in c.windows(2) {
            let (_, a) = w[0];
            let (_, b) = w[1];
            assert!(a.x + a.w + 10.0 <= b.x + 0.01);
        }
        for (_, r) in c {
            assert!(r.y >= 0.0 && r.y + r.h <= HEADER_H);
        }
        // the cluster must not collide with the round/clock block
        assert!(c[0].1.x > 1300.0);
    }
}

pub fn draw(app: &mut App, p: &Painter) {
    // header strip
    p.rect(0.0, 0.0, BASE_W, HEADER_H, col(0x05080F, 0.98));
    p.rect(0.0, HEADER_H - 1.0, BASE_W, 1.0, col(C_BORDER, 0.9));
    // logo mark
    p.rect(36.0, 24.0, 3.0, 48.0, col(C_CYAN, 0.9));
    p.text(&app.fonts.bold, "NEURAL TANK ARENA", 54.0, 18.0, 38.0, col(C_TEXT, 1.0));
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
    p.text(&app.fonts.semi, "NEURAL CORES", core_x, 24.0, 11.0, col(C_DIM, 0.9));
    p.text(&app.fonts.mono, "8 / 8 ONLINE", core_x, 40.0, 12.5, col(C_GREEN, 0.9));
    for i in 0..8 {
        let v = app.outputs[i].iter().fold(0.0f32, |a, b| a.max(b.abs()));
        let h = 4.0 + v * 18.0;
        let c = tank_color(i);
        p.rect(core_x + i as f32 * 14.0, 70.0 - h, 8.0, h, Color::new(c.r, c.g, c.b, 0.65));
        p.rect(core_x + i as f32 * 14.0, 70.0, 8.0, 1.0, Color::new(c.r, c.g, c.b, 0.2));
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
    let blink = if (app.clock * 2.0).sin() > -0.3 { 1.0 } else { 0.35 };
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
    let time_col = if t < 20.0 { col(C_RED, 1.0) } else { col(C_TEXT, 1.0) };
    p.text(&app.fonts.bold, &format!("{:02}:{:02}", mm, ss), sx, 32.0, 34.0, time_col);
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

    // ---- command cluster -------------------------------------------------
    let cluster = cluster();
    for (id, r) in cluster {
        let active = match id {
            wid::DEV => app.dev.open,
            wid::PILOT => app.player.is_some(),
            wid::PAUSE => app.paused,
            wid::VISION => app.dev.show_all_vision,
            _ => false,
        };
        app.ui.reg(id, r);
        btn_bg(app, p, id, r, active);
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        let c = col(C_TEXT, 0.9);
        match id {
            wid::DEV => icon_terminal(p, cx, cy, 18.0, col(C_CYAN, if app.dev.open { 0.95 } else { 0.8 })),
            wid::PILOT => {
                let txt = if app.player.is_some() { "RELEASE" } else { "PILOT" };
                p.text_center(&app.fonts.mono, txt, cx, cy - 7.0, 14.0, if app.player.is_some() { col(C_ORANGE, 0.98) } else { c });
            }
            wid::PAUSE => {
                if app.paused {
                    icon_play(p, cx, cy, 18.0, col(C_GREEN, 0.95));
                } else {
                    icon_pause(p, cx, cy, 18.0, c);
                }
            }
            wid::STEP => icon_step(p, cx, cy, 18.0, if app.paused { col(C_GREEN, 0.9) } else { c }),
            wid::SPEED => {
                let txt = format!("{:.2}x", app.speed);
                let hot = app.speed > 1.0;
                p.text_center(&app.fonts.mono, &txt, cx, cy - 7.0, 13.0, if hot { col(C_ORANGE, 0.95) } else { c });
            }
            wid::CAM => {
                let ccol = match app.camera.mode {
                    CamMode::Overview => col(C_TEXT, 0.85),
                    CamMode::Focus => col(C_CYAN, 0.9),
                    CamMode::Free => col(C_ORANGE, 0.9),
                };
                icon_cam(p, cx, cy, 18.0, ccol);
            }
            wid::VISION => icon_eye(p, cx, cy, 18.0, if app.dev.show_all_vision { col(C_CYAN, 0.95) } else { c }),
            wid::SOUND => icon_speaker(p, cx, cy, 18.0, app.sfx.as_ref().map(|s| s.enabled).unwrap_or(false)),
            wid::RESTART => icon_restart(p, cx, cy, 18.0, c),
            _ => {}
        }
    }
}
