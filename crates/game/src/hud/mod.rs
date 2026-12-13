//! v7 HUD — command bar, telemetry panel, control deck, overlays.
//!
//! One design principle throughout: **draw and hit-test share geometry by
//! construction** (see `widgets`). Every action in the game funnels into
//! `activate()` — mouse clicks, confirmed touch taps and hotkeys all
//! dispatch the same code, so nothing can be "clickable but dead" or
//! keyboard-only ever again.

pub mod deck;
pub mod footer;
pub mod header;
pub mod ladder_page;
pub mod overlay;
pub mod panel;
pub mod widgets;

use macroquad::prelude::*;

use crate::ladder::Ladder;
use crate::theme::*;
use crate::App;
use deck::SPEEDS;

pub use widgets::{Ui, wid};

/// Draw the entire HUD stack. Order matters: later layers both draw and
/// register above earlier ones, and hit-testing resolves topmost-first.
pub fn draw(app: &mut App, p: &Painter) {
    // Ladder page (v8): replaces the battlefield while open; the header
    // stays alive so its buttons keep working.
    if app.show_ladder {
        app.ui.frame_begin(p, app.last_dt);
        ladder_page::draw(app, p);
        header::draw(app, p);
        app.ui.frame_end();
        return;
    }
    draw_battle(app, p);
}

/// The battle view: full HUD stack through the unified widget registry.
pub fn draw_battle(app: &mut App, p: &Painter) {
    // Portrait viewports get the rotate hint instead of a cramped battle.
    let aspect = screen_width() / screen_height().max(1.0);
    if aspect < 0.95 && app.started {
        app.ui.frame_begin(p, app.last_dt);
        overlay::draw_rotate_hint(app, p);
        app.ui.frame_end();
        return;
    }

    app.ui.frame_begin(p, app.last_dt);
    header::draw(app, p);
    panel::draw(app, p);
    footer::draw(app, p);
    if app.paused && app.started {
        overlay::draw_pause(app, p);
    }
    if app.dev.open_t >= 0.03 {
        deck::draw(app, p);
    }
    if !app.started {
        overlay::draw_intro(app, p);
    }
    draw_tooltip(app, p);
    app.ui.frame_end();
}

// ---------------------------------------------------------------------------
// Tooltips
// ---------------------------------------------------------------------------

fn draw_tooltip(app: &App, p: &Painter) {
    if app.ui.hover_t() < widgets::TIP_DELAY {
        return;
    }
    let Some(id) = app.ui.hover_id() else { return; };
    let Some(r) = app.ui.rect_of(id) else { return; };
    let Some((cn, en, key)) = header::tooltip(id) else { return; };

    // paper card above the control (below if there is no room)
    let cn_w = p.text_w(&app.fonts.semi, cn, 13.0);
    let en_w = p.text_w(&app.fonts.mono, en, 7.0);
    let kw = p.text_w(&app.fonts.mono, key, 7.5);
    let text_w = cn_w.max(en_w).max(kw);
    let card_w = text_w + 28.0;
    let card_h = 52.0;
    let cx = (r.x + r.w * 0.5 - card_w * 0.5).clamp(10.0, BASE_W - card_w - 10.0);
    let mut cy = r.y - card_h - 8.0;
    if cy < HEADER_H {
        cy = r.y + r.h + 8.0;
    }
    p.round_rect(cx, cy, card_w, card_h, 0.18, col(0xF8F5EC, 0.98));
    p.round_lines(cx, cy, card_w, card_h, 0.18, 1.0, col(C_CYAN, 0.5));
    p.rect(cx, cy + 6.0, 2.5, card_h - 12.0, col(C_CYAN, 0.8));
    p.text(&app.fonts.semi, cn, cx + 12.0, cy + 5.0, 13.0, col(C_TEXT, 0.98));
    p.text(&app.fonts.mono, en, cx + 12.0, cy + 22.0, 7.0, col(C_DIM, 0.95));
    p.text(&app.fonts.mono, key, cx + 12.0, cy + 34.0, 7.5, col(C_CYAN, 0.95));
}

// ---------------------------------------------------------------------------
// Input dispatch
// ---------------------------------------------------------------------------

/// Pointer press (mouse or confirmed touch tap) in design coordinates.
/// Returns true when the press was consumed by a HUD control.
pub fn pointer(app: &mut App, bx: f32, by: f32) -> bool {
    let Some(id) = app.ui.hit(bx, by) else {
        return false;
    };
    if id == wid::DECK_BG {
        // plate background: swallow so clicks never fall through the deck
        app.ui.pulse(id);
        return true;
    }
    if let Some(i) = wid::slider_of(id) {
        // sliders set their value from the press x directly
        app.dev.sel_slider = Some(i);
        deck::set_slider_from_x(app, i, bx);
        app.ui.pulse(id);
        return true;
    }
    activate(app, id);
    app.ui.pulse(id);
    true
}

/// Hotkey → widget id (single dispatch: the key and the button run the
/// exact same action).
pub fn key_wid(code: KeyCode) -> Option<u16> {
    use wid::*;
    Some(match code {
        KeyCode::GraveAccent | KeyCode::Apostrophe => DEV,
        KeyCode::P => PILOT,
        KeyCode::Space => PAUSE,
        KeyCode::Period => STEP,
        KeyCode::F => SPEED,
        KeyCode::Z => CAM,
        KeyCode::V => VISION,
        KeyCode::M => SOUND,
        KeyCode::R => RESTART,
        KeyCode::U => DK_DRIVE, // 易驾 / 经典 human drive mode
        _ => return None,
    })
}

/// The single action dispatcher for every interactive control and hotkey.
pub fn activate(app: &mut App, id: u16) {
    use wid::*;
    match id {
        // ---- header cluster ------------------------------------------------
        DEV | DK_CLOSE => {
            app.dev.open = !app.dev.open;
            app.click_sound();
        }
        PILOT => {
            pilot_toggle(app);
            app.click_sound();
        }
        PAUSE | DK_PAUSE | OV_RESUME => {
            app.paused = !app.paused;
            app.click_sound();
        }
        STEP | DK_STEP => {
            app.simulate_tick();
            app.process_events();
        }
        SPEED => {
            // full five-step cycle (the old header only did 1/2/4)
            let idx = SPEEDS
                .iter()
                .position(|s| (app.speed - s).abs() < 1e-3)
                .unwrap_or(2);
            app.speed = SPEEDS[(idx + 1) % SPEEDS.len()];
            app.paused = false;
        }
        CAM => {
            app.camera.cycle();
            app.click_sound();
        }
        VISION => app.dev.show_all_vision = !app.dev.show_all_vision,
        SOUND => {
            if let Some(sfx) = &mut app.sfx {
                sfx.enabled = !sfx.enabled;
            }
            app.click_sound();
        }
        RESTART | OV_RESTART => {
            app.new_match();
            app.click_sound();
        }
        // ---- ladder page (v8) -------------------------------------------------
        LAD_RESET => {
            app.ladder = Ladder::new();
            Ladder::clear_storage();
            app.click_sound();
        }
        LAD_CLOSE => {
            app.show_ladder = false;
            app.click_sound();
        }
        // ---- pause overlay --------------------------------------------------
        OV_DECK => {
            app.dev.open = !app.dev.open;
            app.click_sound();
        }
        // ---- telemetry cards ------------------------------------------------
        _ => {
            if let Some(i) = wid::card_of(id) {
                app.focus = if app.focus == Some(i) { None } else { Some(i) };
                app.click_sound();
            } else if let Some(tab) = wid::tab_of(id) {
                app.dev.tab = tab;
                app.click_sound();
            } else {
                activate_deck(app, id);
            }
        }
    }
}

/// Deck-internal actions (everything the tabs expose).
fn activate_deck(app: &mut App, id: u16) {
    use wid::*;
    match id {
        DK_DRV_ALL => {
            let next = app
                .drivers
                .first()
                .copied()
                .unwrap_or(crate::Driver::Hybrid)
                .next();
            for d in app.drivers.iter_mut() {
                *d = next;
            }
            app.click_sound();
        }
        DK_DRV_FOCUS => {
            let id = app.focus.unwrap_or(0).min(app.drivers.len().saturating_sub(1));
            if let Some(d) = app.drivers.get_mut(id) {
                *d = d.next();
            }
            app.click_sound();
        }
        DK_SLOWMO => app.dev.slowmo = !app.dev.slowmo,
        DK_SPAWN => app.spawn_tank_at_cursor(),
        DK_REVIVE => {
            let hp = app.world.tuning.tank_hp;
            for t in app.world.tanks.iter_mut() {
                t.alive = true;
                t.hp = hp;
                t.respawn_timer = 0.0;
            }
        }
        DK_DRIVE => {
            // 易驾 / 经典 — the v7 control-feel switch
            app.dev.drive = app.dev.drive.toggle();
            app.click_sound();
        }
        DK_VISION => app.dev.show_all_vision = !app.dev.show_all_vision,
        DK_OBS => app.dev.show_observations = !app.dev.show_observations,
        DK_GRID => app.dev.show_grid = !app.dev.show_grid,
        DK_FPS => app.dev.show_fps = !app.dev.show_fps,
        DK_TUNE_RESET => app.world.tuning = tanksim::Tuning::default(),
        DK_EVO_ON => app.dev.evolve_enabled = !app.dev.evolve_enabled,
        DK_EVO_SAVE => {
            if let Some(evo) = app.evolution.as_ref() {
                if let Ok(json) = serde_json::to_string(&evo.pack()) {
                    tanksim::evolve::save_evolved_state(&json);
                    app.fx.float(
                        app.world.tanks[0].pos + tanksim::Vec2::new(0.0, -30.0),
                        "天演已存 · SAVED",
                        col(C_GREEN, 1.0),
                        10.0,
                    );
                }
            } else if let Ok(json) = serde_json::to_string(&crate::pack_now(app)) {
                tanksim::evolve::save_evolved_state(&json);
            }
        }
        DK_EVO_RESET => {
            tanksim::evolve::clear_evolved_state();
            app.evolution = None;
            app.evolve_pending = None;
            app.dev.evolve_enabled = false;
            app.dev.evolve_start_gen = 0;
            let n = app.base_pack.brains.len().min(8);
            app.brains = app.base_pack.brains[..n].to_vec();
            app.hidden = vec![[0.0; tanksim::nn::HIDDEN]; 8];
            app.outputs = vec![[0.0; tanksim::nn::OUTPUTS]; 8];
        }
        // ---- fleet-pack link (v9): whole-league model hot-swap -----------
        DK_F_P_OFFICIAL => {
            // same-origin official cloud copy — the safest preset
            app.fleet_reload_url = Some(deck::FLEET_OFFICIAL_PATH.to_string());
        }
        DK_F_P_JSDELIVR => {
            app.fleet_reload_url = Some(deck::JSDELIVR_WEIGHTS_URL.to_string());
        }
        DK_F_P_GITHUB => {
            app.fleet_reload_url = Some(deck::GITHUB_RAW_WEIGHTS_URL.to_string());
        }
        DK_F_PICK => crate::fleet_pick_file(),
        DK_W_ON => {
            let on = app.world.tuning.warden_enabled;
            if on {
                if let Some(wi) = app.world.warden_index() {
                    app.world.tanks[wi].alive = false;
                    app.world.tanks[wi].hp = 0.0;
                    app.world.tanks[wi].respawn_timer = 1.0e9;
                    app.world.tanks[wi].vel = tanksim::Vec2::ZERO;
                }
            } else if app.warden.is_some() && app.world.warden_index().is_none() {
                app.world.spawn_warden();
            }
            app.world.tuning.warden_enabled = !on;
        }
        DK_W_RELOAD => app.warden_reload = true,
        DK_W_EMBED => {
            let factory = app.warden.as_ref().map(|w| w.factory.clone());
            if let (Some(w), Some(factory)) = (app.warden.as_mut(), factory) {
                w.brain = factory;
                w.source = "EMBEDDED";
                w.origin = "compiled-in 内嵌".to_string();
                w.decisions = 0;
                w.infer_us = 0.0;
            }
        }
        DK_W_PICK => crate::warden_pick_file(),
        // ---- model-link presets (open platforms) ---------------------------
        DK_W_P_OFFICIAL => {
            // same-origin official cloud copy — the safest preset
            app.warden_reload = true;
        }
        DK_W_P_JSDELIVR => {
            app.warden_reload_url = Some(deck::JSDELIVR_GUARDIAN_URL.to_string());
        }
        DK_W_P_GITHUB => {
            app.warden_reload_url = Some(deck::GITHUB_RAW_GUARDIAN_URL.to_string());
        }
        DK_W_P_CUSTOM => {
            // open the safe DOM dialog (validation happens in the page)
            crate::warden_open_link_dialog();
        }
        DK_W_P_FILE => crate::warden_pick_file(),
        _ => {
            // small button rows: speed steps, quality tiers, warden heat
            if let Some(i) = (DK_SPD0..DK_SPD0 + 5).contains(&id).then(|| (id - DK_SPD0) as u8) {
                app.speed = SPEEDS[i as usize];
                app.paused = false;
            } else if let Some(q) = (DK_QUAL0..DK_QUAL0 + 4).contains(&id).then(|| id - DK_QUAL0) {
                let quality = [
                    crate::dev::Quality::Auto,
                    crate::dev::Quality::High,
                    crate::dev::Quality::Balanced,
                    crate::dev::Quality::Lite,
                ][(q % 4) as usize];
                app.dev.quality = quality;
                if quality != crate::dev::Quality::Auto {
                    app.dev.resolved = match quality {
                        crate::dev::Quality::High => 0,
                        crate::dev::Quality::Balanced => 1,
                        crate::dev::Quality::Lite => 2,
                        crate::dev::Quality::Auto => app.dev.resolved,
                    };
                }
            } else if let Some(i) = (DK_W_HEAT0..DK_W_HEAT0 + 3).contains(&id).then(|| id - DK_W_HEAT0) {
                app.world.tuning.warden_aggression = [0.5f32, 1.0, 1.5][(i % 3) as usize];
            }
        }
    }
}

/// Possess / release the focused tank.
fn pilot_toggle(app: &mut App) {
    let next = match app.player {
        Some(_) => None,
        None => Some(app.focus.unwrap_or(0)),
    };
    if let Some(pid) = next {
        app.focus = Some(pid);
    }
    app.player = next;
    if app.player.is_some() {
        app.camera.mode = CamMode::Focus;
    }
}
