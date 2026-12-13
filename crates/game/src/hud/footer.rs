//! Bottom strip 下款 — the bilingual live keymap (kept honest with the real
//! bindings) on the left, engine telemetry + the FPS/load meter on the
//! right. Rendered like the colophon of a scroll: small, quiet, precise.

use crate::i18n as ix;
use crate::theme::*;
use crate::App;

pub fn draw(app: &App, p: &Painter) {
    p.rect(0.0, FOOTER_Y, BASE_W, BASE_H - FOOTER_Y, col(C_PANEL, 0.97));
    p.line(32.0, FOOTER_Y, BASE_W - 32.0, FOOTER_Y, 1.0, col(C_BORDER, 0.7));
    let cn = if app.dev.open {
        &ix::FOOT_DECK_CLOSED
    } else {
        &ix::FOOT_DECK_OPEN
    };
    p.text(&app.fonts.semi, cn.cn, 32.0, FOOTER_Y + 14.0, 12.0, col(C_DIM, 1.0));
    p.text(&app.fonts.mono, cn.en, 32.0, FOOTER_Y + 31.0, 8.0, col(C_DIMMER, 0.95));
    let tier = ["高", "中", "简"][app.dev.resolved as usize % 3];
    let right = if app.dev.show_fps {
        format!("{} · {:.0} FPS · 特效 {}", "RUST/WASM · 五类地形 · 94 维观测 · 天演就绪", app.fps, tier)
    } else {
        "RUST/WASM · 五类地形 · 94 维观测 · 天演就绪".to_string()
    };
    p.text_right(&app.fonts.semi, &right, BASE_W - 32.0, FOOTER_Y + 14.0, 11.0, col(C_DIM, 1.0));
    p.text_right(
        &app.fonts.mono,
        &format!("RUST/WASM · 5 TERRAIN ARCHETYPES · 94-INPUT POLICIES · LIVE EVOLUTION READY"),
        BASE_W - 32.0,
        FOOTER_Y + 31.0,
        7.5,
        col(C_DIMMER, 0.95),
    );
}
