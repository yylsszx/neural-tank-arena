//! Bottom strip: the live keymap (kept honest with the real bindings) on
//! the left, engine telemetry + the FPS/load meter (moved out of the
//! header where it used to collide with the restart button) on the right.

use crate::theme::*;
use crate::App;

pub fn draw(app: &App, p: &Painter) {
    p.rect(0.0, FOOTER_Y, BASE_W, BASE_H - FOOTER_Y, col(0x05080F, 0.8));
    p.line(32.0, FOOTER_Y, BASE_W - 32.0, FOOTER_Y, 1.0, col(C_BORDER, 0.5));
    let left = if app.dev.open {
        "` / TAB CLOSE DECK  ·  DRAG SLIDERS LIVE  ·  G SPAWN  ·  K KILL FOCUS"
    } else {
        "1-8 INSPECT  ·  ` / TAB CONTROL DECK  ·  P PILOT  ·  Z CAMERA  ·  V VISION  ·  SPACE PAUSE  ·  F SPEED  ·  R RESTART  ·  M AUDIO"
    };
    p.text(&app.fonts.mono, left, 32.0, FOOTER_Y + 18.0, 9.5, col(C_DIM, 0.9));
    let tier = ["HIGH", "BALANCED", "LITE"][app.dev.resolved as usize % 3];
    let right = if app.dev.show_fps {
        format!(
            "RUST/WASM  ·  5 TERRAIN ARCHETYPES  ·  94-INPUT POLICIES  ·  LIVE EVOLUTION READY  ·  {:.0} FPS · FX {}",
            app.fps,
            tier
        )
    } else {
        "RUST/WASM  ·  5 TERRAIN ARCHETYPES  ·  94-INPUT POLICIES  ·  LIVE EVOLUTION READY".to_string()
    };
    p.text_right(&app.fonts.mono, &right, BASE_W - 32.0, FOOTER_Y + 18.0, 9.5, col(C_DIMMER, 0.9));
}
