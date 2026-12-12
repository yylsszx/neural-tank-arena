use macroquad::prelude::*;
use tanksim::{Tile, Vec2, TILE, WORLD_H, WORLD_W};

use crate::theme::*;
use crate::App;

const PI: f32 = std::f32::consts::PI;

fn hp_color(f: f32) -> Color {
    if f > 0.62 {
        col(C_GREEN, 1.0)
    } else if f > 0.32 {
        col(C_ORANGE, 1.0)
    } else {
        col(C_RED, 1.0)
    }
}

// ---------------------------------------------------------------------------
// Terrain cache: the 64x40 battlefield is rendered once into an offscreen
// 2048x1280 render target and blitted every frame; brick/rubble destruction
// marks it dirty and triggers one rebuild (~a few ms, off the hot path).
// ---------------------------------------------------------------------------
pub struct TerrainCache {
    pub target: RenderTarget,
    /// Cached minimap silhouette (rebuilt together with the main cache).
    pub minimap: RenderTarget,
    pub dirty: bool,
    pub built: bool,
}

impl TerrainCache {
    pub fn new() -> Self {
        let target = render_target(
            tanksim::WORLD_W as u32,
            tanksim::WORLD_H as u32,
        );
        let minimap = render_target(512, 320);
        Self {
            target,
            minimap,
            dirty: true,
            built: false,
        }
    }
}

pub fn rebuild_terrain_cache(app: &mut App, _p: &Painter) {
    let mut cam = Camera2D::from_display_rect(Rect::new(
        0.0,
        0.0,
        tanksim::WORLD_W,
        tanksim::WORLD_H,
    ));
    cam.render_target = Some(app.terrain.target.clone());
    set_camera(&cam);
    clear_background(Color::new(0.039, 0.063, 0.106, 1.0));
    let arena = &app.world.arena;
    // ground plate pattern (drawn in world-pixel units, 1:1 with the target)
    for ty in 0..tanksim::MAP_H {
        for tx in 0..tanksim::MAP_W {
            let x = tx as f32 * TILE;
            let y = ty as f32 * TILE;
            match arena.tiles[tanksim::Arena::idx(tx, ty)] {
                Tile::Empty => {
                    if (tx + ty) % 2 == 0 {
                        draw_rectangle(
                            x,
                            y,
                            TILE,
                            TILE,
                            Color::new(0.043, 0.067, 0.114, 1.0),
                        );
                    }
                }
                Tile::Steel => draw_steel_tile(tx, ty),
                Tile::Brick(hp) => draw_brick_tile(tx, ty, hp),
                Tile::Water => draw_water_tile(tx, ty),
                Tile::Grass => draw_grass_tile(tx, ty),
                Tile::Rubble(hp) => draw_rubble_tile(tx, ty, hp),
            }
        }
    }
    // Minimap silhouette onto its own small target.
    let mini = app.terrain.minimap.clone();
    let mut mini_cam = Camera2D::from_display_rect(Rect::new(
        0.0,
        0.0,
        tanksim::WORLD_W,
        tanksim::WORLD_H,
    ));
    mini_cam.render_target = Some(mini);
    set_camera(&mini_cam);
    clear_background(Color::new(0.02, 0.04, 0.07, 1.0));
    for ty in 0..tanksim::MAP_H {
        for tx in 0..tanksim::MAP_W {
            let c = match app.world.arena.tiles[tanksim::Arena::idx(tx, ty)] {
                Tile::Empty => continue,
                Tile::Steel => Color::new(0.16, 0.22, 0.31, 0.95),
                Tile::Brick(_) => Color::new(0.35, 0.19, 0.13, 0.9),
                Tile::Water => Color::new(0.07, 0.18, 0.33, 0.95),
                Tile::Grass => Color::new(0.07, 0.24, 0.10, 0.9),
                Tile::Rubble(_) => Color::new(0.16, 0.165, 0.18, 0.85),
            };
            draw_rectangle(
                tx as f32 * TILE,
                ty as f32 * TILE,
                TILE,
                TILE,
                c,
            );
        }
    }
    set_default_camera();
    app.terrain.dirty = false;
    app.terrain.built = true;
}

fn draw_steel_tile(tx: usize, ty: usize) {
    let x = tx as f32 * TILE;
    let y = ty as f32 * TILE;
    draw_rectangle(x, y, TILE, TILE, Color::new(0.067, 0.11, 0.165, 1.0));
    draw_rectangle(
        x + 2.0,
        y + 2.0,
        TILE - 4.0,
        TILE - 4.0,
        Color::new(0.14, 0.20, 0.29, 1.0),
    );
    draw_rectangle(
        x + 3.0,
        y + 3.0,
        TILE - 6.0,
        TILE - 6.0,
        Color::new(0.11, 0.165, 0.235, 1.0),
    );
    for (rx, ry) in [(6.0, 6.0), (TILE - 7.0, 6.0), (6.0, TILE - 7.0), (TILE - 7.0, TILE - 7.0)] {
        draw_rectangle(x + rx, y + ry, 2.0, 2.0, Color::new(0.30, 0.40, 0.52, 0.9));
    }
    if (tx * 7 + ty * 13) % 19 == 0 {
        draw_rectangle(
            x + 6.0,
            y + TILE - 8.0,
            TILE - 14.0,
            2.0,
            Color::new(1.0, 0.70, 0.28, 0.20),
        );
    }
}

fn draw_brick_tile(tx: usize, ty: usize, hp: f32) {
    let x = tx as f32 * TILE;
    let y = ty as f32 * TILE;
    let hue = ((tx * 73 + ty * 151) % 3) as usize;
    let base = [
        Color::new(0.54, 0.29, 0.19, 1.0),
        Color::new(0.61, 0.325, 0.22, 1.0),
        Color::new(0.46, 0.25, 0.17, 1.0),
    ][hue];
    draw_rectangle(x, y, TILE, TILE, Color::new(0.14, 0.08, 0.06, 1.0));
    let dmg = (1.0 - hp / 52.0).clamp(0.0, 1.0);
    let inset = 1.8;
    let gap = 1.4;
    let bw = (TILE - inset * 2.0 - gap) * 0.5;
    let bh = (TILE - inset * 2.0 - gap) * 0.5;
    for by in 0..2 {
        for bx in 0..2 {
            let xx = x + inset + bx as f32 * (bw + gap);
            let yy = y + inset + by as f32 * (bh + gap);
            let shade = if (bx + by + hue) % 2 == 0 { 1.0 } else { 0.88 };
            draw_rectangle(
                xx,
                yy,
                bw,
                bh,
                Color::new(base.r * shade, base.g * shade, base.b * shade, 1.0),
            );
        }
    }
    if dmg > 0.25 {
        let n = if dmg > 0.65 { 3 } else { 2 };
        for k in 0..n {
            let ox = ((tx * 31 + ty * 17 + k * 13) % 20) as f32 / 20.0;
            let oy = ((tx * 11 + ty * 29 + k * 7) % 20) as f32 / 20.0;
            draw_rectangle(
                x + TILE * (0.2 + ox * 0.5),
                y + TILE * (0.2 + oy * 0.5),
                TILE * 0.14,
                TILE * 0.1,
                Color::new(0.03, 0.02, 0.02, 0.85),
            );
        }
    }
}

fn draw_water_tile(tx: usize, ty: usize) {
    let x = tx as f32 * TILE;
    let y = ty as f32 * TILE;
    draw_rectangle(x, y, TILE, TILE, Color::new(0.043, 0.11, 0.216, 1.0));
    draw_rectangle(
        x + 2.0,
        y + 2.0,
        TILE - 4.0,
        TILE - 4.0,
        Color::new(0.055, 0.145, 0.27, 1.0),
    );
    // bank shading on tiles adjacent to land
    for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
        let _ = (dx, dy);
    }
    let hash = (tx * 29 + ty * 61) % 97;
    if hash % 7 == 0 {
        draw_rectangle(
            x + 6.0 + (hash % 12) as f32,
            y + 8.0 + (hash % 9) as f32,
            7.0,
            1.5,
            Color::new(0.24, 0.50, 0.75, 0.35),
        );
    }
}

fn draw_grass_tile(tx: usize, ty: usize) {
    let x = tx as f32 * TILE;
    let y = ty as f32 * TILE;
    draw_rectangle(x, y, TILE, TILE, Color::new(0.055, 0.15, 0.075, 1.0));
    // blade pattern, two green tones by hash
    let hash = (tx * 53 + ty * 97) % 255;
    let g1 = Color::new(0.10, 0.33, 0.13, 1.0);
    let g2 = Color::new(0.13, 0.42, 0.16, 1.0);
    for k in 0..7 {
        let px = x + 3.0 + ((hash * (k + 3) * 11) % 26) as f32;
        let py = y + 4.0 + ((hash * (k + 5) * 7) % 24) as f32;
        let h = 5.0 + ((hash + k * 31) % 7) as f32;
        draw_rectangle(px, py - h, 1.4, h, if (k + hash) % 2 == 0 { g1 } else { g2 });
    }
}

fn draw_rubble_tile(tx: usize, ty: usize, hp: f32) {
    let x = tx as f32 * TILE;
    let y = ty as f32 * TILE;
    let wear = (1.0 - hp / tanksim::RUBBLE_HP).clamp(0.0, 1.0);
    draw_rectangle(x, y, TILE, TILE, Color::new(0.10, 0.105, 0.115, 1.0));
    let hash = (tx * 41 + ty * 89) % 251;
    for k in 0..5 {
        let px = x + 3.0 + ((hash * (k + 7) * 13) % 24) as f32;
        let py = y + 3.0 + ((hash * (k + 3) * 11) % 24) as f32;
        let s = 3.0 + ((hash + k * 17) % 5) as f32 * (1.0 - 0.4 * wear);
        draw_rectangle(
            px,
            py,
            s,
            s * 0.8,
            if k % 2 == 0 {
                Color::new(0.26, 0.27, 0.30, 1.0)
            } else {
                Color::new(0.19, 0.20, 0.235, 1.0)
            },
        );
    }
    if wear > 0.5 {
        draw_rectangle(
            x + TILE * 0.3,
            y + TILE * 0.4,
            TILE * 0.4,
            1.2,
            Color::new(0.05, 0.05, 0.06, 0.8),
        );
    }
}

// ---------------------------------------------------------------------------
// Main battle-frame drawing.
// ---------------------------------------------------------------------------
pub fn draw_arena(app: &App, p: &Painter, v: &View) {
    let ax = v.ox;
    let ay = v.oy;
    let aw = WORLD_W * v.scale;
    let ah = WORLD_H * v.scale;

    // letterbox / backing plate
    p.rect(ARENA_X, ARENA_Y, ARENA_W, ARENA_H, col(0x03060B, 1.0));

    // Blit the cached terrain (already covers the whole world 1:1).
    {
        let s = p.s;
        let tex = &app.terrain.target.texture;
        let dw = aw * s;
        let dh = ah * s;
        draw_texture_ex(
            tex,
            p.sx(ax),
            p.sy(ay),
            Color::new(1.0, 1.0, 1.0, 1.0),
            DrawTextureParams {
                dest_size: Some(macroquad::prelude::Vec2::new(dw, dh)),
                flip_y: true,
                ..Default::default()
            },
        );
    }

    // Faint battle grid overlay (subtle, on top of terrain).
    if app.dev.show_grid {
        let ts = TILE * v.scale;
        for x in 0..=tanksim::MAP_W {
            let sx = ax + x as f32 * ts;
            p.line(sx, ay, sx, ay + ah, 1.0, Color::new(0.18, 0.35, 0.5, 0.05));
        }
        for y in 0..=tanksim::MAP_H {
            let sy = ay + y as f32 * ts;
            p.line(ax, sy, ax + aw, sy, 1.0, Color::new(0.18, 0.35, 0.5, 0.05));
        }
    }

    // Animated water glints over the blit (cheap: a deterministic subset of
    // water tiles that lie inside the current view).
    {
        let clock = app.clock;
        let min_x = ((ax - v.ox) / v.scale).max(0.0);
        let _ = min_x;
        // iterate tiles overlapping the viewport in world space
        let vx0 = ((ax - 0.0) / v.scale).max(0.0);
        let vy0 = ((ay - 0.0) / v.scale).max(0.0);
        let vx1 = ((ax + aw - 0.0) / v.scale).min(WORLD_W);
        let vy1 = ((ay + ah - 0.0) / v.scale).min(WORLD_H);
        let tx0 = (vx0 / TILE) as i32;
        let ty0 = (vy0 / TILE) as i32;
        let tx1 = (vx1 / TILE) as i32;
        let ty1 = (vy1 / TILE) as i32;
        for ty in ty0.max(0)..=ty1.min(tanksim::MAP_H as i32 - 1) {
            for tx in tx0.max(0)..=tx1.min(tanksim::MAP_W as i32 - 1) {
                let t = app.world.arena.get(tx, ty);
                if !matches!(t, Tile::Water) && !matches!(t, Tile::Grass) {
                    continue;
                }
                let hash = (tx * 29 + ty * 61) % 97;
                if hash % 3 != 0 {
                    continue;
                }
                let wx = (tx as f32 + 0.5) * TILE;
                let wy = (ty as f32 + 0.5) * TILE;
                let (x, y) = v.pt(Vec2::new(wx, wy));
                if matches!(t, Tile::Water) {
                    let a = 0.10 + 0.09 * (clock * 1.4 + hash as f32 * 0.13).sin().abs();
                    p.circle(
                        x + (hash % 9) as f32 * v.scale - 4.0 * v.scale,
                        y + ((hash * 7) % 10) as f32 * v.scale - 4.0 * v.scale,
                        1.6 * v.scale,
                        Color::new(0.35, 0.7, 1.0, a),
                    );
                } else if v.zoomed {
                    // grass sway (only worth it when zoomed in)
                    let sway = (clock * 1.7 + hash as f32 * 0.21).sin() * 2.2 * v.scale;
                    for k in 0..3 {
                        let ox = ((hash % 13) - 6) as f32 * v.scale * (0.4 + k as f32 * 0.3);
                        p.line(
                            x + ox,
                            y - 2.0 * v.scale,
                            x + ox + sway * (0.5 + k as f32 * 0.25),
                            y - (9.0 + k as f32 * 2.0) * v.scale,
                            0.9 * v.scale.max(0.5),
                            Color::new(0.16, 0.5, 0.2, 0.5),
                        );
                    }
                }
            }
        }
    }

    // sensor overlay for the inspected tank
    if let Some(id) = app.focus {
        draw_sensors(app, p, v, id);
    }
    // all-vision overlay from the dev console
    if app.dev.show_all_vision {
        for i in 0..app.world.tanks.len() {
            if app.world.tanks[i].alive {
                draw_vision_cones(app, p, v, i, 0.08);
            }
        }
    }

    // tread marks
    app.fx.draw_tracks(p, v);

    // smoke screens (block line of sight both ways)
    for s in app.world.smokes.iter() {
        let f = (s.t / app.world.tuning.smoke_life).clamp(0.0, 1.0);
        let (x, y) = v.pt(s.pos);
        let r = app.world.tuning.smoke_radius * v.scale;
        let wob = 6.0 * v.scale;
        for k in 0..3 {
            let phase = app.clock * 0.7 + k as f32 * 2.1;
            let ox = (phase.sin() * wob * 0.5) * (3 - k) as f32;
            let oy = (phase.cos() * wob * 0.4) * (3 - k) as f32;
            let rr = r * (0.62 + 0.14 * k as f32) * (1.05 - 0.18 * (1.0 - f));
            p.circle(
                x + ox,
                y + oy,
                rr,
                Color::new(0.58, 0.63, 0.70, 0.16 * f + 0.05),
            );
        }
        p.circle_lines(x, y, r, 1.0, Color::new(0.7, 0.75, 0.85, 0.1 * f + 0.05));
    }

    // bullets
    for b in app.world.bullets.iter() {
        let (x, y) = v.pt(b.pos);
        let owner_warden = b.owner < app.world.tanks.len()
            && app.world.tanks[b.owner].is_warden();
        let c = if owner_warden {
            warden_col(1.0)
        } else {
            tank_color(b.owner)
        };
        // Warden shells are cracking-fast: draw them as long cool streaks.
        let tail_scale = if owner_warden { 2.4 } else { 1.0 };
        let tail = b.pos - b.vel * 0.026 * tail_scale;
        let (tx, ty) = v.pt(tail);
        p.line(tx, ty, x, y, 3.2 * v.scale, Color::new(c.r, c.g, c.b, 0.18));
        p.line(
            tx,
            ty,
            x,
            y,
            if owner_warden { 1.8 } else { 1.25 } * v.scale,
            if owner_warden {
                Color::new(0.75, 0.9, 1.0, 0.95)
            } else {
                Color::new(1.0, 0.93, 0.7, 0.95)
            },
        );
        p.circle(
            x,
            y,
            if owner_warden { 2.6 } else { 2.1 } * v.scale,
            Color::new(1.0, 1.0, 0.9, 0.95),
        );
    }

    // tanks
    for i in 0..app.world.tanks.len() {
        draw_tank(app, p, v, i);
    }

    app.fx.draw_particles(p, v);

    for f in app.fx.floaters.iter() {
        let (x, y) = v.pt(f.pos);
        let a = (f.life / f.max_life).clamp(0.0, 1.0);
        p.text_center(
            &app.fonts.mono,
            &f.text,
            x,
            y,
            f.size,
            Color::new(f.color.r, f.color.g, f.color.b, f.color.a * a),
        );
    }

    // muzzles above everything
    for t in app.world.tanks.iter() {
        if t.fire_anim > 0.0 && t.alive {
            let dir = Vec2::from_angle(t.turret_ang);
            let muzzle = t.pos + dir * 27.0;
            let (mx, my) = v.pt(muzzle);
            let a = (t.fire_anim / 0.14).clamp(0.0, 1.0);
            for k in 0..6 {
                let ang = t.turret_ang + k as f32 * std::f32::consts::TAU / 6.0;
                let d = Vec2::from_angle(ang);
                let (ex, ey) = v.pt(muzzle + d * 13.0);
                p.line(
                    mx,
                    my,
                    ex,
                    ey,
                    1.6 * v.scale,
                    Color::new(1.0, 0.85, 0.45, a * 0.75),
                );
            }
            p.circle(mx, my, 5.5 * v.scale, Color::new(1.0, 0.92, 0.6, a * 0.85));
            p.circle(mx, my, 2.4 * v.scale, Color::new(1.0, 1.0, 1.0, a));
        }
    }

    // scanlines + vignette + frame
    for y in (0..ARENA_H as i32).step_by(6) {
        p.rect(
            ARENA_X,
            ARENA_Y + y as f32,
            ARENA_W,
            1.0,
            Color::new(0.5, 0.8, 1.0, 0.012),
        );
    }
    let scan = (app.clock * 55.0) % ARENA_H;
    p.rect(
        ARENA_X,
        ARENA_Y + scan,
        ARENA_W,
        36.0,
        Color::new(0.35, 0.9, 1.0, 0.012),
    );

    for i in 0..8 {
        let f = i as f32 / 8.0;
        let alpha = 0.055 * (1.0 - f);
        p.rect(
            ARENA_X,
            ARENA_Y + i as f32 * 7.0,
            ARENA_W,
            7.0,
            Color::new(0.0, 0.0, 0.0, alpha),
        );
        p.rect(
            ARENA_X,
            ARENA_Y + ARENA_H - (i as f32 + 1.0) * 7.0,
            ARENA_W,
            7.0,
            Color::new(0.0, 0.0, 0.0, alpha),
        );
        p.rect(
            ARENA_X + i as f32 * 7.0,
            ARENA_Y,
            7.0,
            ARENA_H,
            Color::new(0.0, 0.0, 0.0, alpha),
        );
        p.rect(
            ARENA_X + ARENA_W - (i as f32 + 1.0) * 7.0,
            ARENA_Y,
            7.0,
            ARENA_H,
            Color::new(0.0, 0.0, 0.0, alpha),
        );
    }

    if app.fx.flash > 0.001 {
        p.rect(
            ARENA_X,
            ARENA_Y,
            ARENA_W,
            ARENA_H,
            Color::new(1.0, 0.25, 0.2, app.fx.flash * 0.05),
        );
    }

    p.rect_lines(
        ARENA_X - 2.0,
        ARENA_Y - 2.0,
        ARENA_W + 4.0,
        ARENA_H + 4.0,
        1.2,
        col(C_CYAN, 0.22),
    );
    let corner = 26.0;
    let ccol = col(C_CYAN, 0.75);
    for (cx, cy, sx, sy) in [
        (ARENA_X, ARENA_Y, 1.0, 1.0),
        (ARENA_X + ARENA_W, ARENA_Y, -1.0, 1.0),
        (ARENA_X, ARENA_Y + ARENA_H, 1.0, -1.0),
        (ARENA_X + ARENA_W, ARENA_Y + ARENA_H, -1.0, -1.0),
    ] {
        p.line(cx, cy, cx + corner * sx, cy, 2.2, ccol);
        p.line(cx, cy, cx, cy + corner * sy, 2.2, ccol);
    }

    // camera-mode chip + minimap when zoomed
    draw_camera_chip(app, p);
    if v.zoomed {
        draw_minimap(app, p, v);
    }
    if app.dev.show_observations {
        if let Some(id) = app.focus {
            draw_observation_heatmap(app, p, id);
        }
    }

    draw_focus_chip(app, p);
    draw_kill_feed(app, p);
    draw_banner(app, p);
}

fn draw_camera_chip(app: &App, p: &Painter) {
    let (label, tip) = match app.camera.mode {
        CamMode::Overview => ("CAM OVERVIEW", "[Z] zoom to unit"),
        CamMode::Focus => ("CAM FOLLOW", "[Z] free roam  ·  wheel zoom"),
        CamMode::Free => ("CAM FREE", "[Z] overview  ·  right-drag pan"),
    };
    let x = ARENA_X + 14.0;
    let y = ARENA_Y + ARENA_H - 30.0;
    p.round_rect(x, y, 186.0, 18.0, 0.3, Color::new(0.02, 0.04, 0.07, 0.7));
    p.text(&app.fonts.mono, label, x + 8.0, y + 4.0, 9.0, col(C_CYAN, 0.9));
    p.text(&app.fonts.mono, tip, x + 96.0, y + 4.0, 7.5, col(C_DIM, 0.8));
}

fn draw_minimap(app: &App, p: &Painter, v: &View) {
    let w = 168.0;
    let h = w * (WORLD_H / WORLD_W);
    let x = ARENA_X + ARENA_W - w - 16.0;
    let y = ARENA_Y + ARENA_H - h - 30.0;
    p.round_rect(x - 3.0, y - 3.0, w + 6.0, h + 6.0, 0.3, Color::new(0.02, 0.04, 0.07, 0.85));
    p.round_lines(x - 3.0, y - 3.0, w + 6.0, h + 6.0, 0.3, 1.0, col(C_CYAN, 0.3));
    let s = w / WORLD_W;
    // terrain silhouette
    for ty in 0..tanksim::MAP_H {
        for tx in 0..tanksim::MAP_W {
            let c = match app.world.arena.tiles[tanksim::Arena::idx(tx, ty)] {
                Tile::Empty => None,
                Tile::Steel => Some(Color::new(0.16, 0.22, 0.31, 0.9)),
                Tile::Brick(_) => Some(Color::new(0.35, 0.19, 0.13, 0.8)),
                Tile::Water => Some(Color::new(0.07, 0.18, 0.33, 0.9)),
                Tile::Grass => Some(Color::new(0.07, 0.24, 0.10, 0.8)),
                Tile::Rubble(_) => Some(Color::new(0.16, 0.165, 0.18, 0.8)),
            };
            if let Some(c) = c {
                p.rect(
                    x + tx as f32 * TILE * s,
                    y + ty as f32 * TILE * s,
                    TILE * s + 0.5,
                    TILE * s + 0.5,
                    c,
                );
            }
        }
    }
    // units
    for t in app.world.tanks.iter() {
        if !t.alive {
            continue;
        }
        if t.is_warden() {
            let (x, y) = (x + t.pos.x * s, y + t.pos.y * s);
            p.circle(x, y, 3.4, warden_col(1.0));
            p.circle_lines(x, y, 5.4, 1.0, col(C_CYAN, 0.8));
            continue;
        }
        let c = tank_color(t.id);
        p.circle(x + t.pos.x * s, y + t.pos.y * s, 2.0, c);
        if Some(t.id) == app.player {
            p.circle_lines(x + t.pos.x * s, y + t.pos.y * s, 3.6, 1.0, col(C_TEXT, 0.9));
        }
    }
    // current camera window
    let vw = (WORLD_W * v.scale / 1.0) * s;
    let vh = (WORLD_H * v.scale / 1.0) * s;
    let vxx = x + ((v.ox - ARENA_X) / v.scale.max(0.001)) * s;
    let vyy = y + ((v.oy - ARENA_Y) / v.scale.max(0.001)) * s;
    p.rect_lines(vxx, vyy, vw, vh, 1.0, Color::new(1.0, 1.0, 1.0, 0.45));
}

/// Dev overlay: the 94-value observation vector of the focus tank, drawn as
/// labelled groups of mini-bars (red = negative, cyan = positive).
fn draw_observation_heatmap(app: &App, p: &Painter, id: usize) {
    let groups: [(&str, usize, usize); 10] = [
        ("self", 0, 7),
        ("skills", 19, 10),
        ("enemies", 29, 24),
        ("shells", 53, 18),
        ("contact", 71, 7),
        ("prev-act", 78, 4),
        ("last-seen", 82, 6),
        ("hit-mem", 88, 3),
        ("terrain", 91, 3),
        ("walls", 7, 12),
    ];
    let n = tanksim::nn::INPUTS;
    let x = ARENA_X + 14.0;
    let y = ARENA_Y + 52.0;
    let colw = 3.4;
    let w = n as f32 * (colw + 1.0);
    p.round_rect(x - 4.0, y - 16.0, w + 8.0, 26.0 + 16.0 * 2.0, 0.2, Color::new(0.02, 0.04, 0.07, 0.82));
    p.text(
        &app.fonts.mono,
        &format!("OBS[{}] NT-{:02} // {} VALUES", id + 1, id + 1, n),
        x,
        y - 12.0,
        8.0,
        col(C_CYAN, 0.9),
    );
    for i in 0..n {
        let v = app.last_obs[i].clamp(-1.0, 1.0);
        let cx = x + i as f32 * (colw + 1.0);
        let h = v.abs() * 14.0;
        let c = if v >= 0.0 {
            Color::new(0.23, 0.91, 1.0, 0.85)
        } else {
            Color::new(1.0, 0.36, 0.62, 0.85)
        };
        p.rect(cx, y + 14.0 - h, colw, h, c);
        p.rect(cx, y + 14.0, colw, 1.0, Color::new(0.2, 0.3, 0.4, 0.5));
    }
    // group labels underneath
    let mut gx = x;
    for (name, _start, len) in groups {
        let gw = len as f32 * (colw + 1.0);
        if gx + gw <= x + w {
            p.text(&app.fonts.mono, name, gx, y + 20.0, 7.0, col(C_DIM, 0.9));
        }
        gx += gw;
    }
}

fn draw_vision_cones(app: &App, p: &Painter, v: &View, id: usize, alpha: f32) {
    let t = &app.world.tanks[id];
    if !t.alive {
        return;
    }
    let c = tank_color(id);
    for half in [tanksim::FOVEA_HALF, tanksim::PERIPH_HALF] {
        for side in [-1.0f32, 1.0] {
            let ang = t.turret_ang + side * half;
            let end = t.pos + Vec2::from_angle(ang) * tanksim::VIEW_RANGE;
            p.dashed(
                t.pos,
                end,
                1.0,
                12.0 * v.scale,
                Color::new(c.r, c.g, c.b, alpha),
            );
        }
    }
}

fn draw_sensors(app: &App, p: &Painter, v: &View, id: usize) {
    let t = &app.world.tanks[id];
    if !t.alive {
        return;
    }
    let c = tank_color(id);
    // vision cones: fovea (±70°, full detail) and periphery (±140°, coarse)
    for (half, alpha, w) in [
        (tanksim::FOVEA_HALF, 0.20, 2.0f32),
        (tanksim::PERIPH_HALF, 0.08, 1.2f32),
    ] {
        for side in [-1.0f32, 1.0] {
            let ang = t.turret_ang + side * half;
            let end = t.pos + Vec2::from_angle(ang) * tanksim::VIEW_RANGE;
            p.dashed(
                t.pos,
                end,
                w,
                12.0 * v.scale,
                Color::new(c.r, c.g, c.b, alpha),
            );
        }
    }
    // sweep the fovea faintly
    {
        let r = 200.0;
        let (cx, cy) = v.pt(t.pos);
        for k in 0..10 {
            let a0 = t.turret_ang - tanksim::FOVEA_HALF
                + (k as f32 / 10.0) * (2.0 * tanksim::FOVEA_HALF);
            let a1 = a0 + (2.0 * tanksim::FOVEA_HALF) / 10.0;
            let p0 = v.pt(t.pos + Vec2::from_angle(a0) * r);
            let p1 = v.pt(t.pos + Vec2::from_angle(a1) * r);
            p.tri(
                Vec2::new(cx, cy),
                Vec2::new(p0.0, p0.1),
                Vec2::new(p1.0, p1.1),
                Color::new(c.r, c.g, c.b, 0.045),
            );
        }
    }
    for k in 0..12 {
        let off = k as f32 * PI * (2.0 / 12.0);
        let dir = Vec2::from_angle(t.body_ang + off);
        let d = app.world.arena.ray_tank(t.pos, dir, 340.0);
        let end = t.pos + dir * d;
        p.dashed(
            t.pos,
            end,
            1.0,
            14.0 * v.scale,
            Color::new(c.r, c.g, c.b, 0.16),
        );
        let (ex, ey) = v.pt(end);
        p.circle(ex, ey, 1.8 * v.scale, Color::new(c.r, c.g, c.b, 0.45));
    }
    // incoming shell trajectories + predicted closest approach
    for b in app.world.bullets.iter() {
        if b.owner == id {
            continue;
        }
        let to = t.pos - b.pos;
        let dist = to.len();
        if dist > 480.0 || dist < 1.0 {
            continue;
        }
        let speed = b.vel.len().max(1.0);
        let dir = b.vel * (1.0 / speed);
        let tti = to.dot(dir) / speed;
        if !(0.0..0.9).contains(&tti) {
            continue;
        }
        let lateral = to.dot(dir.perp()).abs();
        if lateral > 65.0 {
            continue;
        }
        let hot = 1.0 - (lateral / 65.0).clamp(0.0, 1.0);
        p.dashed(
            b.pos,
            b.pos + dir * 150.0,
            1.2,
            6.0 * v.scale,
            Color::new(1.0, 0.32, 0.32, 0.25 + 0.55 * hot),
        );
        let closest = b.pos + dir * to.dot(dir);
        let (qx, qy) = v.pt(closest);
        p.circle_lines(
            qx,
            qy,
            6.0 * v.scale,
            1.2,
            Color::new(1.0, 0.4, 0.4, 0.25 + 0.6 * hot),
        );
    }
    // nearest threat vector
    let mut nearest: Option<usize> = None;
    let mut nd = f32::MAX;
    for (i, o) in app.world.tanks.iter().enumerate() {
        if i == id || !o.alive {
            continue;
        }
        let d = (o.pos - t.pos).len();
        if d < nd {
            nd = d;
            nearest = Some(i);
        }
    }
    if let Some(e) = nearest {
        let o = &app.world.tanks[e];
        p.dashed(
            t.pos,
            o.pos,
            1.1,
            9.0 * v.scale,
            Color::new(1.0, 0.35, 0.42, 0.3),
        );
        let (ox, oy) = v.pt(o.pos);
        p.circle_lines(
            ox,
            oy,
            22.0 * v.scale,
            1.2,
            Color::new(1.0, 0.4, 0.45, 0.35),
        );
    }
    // aim line
    let dir = Vec2::from_angle(t.turret_ang);
    let end = t.pos + dir * 260.0;
    p.dashed(
        t.pos + dir * 24.0,
        end,
        1.0,
        7.0 * v.scale,
        Color::new(c.r, c.g, c.b, 0.14),
    );
}

fn draw_tank(app: &App, p: &Painter, v: &View, id: usize) {
    let t = &app.world.tanks[id];
    if !t.alive {
        return;
    }
    let warden = t.is_warden();
    // The Warden is a heavy chassis: 34% bigger than a brawler hull.
    let sc = if warden { 1.34 } else { 1.0 };
    let c = if warden {
        warden_col(1.0)
    } else {
        tank_color(id)
    };
    let s = v.scale;
    let (cx, cy) = v.pt(t.pos);

    p.ellipse(
        cx + 4.0 * s,
        cy + 6.0 * s,
        21.0 * sc * s,
        15.0 * sc * s,
        t.body_ang,
        Color::new(0.0, 0.0, 0.0, 0.38),
    );

    // grass concealment tint: hull sitting in tall grass
    if matches!(
        app.world
            .arena
            .get((t.pos.x / TILE) as i32, (t.pos.y / TILE) as i32),
        Tile::Grass
    ) {
        p.circle(cx, cy, 20.0 * s, Color::new(0.10, 0.30, 0.13, 0.42));
    }

    if app.focus == Some(id) {
        p.circle(cx, cy, 34.0 * s, Color::new(c.r, c.g, c.b, 0.07));
        p.circle_lines(cx, cy, 32.0 * s, 1.2, Color::new(c.r, c.g, c.b, 0.3));
    }

    let perp = Vec2::from_angle(t.body_ang + PI * 0.5);
    for side in [-1.0f32, 1.0] {
        let tp = t.pos + perp * (side * 10.5 * sc);
        let (tx, ty) = v.pt(tp);
        p.quad(tx, ty, 34.0 * sc * s, 8.0 * sc * s, t.body_ang, col(0x080C12, 1.0));
        p.quad(tx, ty, 30.0 * sc * s, 5.0 * sc * s, t.body_ang, col(0x121B27, 1.0));
        for k in 0..4 {
            let off = ((k as f32 * 9.0 + t.track_phase * 1.6) % (34.0 * sc)) - 17.0 * sc;
            let q = tp + Vec2::from_angle(t.body_ang) * off;
            let a = q + perp * 3.4;
            let b = q - perp * 3.4;
            let (axq, ayq) = v.pt(a);
            let (bxq, byq) = v.pt(b);
            p.line(axq, ayq, bxq, byq, 1.1 * s, col(0x2A3949, 0.9));
        }
    }

    // hull
    p.quad(cx, cy, 29.0 * sc * s, 20.0 * sc * s, t.body_ang, col(0x151F2D, 1.0));
    p.quad(cx, cy, 24.0 * sc * s, 15.0 * sc * s, t.body_ang, col(0x202E40, 1.0));
    // accent nose
    let dir = Vec2::from_angle(t.body_ang);
    let (nx, ny) = v.pt(t.pos + dir * 10.0 * sc);
    p.quad(
        nx,
        ny,
        4.5 * sc * s,
        13.0 * sc * s,
        t.body_ang,
        Color::new(c.r * 0.72, c.g * 0.72, c.b * 0.72, 1.0),
    );
    // rear lights
    let (rx, ry) = v.pt(t.pos - dir * 11.0 * sc);
    p.circle(
        rx - perp.x * 5.0 * s,
        ry - perp.y * 5.0 * s,
        1.4 * s,
        Color::new(c.r, c.g, c.b, 0.8),
    );
    p.circle(
        rx + perp.x * 5.0 * s,
        ry + perp.y * 5.0 * s,
        1.4 * s,
        Color::new(c.r, c.g, c.b, 0.8),
    );

    // turret + barrel (the Warden mounts a twin suppression cannon)
    let tdir = Vec2::from_angle(t.turret_ang);
    let recoil = (t.fire_anim / 0.14).clamp(0.0, 1.0) * 5.0;
    let base = t.pos + tdir * (8.0 * sc - recoil);
    let (bx, by) = v.pt(base + tdir * 10.0 * sc);
    p.quad(bx, by, 21.0 * sc * s, 5.2 * sc * s, t.turret_ang, col(0x0B121B, 1.0));
    let (b2x, b2y) = v.pt(base + tdir * 10.0 * sc - Vec2::new(0.0, 1.6) * s);
    p.quad(
        b2x,
        b2y,
        20.0 * sc * s,
        1.2 * sc * s,
        t.turret_ang,
        Color::new(c.r, c.g, c.b, 0.5),
    );
    let (mx, my) = v.pt(base + tdir * 21.0 * sc);
    p.quad(mx, my, 5.0 * sc * s, 8.0 * sc * s, t.turret_ang, col(0x1A2737, 1.0));
    if warden {
        // twin barrels: two thin tubes either side of the mantlet
        for side in [-2.8f32, 2.8] {
            let off = Vec2::from_angle(t.turret_ang + PI * 0.5) * side * s;
            let (t1x, t1y) = v.pt(base + tdir * 9.0 * sc + off);
            p.quad(
                t1x,
                t1y,
                19.0 * sc * s,
                2.0 * s,
                t.turret_ang,
                col(0x2C3E52, 1.0),
            );
        }
    }

    p.circle(cx, cy, 10.0 * sc * s, col(0x0C131D, 1.0));
    p.circle(
        cx,
        cy,
        8.0 * sc * s,
        Color::new(c.r * 0.42, c.g * 0.42, c.b * 0.42, 1.0),
    );
    p.circle(
        cx,
        cy,
        4.5 * sc * s,
        Color::new(c.r * 0.8, c.g * 0.8, c.b * 0.8, 1.0),
    );
    p.circle(cx, cy, 1.8 * sc * s, col(0x0B1119, 1.0));

    // Warden roof strobes + command ring.
    if warden {
        let blink = (app.clock * 3.2).sin();
        for side in [-1.0f32, 1.0] {
            let q = t.pos + perp * side * 6.5 * sc - dir * 2.0 * sc;
            let (px, py) = v.pt(q);
            let hot = blink * side > 0.0;
            p.circle(
                px,
                py,
                2.3 * s,
                if hot {
                    Color::new(0.35, 0.8, 1.0, 0.95)
                } else {
                    Color::new(1.0, 1.0, 1.0, 0.5)
                },
            );
        }
        p.circle_lines(cx, cy, 14.5 * sc * s, 1.1, col(C_CYAN, 0.4));
    }

    if t.shield > 0.0 {
        let pulse = 0.35 + 0.25 * (app.clock * 9.0).sin().abs();
        p.circle_lines(cx, cy, 24.0 * sc * s, 1.2, Color::new(c.r, c.g, c.b, pulse));
        for k in 0..8 {
            let a = app.clock * 2.6 + k as f32 * std::f32::consts::TAU / 8.0;
            let d = Vec2::from_angle(a);
            let (x0, y0) = v.pt(t.pos + d * 24.0 * sc);
            let (x1, y1) = v.pt(t.pos + d * 28.0 * sc);
            p.line(x0, y0, x1, y1, 1.2, Color::new(c.r, c.g, c.b, pulse * 0.8));
        }
    }

    // active neural skills
    if t.skill_t[1] > 0.0 {
        // energy shield bubble
        let f = (t.skill_t[1] / tanksim::SHIELD_TIME).clamp(0.0, 1.0);
        let pulse = 0.4 + 0.2 * (app.clock * 11.0).sin();
        p.circle_lines(
            cx,
            cy,
            21.0 * s,
            1.6,
            Color::new(0.42, 1.0, 0.66, pulse * (0.4 + 0.6 * f)),
        );
        p.circle_lines(cx, cy, 26.0 * s, 0.9, Color::new(0.42, 1.0, 0.66, 0.22 * f));
    }
    if t.skill_t[0] > 0.0 {
        // dash: motion streak lines behind the hull
        let back = t.body_ang + PI;
        for k in 0..3 {
            let off = (k as f32 - 1.0) * 9.0;
            let perp = Vec2::from_angle(t.body_ang + PI * 0.5) * off;
            let a = t.pos + Vec2::from_angle(back) * (20.0 + 10.0 * k as f32) + perp;
            let b = t.pos + Vec2::from_angle(back) * (34.0 + 10.0 * k as f32) + perp;
            let (ax, ay) = v.pt(a);
            let (bx, by) = v.pt(b);
            p.line(ax, ay, bx, by, 1.4, Color::new(c.r, c.g, c.b, 0.4));
        }
    }
    if t.skill_t[2] > 0.0 {
        // field repair: green wrench cross above the hull
        let f = (t.skill_t[2] / tanksim::REPAIR_TIME).clamp(0.0, 1.0);
        let (rx, ry) = v.pt(t.pos + Vec2::new(0.0, -34.0));
        p.line(rx - 6.0 * s, ry, rx + 6.0 * s, ry, 2.0, Color::new(0.42, 1.0, 0.66, 0.85));
        p.line(rx, ry - 6.0 * s, rx, ry + 6.0 * s, 2.0, Color::new(0.42, 1.0, 0.66, 0.85));
        p.circle_lines(rx, ry, 10.0 * s, 0.9, Color::new(0.42, 1.0, 0.66, 0.4 * f + 0.3));
    }
    if t.emp_t > 0.0 {
        // EMP-stunned: electric jitter around the turret ring
        let f = (t.emp_t / tanksim::EMP_TIME).clamp(0.0, 1.0);
        let (tx, ty) = v.pt(t.pos);
        for k in 0..5 {
            let a = app.clock * 21.0 + k as f32 * 1.9;
            let r0 = 15.0 + ((a * 3.1).sin() * 3.0);
            let seg = Vec2::from_angle(a) * r0 * s;
            let seg2 = Vec2::from_angle(a + 0.5) * (r0 + 4.0) * s;
            let (x0, y0) = (tx + seg.x, ty + seg.y);
            let (x1, y1) = (tx + seg2.x, ty + seg2.y);
            p.line(x0, y0, x1, y1, 1.3, Color::new(0.62, 0.75, 1.0, 0.5 * f + 0.3));
        }
        p.circle_lines(tx, ty, 13.0 * s, 1.0, Color::new(0.62, 0.75, 1.0, 0.35));
    }

    if id < app.hit_flash.len() && app.hit_flash[id] > 0.01 {
        p.quad(
            cx,
            cy,
            31.0 * s,
            22.0 * s,
            t.body_ang,
            Color::new(1.0, 1.0, 1.0, app.hit_flash[id] * 0.3),
        );
    }

    // player-pilot marker
    if app.player == Some(id) {
        let pulse = 0.55 + 0.2 * (app.clock * 5.0).sin();
        p.circle_lines(cx, cy, 27.0 * s, 1.6, Color::new(1.0, 0.95, 0.6, pulse));
        p.text_center(
            &app.fonts.bold,
            "YOU",
            cx,
            cy - 44.0 * s,
            11.0,
            Color::new(1.0, 0.95, 0.6, 0.95),
        );
        // aim reticle at the cursor-driven turret heading
        let aim = t.pos + Vec2::from_angle(t.turret_ang) * 260.0;
        let (ax, ay) = v.pt(aim);
        p.circle_lines(ax, ay, 7.0 * s, 1.0, Color::new(1.0, 0.95, 0.6, 0.4));
        p.line(ax - 11.0 * s, ay, ax - 4.0 * s, ay, 1.0, Color::new(1.0, 0.95, 0.6, 0.4));
        p.line(ax + 4.0 * s, ay, ax + 11.0 * s, ay, 1.0, Color::new(1.0, 0.95, 0.6, 0.4));
    }

    // health + reload + skill readiness
    let hp_cap = tanksim::hp_cap(t.role);
    let frac = (t.hp / hp_cap).clamp(0.0, 1.0);
    let w = if warden { 54.0 } else { 42.0 } * s;
    let hy = cy - 27.0 * sc * s;
    p.rect(
        cx - w * 0.5 - 1.0,
        hy - 1.0,
        w + 2.0,
        4.6 * s,
        Color::new(0.0, 0.0, 0.0, 0.75),
    );
    p.rect(cx - w * 0.5, hy, w * frac, 2.8 * s, hp_color(frac));
    p.rect(
        cx - w * 0.5,
        hy + 3.4 * s,
        w * (1.0 - (t.cooldown / app.world.tuning.fire_cooldown).clamp(0.0, 1.0)),
        1.0 * s,
        Color::new(c.r, c.g, c.b, 0.55),
    );
    // five skill cooldown pips: full = ready, partial = recharging
    let pip_w = (w - 4.0 * 1.5) / 5.0;
    for k in 0..5 {
        let px0 = cx - w * 0.5 + k as f32 * (pip_w + 1.5);
        let ready = t.skill_ready(k);
        let pc = [
            Color::new(1.0, 0.92, 0.5, 1.0),
            Color::new(0.42, 1.0, 0.66, 1.0),
            Color::new(0.42, 1.0, 0.66, 1.0),
            Color::new(0.75, 0.8, 0.9, 1.0),
            Color::new(1.0, 0.68, 0.3, 1.0),
        ][k];
        let (pr, pg, pb, pa) = (pc.r, pc.g, pc.b, pc.a);
        p.rect(px0, hy + 5.6 * s, pip_w, 1.6 * s, Color::new(0.0, 0.0, 0.0, 0.55));
        p.rect(
            px0,
            hy + 5.6 * s,
            pip_w * ready,
            1.6 * s,
            Color::new(
                pr * (0.35 + 0.65 * ready),
                pg * (0.35 + 0.65 * ready),
                pb * (0.35 + 0.65 * ready),
                pa * (0.4 + 0.6 * ready),
            ),
        );
    }
    p.text_center(
        &app.fonts.mono,
        if warden { "WARDEN" } else { CALLSIGNS[id % CALLSIGNS.len()] },
        cx,
        hy - 12.0 * s,
        if warden { 8.0 } else { 9.0 },
        if warden {
            warden_col(0.85)
        } else {
            Color::new(1.0, 1.0, 1.0, 0.55)
        },
    );

    if app.focus == Some(id) {
        let r = 27.0 * s;
        let l = 8.0 * s;
        let cc = Color::new(c.r, c.g, c.b, 0.85);
        for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            p.line(
                cx + sx * r,
                cy + sy * r,
                cx + sx * r - sx * l,
                cy + sy * r,
                1.6,
                cc,
            );
            p.line(
                cx + sx * r,
                cy + sy * r,
                cx + sx * r,
                cy + sy * r - sy * l,
                1.6,
                cc,
            );
        }
    }
}

fn draw_focus_chip(app: &App, p: &Painter) {
    let Some(id) = app.focus else {
        return;
    };
    let t = &app.world.tanks[id];
    let c = if t.is_warden() {
        warden_col(1.0)
    } else {
        tank_color(id)
    };
    let x = ARENA_X + 16.0;
    let y = ARENA_Y + 16.0;
    let w = 262.0;
    p.round_rect(x, y, w, 28.0, 0.25, Color::new(0.03, 0.06, 0.1, 0.85));
    p.round_lines(x, y, w, 28.0, 0.25, 1.0, Color::new(c.r, c.g, c.b, 0.35));
    p.circle(x + 16.0, y + 14.0, 4.0, c);
    let piloted = if app.player == Some(id) { " // PILOTED" } else { "" };
    let name = if t.is_warden() { "WARDEN" } else { CALLSIGNS[id % CALLSIGNS.len()] };
    let id_label = if t.is_warden() {
        "W-01".to_string()
    } else {
        format!("NT-{:02}", id + 1)
    };
    p.text(
        &app.fonts.semi,
        &format!("INSPECT  {} // {}{}", id_label, name, piloted),
        x + 28.0,
        y + 7.0,
        12.0,
        col(C_TEXT, 0.92),
    );
    let status = if t.alive { "SENSORS LIVE" } else { "UNIT DOWN" };
    p.text(
        &app.fonts.mono,
        status,
        x + 28.0,
        y + 21.0,
        8.5,
        col(C_DIM, 0.9),
    );
    let cap = tanksim::hp_cap(t.role);
    let hp = clamp01(t.hp / cap.max(1.0));
    p.rect(
        x + w - 74.0,
        y + 13.0,
        58.0,
        4.0,
        Color::new(0.0, 0.0, 0.0, 0.6),
    );
    p.rect(x + w - 74.0, y + 13.0, 58.0 * hp, 4.0, hp_color(hp));
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn draw_kill_feed(app: &App, p: &Painter) {
    let mut y = ARENA_Y + ARENA_H - 52.0;
    let mut shown = 0;
    for e in app.feed.iter().rev() {
        if shown >= 5 {
            break;
        }
        let age = app.clock - e.t;
        if age > 6.0 {
            continue;
        }
        let fade = if age > 5.0 {
            (6.0 - age).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let kc = if e.killer < app.world.tanks.len() && app.world.tanks[e.killer].is_warden() {
            warden_col(1.0)
        } else {
            tank_color(e.killer)
        };
        let vc = if e.victim < app.world.tanks.len() && app.world.tanks[e.victim].is_warden() {
            warden_col(1.0)
        } else {
            tank_color(e.victim)
        };
        let kname = if e.killer < app.world.tanks.len() && app.world.tanks[e.killer].is_warden() {
            "WARDEN"
        } else {
            CALLSIGNS[e.killer % CALLSIGNS.len()]
        };
        let vname = if e.victim < app.world.tanks.len() && app.world.tanks[e.victim].is_warden() {
            "WARDEN"
        } else {
            CALLSIGNS[e.victim % CALLSIGNS.len()]
        };
        let mid = "  eliminated  ";
        let w = p.text_w(&app.fonts.semi, kname, 12.0)
            + p.text_w(&app.fonts.medium, mid, 11.0)
            + p.text_w(&app.fonts.semi, vname, 12.0)
            + 30.0;
        let x = ARENA_X + 16.0;
        p.round_rect(
            x,
            y - 19.0,
            w,
            25.0,
            0.3,
            Color::new(0.02, 0.04, 0.07, 0.8 * fade),
        );
        p.rect(
            x,
            y - 19.0,
            2.5,
            25.0,
            Color::new(kc.r, kc.g, kc.b, 0.85 * fade),
        );
        let mut tx = x + 11.0;
        p.text(
            &app.fonts.semi,
            kname,
            tx,
            y - 12.0,
            12.0,
            Color::new(kc.r, kc.g, kc.b, fade),
        );
        tx += p.text_w(&app.fonts.semi, kname, 12.0);
        p.text(
            &app.fonts.medium,
            mid,
            tx,
            y - 11.5,
            11.0,
            Color::new(0.55, 0.62, 0.72, fade),
        );
        tx += p.text_w(&app.fonts.medium, mid, 11.0);
        p.text(
            &app.fonts.semi,
            vname,
            tx,
            y - 12.0,
            12.0,
            Color::new(vc.r * 0.8, vc.g * 0.8, vc.b * 0.8, fade * 0.9),
        );
        y -= 29.0;
        shown += 1;
    }
}

fn draw_banner(app: &App, p: &Painter) {
    let Some(b) = &app.banner else {
        return;
    };
    let t = b.t;
    let a = if t > b.max - 0.4 {
        ((b.max - t) / 0.4).clamp(0.0, 1.0)
    } else if t < 0.5 {
        (t / 0.5).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let cx = ARENA_X + ARENA_W * 0.5;
    let cy = ARENA_Y + ARENA_H * 0.34;
    let colr = Color::new(b.color.r, b.color.g, b.color.b, a);
    let dim = Color::new(0.7, 0.8, 0.9, a * 0.65);
    p.rect(
        cx - 300.0,
        cy - 13.0,
        600.0,
        118.0,
        Color::new(0.01, 0.02, 0.04, a * 0.55),
    );
    p.line(
        cx - 340.0,
        cy + 24.0,
        cx - 120.0,
        cy + 24.0,
        1.0,
        Color::new(b.color.r, b.color.g, b.color.b, a * 0.4),
    );
    p.line(
        cx + 120.0,
        cy + 24.0,
        cx + 340.0,
        cy + 24.0,
        1.0,
        Color::new(b.color.r, b.color.g, b.color.b, a * 0.4),
    );
    p.text_center(&app.fonts.bold, &b.title, cx, cy, 46.0, colr);
    p.text_center(&app.fonts.mono, &b.sub, cx, cy + 64.0, 12.0, dim);
}
