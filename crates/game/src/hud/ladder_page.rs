//! 演武天梯 · Season ladder page (v8).
//!
//! A full-screen paper page over the battlefield: standings with tier
//! badges and streaks on the left, the eight-series Elo history line chart
//! and the evolution-fitness (best/avg) chart on the right, plus a season
//! summary card that carries the Warden small-model explainer and preset
//! links. Buttons register through the shared widget registry, so clicks
//! flow through the same dispatcher as the rest of the HUD.

use macroquad::prelude::*;

use crate::charts::{self, Series};
use crate::i18n as ix;
use crate::i18n;
use crate::ladder::{Ladder, LADDER_N};
use crate::theme::*;
use crate::App;
use crate::hud::widgets::wid;

/// Button rects (design units).
fn reset_rect() -> Rect {
    Rect::new(1290.0, 1002.0, 150.0, 44.0)
}
fn close_rect() -> Rect {
    Rect::new(1456.0, 1002.0, 110.0, 44.0)
}

pub fn draw(app: &mut App, p: &Painter) {
    // paper ground
    p.rect(0.0, HEADER_H, BASE_W, BASE_H - HEADER_H, col(C_BG, 1.0));
    let cx = BASE_W * 0.5;

    // title block
    p.text_center(&app.fonts.bold, ix::LADDER_TITLE.cn, cx, 122.0, 38.0, col(C_TEXT, 1.0));
    p.text_center(
        &app.fonts.mono,
        ix::LADDER_TITLE.en,
        cx,
        164.0,
        10.0,
        col(C_DIM, 0.9),
    );
    p.text_center(&app.fonts.mono, ix::LADDER_SUB.cn, cx, 182.0, 9.5, col(C_DIMMER, 0.9));
    p.line(cx - 300.0, 198.0, cx - 60.0, 198.0, 1.0, col(C_BORDER, 0.8));
    p.line(cx + 60.0, 198.0, cx + 300.0, 198.0, 1.0, col(C_BORDER, 0.8));
    p.circle(cx, 198.0, 3.0, col(C_RED, 0.8));

    // ---- standings (left column) ----------------------------------------
    let standings = app.ladder.standings();
    let lx = 48.0;
    let ly = 218.0;
    let row_h = 84.0;
    let lw = 560.0;
    for (row, (i, e)) in standings.iter().enumerate() {
        let y = ly + row as f32 * (row_h + 10.0);
        let c = tank_color(*i);
        let tier = i18n::tier_of(e.elo);
        let tier_color = tier_col(i18n::tier_index(e.elo));
        // row card
        p.round_rect(lx, y, lw, row_h, 0.1, col(C_PANEL, 0.96));
        p.round_lines(lx, y, lw, row_h, 0.1, 1.0, col(C_BORDER, 0.85));
        // rank numeral
        p.text(&app.fonts.bold, &format!("{}", row + 1), lx + 16.0, y + 8.0, 22.0, col(C_DIM, 0.9));
        // tier badge (colour chip + name, CN/EN inline)
        p.rect(lx + 58.0, y + 12.0, 8.0, 22.0, tier_color);
        p.text(&app.fonts.semi, tier.cn, lx + 74.0, y + 10.0, 14.0, tier_color);
        p.text(&app.fonts.mono, tier.en, lx + 74.0 + p.text_w(&app.fonts.semi, tier.cn, 14.0) + 8.0, y + 13.0, 7.5, col(C_DIMMER, 0.9));
        // callsign (CN lead, EN small)
        p.text(&app.fonts.bold, i18n::CALLSIGN_CN[*i], lx + 74.0, y + 32.0, 20.0, Color::new(c.r, c.g, c.b, 1.0));
        p.text(
            &app.fonts.mono,
            CALLSIGNS[*i],
            lx + 74.0 + p.text_w(&app.fonts.bold, i18n::CALLSIGN_CN[*i], 20.0) + 9.0,
            y + 37.0,
            8.5,
            col(C_DIM, 0.9),
        );
        // elo
        p.text_right(&app.fonts.bold, &format!("{:.0}", e.elo), lx + lw - 16.0, y + 10.0, 26.0, col(C_TEXT, 0.95));
        p.text_right(
            &app.fonts.mono,
            &format!("{} · {}", ix::ELO.cn, ix::TIER.cn),
            lx + lw - 16.0,
            y + 36.0,
            8.0,
            col(C_DIMMER, 0.9),
        );
        // wins / rounds / streak / kd line
        let wr = if e.rounds > 0 { e.wins as f32 / e.rounds as f32 } else { 0.0 };
        p.text(
            &app.fonts.mono,
            &format!(
                "{} {} · {} {:.0}% · {} {:+} · K{} D{}",
                ix::WINS.cn,
                e.wins,
                ix::ROUNDS_N.cn.replace("{}", &e.rounds.to_string()),
                wr * 100.0,
                ix::STREAK.cn,
                e.streak,
                e.kills,
                e.deaths
            ),
            lx + 16.0,
            y + 58.0,
            9.5,
            col(C_DIM, 0.95),
        );
        // elo bar toward 2200
        let bar_w = lw - 32.0;
        let f = ((e.elo - 600.0) / 1600.0).clamp(0.0, 1.0);
        p.rect(lx + 16.0, y + 72.0, bar_w, 3.0, col(C_PANEL_2, 1.0));
        p.rect(lx + 16.0, y + 72.0, bar_w * f, 3.0, tier_color);
    }

    // ---- Elo history line chart (right, top) ------------------------------
    let ch_x = 640.0;
    let ch_y = 218.0;
    let ch_w = 1232.0;
    let ch_h = 350.0;
    let history_len = app
        .ladder
        .entries
        .iter()
        .map(|e| e.elo_hist.len())
        .max()
        .unwrap_or(0);
    let elo_title = format!("{} · {}", ix::ELO_HISTORY.cn, ix::ELO_HISTORY.en);
    let elo_title = elo_title.replace("{}", &history_len.to_string());
    if history_len >= 2 {
        let mut series = Vec::new();
        for i in 0..LADDER_N {
            let c = tank_color(i);
            series.push(Series {
                label: CALLSIGNS[i],
                color: Color::new(c.r, c.g, c.b, 1.0),
                data: &app.ladder.entries[i].elo_hist,
            });
        }
        charts::line_chart(p, &app.fonts, ch_x, ch_y, ch_w, ch_h, &elo_title, &series);
    } else {
        charts::line_chart(p, &app.fonts, ch_x, ch_y, ch_w, ch_h, &elo_title, &[]);
        p.text_center(
            &app.fonts.mono,
            ix::LADDER_EMPTY.cn,
            ch_x + ch_w * 0.5,
            ch_y + ch_h * 0.55,
            11.0,
            col(C_DIM, 0.9),
        );
    }

    // ---- Evolution fitness chart (right, bottom-left) ----------------------
    let ef_x = 640.0;
    let ef_y = 586.0;
    let ef_w = 600.0;
    let ef_h = 396.0;
    let ef_title = format!("{} · {}", ix::EVO_FITNESS.cn, ix::EVO_FITNESS.en);
    if let Some(evo) = app.evolution.as_ref() {
        let hist = evo.history();
        let best: Vec<f32> = hist.iter().map(|h| h.0).collect();
        let avg: Vec<f32> = hist.iter().map(|h| h.1).collect();
        charts::line_chart(
            p,
            &app.fonts,
            ef_x,
            ef_y,
            ef_w,
            ef_h,
            &ef_title,
            &[
                Series {
                    label: "BEST",
                    color: col(C_RED, 1.0),
                    data: &best,
                },
                Series {
                    label: "AVG",
                    color: col(C_CYAN, 1.0),
                    data: &avg,
                },
            ],
        );
    } else {
        charts::line_chart(p, &app.fonts, ef_x, ef_y, ef_w, ef_h, &ef_title, &[]);
    }

    // ---- Season summary card (right, bottom-right) ------------------------
    let sm_x = 1256.0;
    let sm_y = 586.0;
    let sm_w = 616.0;
    let sm_h = 396.0;
    p.round_rect(sm_x, sm_y, sm_w, sm_h, 0.04, col(C_PANEL, 0.96));
    p.round_lines(sm_x, sm_y, sm_w, sm_h, 0.04, 1.0, col(C_BORDER, 0.9));
    p.rect(sm_x + 14.0, sm_y + 16.0, 4.0, 22.0, col(C_RED, 0.85));
    p.text(&app.fonts.semi, ix::LADDER_TITLE.cn, sm_x + 26.0, sm_y + 12.0, 16.0, col(C_TEXT, 0.98));
    p.text(&app.fonts.mono, ix::LADDER_TITLE.en, sm_x + 26.0, sm_y + 34.0, 8.0, col(C_DIM, 0.9));

    let total_kills: u32 = app.ladder.entries.iter().map(|e| e.kills).sum();
    let total_deaths: u32 = app.ladder.entries.iter().map(|e| e.deaths).sum();
    let standings_full = app.ladder.standings();
    let top = standings_full.first().copied();
    let mut y = sm_y + 56.0;
    // big-number rows: value + CN/EN caption pair
    let rows: [(String, String, &str, Color); 3] = [
        (
            app.ladder.rounds.to_string(),
            "历回合".to_string(),
            "ROUNDS",
            col(C_TEXT, 0.9),
        ),
        (total_kills.to_string(), "累计摧毁".to_string(), "TOTAL KILLS", col(C_RED, 0.95)),
        (total_deaths.to_string(), "累计折损".to_string(), "TOTAL DEATHS", col(C_DIM, 0.95)),
    ];
    for (v, cn, en, c) in rows.iter() {
        p.text(&app.fonts.bold, v, sm_x + 18.0, y, 24.0, *c);
        p.text(&app.fonts.semi, cn, sm_x + 110.0, y + 2.0, 12.0, col(C_TEXT, 0.9));
        p.text(&app.fonts.mono, en, sm_x + 110.0, y + 17.0, 7.0, col(C_DIMMER, 0.9));
        y += 36.0;
    }
    if let Some((i, e)) = top {
        let c = tank_color(i);
        p.text(
            &app.fonts.semi,
            &format!("{} · {} {:.0}", ix::TIER.cn, i18n::CALLSIGN_CN[i], e.elo),
            sm_x + 18.0,
            y + 6.0,
            14.0,
            Color::new(c.r, c.g, c.b, 1.0),
        );
        y += 34.0;
    }
    // Warden small-model explainer + preset links (kept from the deck so
    // the page doubles as the "what model is this" reference card).
    p.line(sm_x + 18.0, y, sm_x + sm_w - 18.0, y, 0.8, col(C_BORDER, 0.7));
    y += 12.0;
    p.text(&app.fonts.semi, ix::W_EXPLAIN_1, sm_x + 18.0, y, 10.5, col(C_DIM, 0.95));
    p.text(&app.fonts.semi, ix::W_EXPLAIN_2, sm_x + 18.0, y + 16.0, 10.5, col(C_DIM, 0.95));
    p.text(&app.fonts.semi, ix::W_EXPLAIN_3, sm_x + 18.0, y + 32.0, 10.5, col(C_DIM, 0.95));
    p.text(&app.fonts.mono, ix::W_EXPLAIN_EN, sm_x + 18.0, y + 50.0, 7.5, col(C_DIMMER, 0.9));
    p.text(
        &app.fonts.mono,
        &format!("{} github.com/yylsszx/neural-tank-arena", ix::W_PRESET_GITHUB.cn),
        sm_x + 18.0,
        y + 70.0,
        9.0,
        warden_col(0.95),
    );
    p.text(
        &app.fonts.mono,
        "· neural-tank-arena.pages.dev",
        sm_x + 18.0,
        y + 86.0,
        9.0,
        warden_col(0.85),
    );

    // ---- buttons -----------------------------------------------------------
    draw_page_button(app, p, reset_rect(), ix::RESET_LADDER.cn, ix::RESET_LADDER.en, wid::LAD_RESET, false);
    draw_page_button(app, p, close_rect(), ix::CLOSE.cn, ix::CLOSE.en, wid::LAD_CLOSE, true);
}

fn draw_page_button(app: &mut App, p: &Painter, r: Rect, cn: &str, en: &str, id: u16, primary: bool) {
    let hovered = app.ui.hovered(id);
    let bg = if app.ui.press_of(id) > 0.0 {
        col(C_BTN_ACTIVE, 0.98)
    } else if primary {
        col(0xD9CFAF, 0.98)
    } else {
        col(C_PANEL_2, 0.96)
    };
    p.round_rect(r.x, r.y, r.w, r.h, 0.2, bg);
    p.round_lines(
        r.x,
        r.y,
        r.w,
        r.h,
        0.2,
        1.2,
        if primary || hovered { col(C_CYAN, 0.7) } else { col(C_BORDER, 0.9) },
    );
    p.text_center(&app.fonts.semi, cn, r.x + r.w * 0.5, r.y + 4.0, 13.0, col(C_TEXT, 0.95));
    p.text_center(&app.fonts.mono, en, r.x + r.w * 0.5, r.y + 21.0, 7.0, col(C_DIM, 0.9));
    app.ui.reg(id, r);
}
