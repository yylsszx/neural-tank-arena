//! Top command bar 指令横幅 — bilingual classical chrome.
//!
//! The v5 header exposed five actions; everything else was keyboard-only.
//! v6 added the nine-control cluster. v7 keeps the geometry discipline and
//! re-voices it: 神经演武场 as the lead title, EN as the caption, ink on
//! paper, 黛青 hover states, bilingual tooltips.

use macroquad::prelude::*;

use crate::i18n as ix;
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

/// Tooltip copy for a header control: (CN lead, EN caption, key hint).
pub fn tooltip(id: u16) -> Option<(&'static str, &'static str, &'static str)> {
    use wid::*;
    Some(match id {
        DEV => (ix::T_DEV.cn, ix::T_DEV.en, "` / TAB"),
        PILOT => (ix::T_PILOT.cn, ix::T_PILOT.en, "P · WASD + 鼠标"),
        PAUSE => (ix::T_PAUSE.cn, ix::T_PAUSE.en, "SPACE 空格"),
        STEP => (ix::T_STEP.cn, ix::T_STEP.en, ". 句点"),
        SPEED => (ix::T_SPEED.cn, ix::T_SPEED.en, "F"),
        CAM => (ix::T_CAM.cn, ix::T_CAM.en, "Z"),
        VISION => (ix::T_VISION.cn, ix::T_VISION.en, "V"),
        SOUND => (ix::T_SOUND.cn, ix::T_SOUND.en, "M"),
        RESTART => (ix::T_RESTART.cn, ix::T_RESTART.en, "R"),
        OV_RESUME => (ix::O_RESUME.cn, ix::O_RESUME.en, "SPACE 空格"),
        OV_RESTART => (ix::O_RESTART.cn, ix::O_RESTART.en, "R"),
        OV_DECK => (ix::T_DEV.cn, ix::T_DEV.en, "` / TAB"),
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
    // header strip: paper band with a hairline seam
    p.rect(0.0, 0.0, BASE_W, HEADER_H, col(C_PANEL, 0.99));
    p.rect(0.0, HEADER_H - 1.0, BASE_W, 1.0, col(C_BORDER, 1.0));

    // ---- identity block: 朱红 seal mark + bilingual title ----------------
    p.rect(36.0, 22.0, 6.0, 52.0, col(C_RED, 0.85));
    p.text(&app.fonts.bold, ix::TITLE.cn, 54.0, 14.0, 36.0, col(C_TEXT, 1.0));
    p.text(&app.fonts.mono,
        ix::TITLE.en,
        56.0,
        58.0,
        11.0,
        col(C_DIM, 0.98),
    );
    let tw = p.text_w(&app.fonts.mono, ix::TITLE.en, 11.0);
    p.text(
        &app.fonts.semi,
        &format!(" — {}", ix::SUBTITLE.cn),
        56.0 + tw + 8.0,
        58.0,
        11.5,
        col(C_DIM, 0.98),
    );

    // ---- neural-core heartbeat block --------------------------------------
    let core_x = 760.0;
    p.text(&app.fonts.semi, &format!("{} ·", ix::CORES.cn), core_x, 22.0, 12.0, col(C_DIM, 0.95));
    p.text(
        &app.fonts.mono,
        ix::CORES_ONLINE.cn,
        core_x,
        40.0,
        13.0,
        col(C_GREEN, 0.95),
    );
    p.text(
        &app.fonts.mono,
        ix::CORES_ONLINE.en,
        core_x + 76.0,
        41.0,
        8.5,
        col(C_DIM, 0.95),
    );
    for i in 0..8 {
        let v = app.outputs[i].iter().fold(0.0f32, |a, b| a.max(b.abs()));
        let h = 4.0 + v * 18.0;
        let c = tank_color(i);
        p.rect(core_x + i as f32 * 14.0, 70.0 - h, 8.0, h, Color::new(c.r, c.g, c.b, 0.75));
        p.rect(core_x + i as f32 * 14.0, 70.0, 8.0, 1.0, Color::new(c.r, c.g, c.b, 0.3));
    }

    // ---- round + clock ------------------------------------------------------
    let sx = 1040.0;
    p.text(
        &app.fonts.semi,
        &format!("{} {:02} ·", ix::ROUND.cn, app.world.round),
        sx,
        16.0,
        12.0,
        col(C_DIM, 0.95),
    );
    let state = if app.world.round_over.is_some() {
        (ix::SECTOR_CLOSED.cn, col(C_ORANGE, 0.95))
    } else if app.paused {
        (ix::PAUSED.cn, col(C_ORANGE, 0.95))
    } else {
        (ix::LIVE.cn, col(C_GREEN, 0.95))
    };
    let blink = if (app.clock * 2.0).sin() > -0.3 { 1.0 } else { 0.35 };
    p.circle(
        sx + 150.0,
        21.0,
        3.0,
        Color::new(state.1.r, state.1.g, state.1.b, blink),
    );
    p.text(&app.fonts.semi, state.0, sx + 158.0, 15.0, 12.0, state.1);

    let t = app.world.round_time.max(0.0);
    let mm = (t as u32) / 60;
    let ss = (t as u32) % 60;
    let time_col = if t < 20.0 { col(C_RED, 1.0) } else { col(C_TEXT, 1.0) };
    p.text(&app.fonts.bold, &format!("{:02}:{:02}", mm, ss), sx, 32.0, 34.0, time_col);
    p.text(
        &app.fonts.semi,
        &format!("{} {} 胜 ·", ix::FIRST_TO.cn, app.world.target_kills),
        sx,
        72.0,
        11.0,
        col(C_DIM, 0.98),
    );
    p.text(
        &app.fonts.mono,
        &format!("{} {:04X}", ix::SECTOR.cn, (app.world.map_seed & 0xFFFF) as u16),
        sx + 130.0,
        72.0,
        9.5,
        col(C_DIMMER, 0.98),
    );

    // ---- command cluster ----------------------------------------------------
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
            wid::DEV => icon_terminal(p, cx, cy, 18.0, col(C_CYAN, if app.dev.open { 0.95 } else { 0.85 })),
            wid::PILOT => {
                let piloting = app.player.is_some();
                let label = if piloting { &ix::O_RESUME } else { &ix::T_PILOT };
                p.text_center(&app.fonts.semi, label.cn, cx, cy - 12.0, 14.0, if piloting { col(C_ORANGE, 0.98) } else { c });
                p.text_center(&app.fonts.mono, if piloting { "RELEASE" } else { "PILOT" }, cx, cy + 5.0, 6.5, col(C_DIM, 0.95));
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
                let txt = format!("{:.2}×", app.speed);
                let hot = app.speed > 1.0;
                p.text_center(&app.fonts.mono, &txt, cx, cy - 8.0, 15.0, if hot { col(C_ORANGE, 0.95) } else { c });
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
