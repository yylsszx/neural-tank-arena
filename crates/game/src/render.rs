use macroquad::prelude::*;
use tanksim::{Tile, Vec2, FIRE_COOLDOWN, TILE, WORLD_H, WORLD_W};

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

pub fn draw_arena(app: &App, p: &Painter, v: &View) {
    let ax = v.ox;
    let ay = v.oy;
    let aw = WORLD_W * v.scale;
    let ah = WORLD_H * v.scale;

    // letterbox / backing plate
    p.rect(ARENA_X, ARENA_Y, ARENA_W, ARENA_H, col(0x03060B, 1.0));
    // floor
    p.rect(ax, ay, aw, ah, col(0x0A101B, 1.0));

    // fine + major grid
    let ts = TILE * v.scale;
    for x in 0..=tanksim::MAP_W {
        let sx = ax + x as f32 * ts;
        let major = x % 4 == 0;
        p.line(
            sx,
            ay,
            sx,
            ay + ah,
            1.0,
            Color::new(0.18, 0.35, 0.5, if major { 0.055 } else { 0.022 }),
        );
    }
    for y in 0..=tanksim::MAP_H {
        let sy = ay + y as f32 * ts;
        let major = y % 4 == 0;
        p.line(
            ax,
            sy,
            ax + aw,
            sy,
            1.0,
            Color::new(0.18, 0.35, 0.5, if major { 0.055 } else { 0.022 }),
        );
    }

    // faint arena watermark
    p.text_center(
        &app.fonts.bold,
        "NEURAL",
        ax + aw * 0.5,
        ay + ah * 0.44,
        170.0 * v.scale,
        Color::new(0.25, 0.75, 1.0, 0.028),
    );
    p.text_center(
        &app.fonts.bold,
        "ARENA",
        ax + aw * 0.5,
        ay + ah * 0.56,
        170.0 * v.scale,
        Color::new(0.25, 0.75, 1.0, 0.018),
    );

    // walls
    for ty in 0..tanksim::MAP_H {
        for tx in 0..tanksim::MAP_W {
            match app.world.arena.tiles[tanksim::Arena::idx(tx, ty)] {
                Tile::Empty => {}
                Tile::Steel => draw_steel(p, ax + tx as f32 * ts, ay + ty as f32 * ts, ts, tx, ty),
                Tile::Brick(hp) => {
                    draw_brick(p, ax + tx as f32 * ts, ay + ty as f32 * ts, ts, tx, ty, hp)
                }
            }
        }
    }

    // sensor overlay for the inspected tank
    if let Some(id) = app.focus {
        draw_sensors(app, p, v, id);
    }

    // tread marks
    app.fx.draw_tracks(p, v);

    // smoke screens (block line of sight both ways)
    for s in app.world.smokes.iter() {
        let f = (s.t / tanksim::SMOKE_LIFE).clamp(0.0, 1.0);
        let (x, y) = v.pt(s.pos);
        let r = tanksim::SMOKE_RADIUS * v.scale;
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
        let tail = b.pos - b.vel * 0.026;
        let (tx, ty) = v.pt(tail);
        let c = tank_color(b.owner);
        p.line(tx, ty, x, y, 3.2 * v.scale, Color::new(c.r, c.g, c.b, 0.18));
        p.line(
            tx,
            ty,
            x,
            y,
            1.25 * v.scale,
            Color::new(1.0, 0.93, 0.7, 0.95),
        );
        p.circle(x, y, 2.1 * v.scale, Color::new(1.0, 1.0, 0.85, 0.95));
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
            let c = tank_color(t.id);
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
            let _ = c;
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

    draw_focus_chip(app, p);
    draw_kill_feed(app, p);
    draw_banner(app, p);
}

fn draw_steel(p: &Painter, x: f32, y: f32, s: f32, tx: usize, ty: usize) {
    p.rect(x, y, s, s, col(0x111C2A, 1.0));
    p.rect(
        x + s * 0.055,
        y + s * 0.055,
        s * 0.89,
        s * 0.89,
        col(0x243449, 1.0),
    );
    p.rect(
        x + s * 0.08,
        y + s * 0.08,
        s * 0.84,
        s * 0.84,
        col(0x1C2A3C, 1.0),
    );
    // bevel
    p.line(
        x + s * 0.08,
        y + s * 0.08,
        x + s * 0.92,
        y + s * 0.08,
        s * 0.055,
        col(0x3B5470, 0.8),
    );
    p.line(
        x + s * 0.08,
        y + s * 0.08,
        x + s * 0.08,
        y + s * 0.92,
        s * 0.055,
        col(0x3B5470, 0.8),
    );
    p.line(
        x + s * 0.08,
        y + s * 0.92,
        x + s * 0.92,
        y + s * 0.92,
        s * 0.05,
        col(0x070D15, 0.9),
    );
    p.line(
        x + s * 0.92,
        y + s * 0.08,
        x + s * 0.92,
        y + s * 0.92,
        s * 0.05,
        col(0x070D15, 0.9),
    );
    // rivets
    for (rx, ry) in [(0.2f32, 0.2f32), (0.8, 0.2), (0.2, 0.8), (0.8, 0.8)] {
        p.circle(x + s * rx, y + s * ry, s * 0.032, col(0x4C6685, 0.9));
    }
    if (tx * 7 + ty * 13) % 19 == 0 {
        p.line(
            x + s * 0.18,
            y + s * 0.8,
            x + s * 0.8,
            y + s * 0.18,
            s * 0.035,
            col(0xFFB347, 0.18),
        );
    }
}

fn draw_brick(p: &Painter, x: f32, y: f32, s: f32, tx: usize, ty: usize, hp: f32) {
    p.rect(x, y, s, s, col(0x24140F, 1.0));
    let hue = ((tx * 73 + ty * 151) % 3) as usize;
    let base = [0x8A4A31u32, 0x9C5338, 0x76402C][hue];
    let dmg = (1.0 - hp / 52.0).clamp(0.0, 1.0);
    let inset = s * 0.055;
    let gap = s * 0.045;
    let bw = (s - inset * 2.0 - gap) * 0.5;
    let bh = (s - inset * 2.0 - gap) * 0.5;
    for by in 0..2 {
        for bx in 0..2 {
            let xx = x + inset + bx as f32 * (bw + gap);
            let yy = y + inset + by as f32 * (bh + gap);
            let shade = if (bx + by + hue) % 2 == 0 { 1.0 } else { 0.9 };
            p.rect(
                xx,
                yy,
                bw,
                bh,
                Color::new(
                    ((base >> 16) & 255) as f32 / 255.0 * shade,
                    ((base >> 8) & 255) as f32 / 255.0 * shade,
                    (base & 255) as f32 / 255.0 * shade,
                    1.0,
                ),
            );
            p.line(
                xx,
                yy,
                xx + bw,
                yy,
                s * 0.025,
                Color::new(1.0, 0.75, 0.55, 0.12),
            );
        }
    }
    if dmg > 0.2 {
        let n = if dmg > 0.65 { 3 } else { 2 };
        for k in 0..n {
            let ox = ((tx * 31 + ty * 17 + k * 13) % 20) as f32 / 20.0;
            let oy = ((tx * 11 + ty * 29 + k * 7) % 20) as f32 / 20.0;
            let x0 = x + s * (0.2 + ox * 0.55);
            let y0 = y + s * (0.2 + oy * 0.55);
            p.line(
                x0,
                y0,
                x0 + s * 0.16,
                y0 + s * 0.1,
                s * 0.035,
                Color::new(0.06, 0.03, 0.02, 0.8),
            );
        }
        if dmg > 0.65 {
            p.rect(
                x + s * 0.42,
                y + s * 0.1,
                s * 0.12,
                s * 0.2,
                Color::new(0.05, 0.02, 0.02, 0.35),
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
        let r = 180.0;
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
    for k in 0..8 {
        let off = k as f32 * PI * 0.25;
        let dir = Vec2::from_angle(t.body_ang + off);
        let d = app.world.arena.ray(t.pos, dir, 300.0);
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
    let c = tank_color(id);
    let s = v.scale;
    let (cx, cy) = v.pt(t.pos);

    p.ellipse(
        cx + 4.0 * s,
        cy + 6.0 * s,
        21.0 * s,
        15.0 * s,
        t.body_ang,
        Color::new(0.0, 0.0, 0.0, 0.38),
    );

    if app.focus == Some(id) {
        p.circle(cx, cy, 34.0 * s, Color::new(c.r, c.g, c.b, 0.07));
        p.circle_lines(cx, cy, 32.0 * s, 1.2, Color::new(c.r, c.g, c.b, 0.3));
    }

    let perp = Vec2::from_angle(t.body_ang + PI * 0.5);
    for side in [-1.0f32, 1.0] {
        let tp = t.pos + perp * (side * 10.5);
        let (tx, ty) = v.pt(tp);
        p.quad(tx, ty, 34.0 * s, 8.0 * s, t.body_ang, col(0x080C12, 1.0));
        p.quad(tx, ty, 30.0 * s, 5.0 * s, t.body_ang, col(0x121B27, 1.0));
        for k in 0..4 {
            let off = ((k as f32 * 9.0 + t.track_phase * 1.6) % 34.0) - 17.0;
            let q = tp + Vec2::from_angle(t.body_ang) * off;
            let a = q + perp * 3.4;
            let b = q - perp * 3.4;
            let (axq, ayq) = v.pt(a);
            let (bxq, byq) = v.pt(b);
            p.line(axq, ayq, bxq, byq, 1.1 * s, col(0x2A3949, 0.9));
        }
    }

    // hull
    p.quad(cx, cy, 29.0 * s, 20.0 * s, t.body_ang, col(0x151F2D, 1.0));
    p.quad(cx, cy, 24.0 * s, 15.0 * s, t.body_ang, col(0x202E40, 1.0));
    // accent nose
    let dir = Vec2::from_angle(t.body_ang);
    let (nx, ny) = v.pt(t.pos + dir * 10.0);
    p.quad(
        nx,
        ny,
        4.5 * s,
        13.0 * s,
        t.body_ang,
        Color::new(c.r * 0.72, c.g * 0.72, c.b * 0.72, 1.0),
    );
    // rear lights
    let (rx, ry) = v.pt(t.pos - dir * 11.0);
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

    // turret + barrel
    let tdir = Vec2::from_angle(t.turret_ang);
    let recoil = (t.fire_anim / 0.14).clamp(0.0, 1.0) * 5.0;
    let base = t.pos + tdir * (8.0 - recoil);
    let (bx, by) = v.pt(base + tdir * 10.0);
    p.quad(bx, by, 21.0 * s, 5.2 * s, t.turret_ang, col(0x0B121B, 1.0));
    let (b2x, b2y) = v.pt(base + tdir * 10.0 - Vec2::new(0.0, 1.6) * s);
    p.quad(
        b2x,
        b2y,
        20.0 * s,
        1.2 * s,
        t.turret_ang,
        Color::new(c.r, c.g, c.b, 0.5),
    );
    let (mx, my) = v.pt(base + tdir * 21.0);
    p.quad(mx, my, 5.0 * s, 8.0 * s, t.turret_ang, col(0x1A2737, 1.0));

    p.circle(cx, cy, 10.0 * s, col(0x0C131D, 1.0));
    p.circle(
        cx,
        cy,
        8.0 * s,
        Color::new(c.r * 0.42, c.g * 0.42, c.b * 0.42, 1.0),
    );
    p.circle(
        cx,
        cy,
        4.5 * s,
        Color::new(c.r * 0.8, c.g * 0.8, c.b * 0.8, 1.0),
    );
    p.circle(cx, cy, 1.8 * s, col(0x0B1119, 1.0));

    if t.shield > 0.0 {
        let pulse = 0.35 + 0.25 * (app.clock * 9.0).sin().abs();
        p.circle_lines(cx, cy, 24.0 * s, 1.2, Color::new(c.r, c.g, c.b, pulse));
        for k in 0..8 {
            let a = app.clock * 2.6 + k as f32 * std::f32::consts::TAU / 8.0;
            let d = Vec2::from_angle(a);
            let (x0, y0) = v.pt(t.pos + d * 24.0);
            let (x1, y1) = v.pt(t.pos + d * 28.0);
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

    if app.hit_flash[id] > 0.01 {
        p.quad(
            cx,
            cy,
            31.0 * s,
            22.0 * s,
            t.body_ang,
            Color::new(1.0, 1.0, 1.0, app.hit_flash[id] * 0.3),
        );
    }

    // health + reload + skill readiness
    let frac = (t.hp / tanksim::TANK_HP).clamp(0.0, 1.0);
    let w = 42.0 * s;
    let hy = cy - 27.0 * s;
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
        w * (1.0 - (t.cooldown / FIRE_COOLDOWN).clamp(0.0, 1.0)),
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
        CALLSIGNS[id],
        cx,
        hy - 12.0 * s,
        9.0,
        Color::new(1.0, 1.0, 1.0, 0.55),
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
    let c = tank_color(id);
    let x = ARENA_X + 16.0;
    let y = ARENA_Y + 16.0;
    let w = 262.0;
    p.round_rect(x, y, w, 28.0, 0.25, Color::new(0.03, 0.06, 0.1, 0.85));
    p.round_lines(x, y, w, 28.0, 0.25, 1.0, Color::new(c.r, c.g, c.b, 0.35));
    p.circle(x + 16.0, y + 14.0, 4.0, c);
    p.text(
        &app.fonts.semi,
        &format!("INSPECT  NT-{:02} // {}", id + 1, CALLSIGNS[id]),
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
    let hp = clamp01(t.hp / 100.0);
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
    let mut y = ARENA_Y + ARENA_H - 20.0;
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
        let kc = tank_color(e.killer);
        let vc = tank_color(e.victim);
        let kname = CALLSIGNS[e.killer];
        let vname = CALLSIGNS[e.victim];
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
        cx - 260.0,
        cy - 13.0,
        520.0,
        118.0,
        Color::new(0.01, 0.02, 0.04, a * 0.55),
    );
    p.line(
        cx - 300.0,
        cy + 24.0,
        cx - 120.0,
        cy + 24.0,
        1.0,
        Color::new(b.color.r, b.color.g, b.color.b, a * 0.4),
    );
    p.line(
        cx + 120.0,
        cy + 24.0,
        cx + 300.0,
        cy + 24.0,
        1.0,
        Color::new(b.color.r, b.color.g, b.color.b, a * 0.4),
    );
    p.text_center(&app.fonts.bold, &b.title, cx, cy, 46.0, colr);
    p.text_center(&app.fonts.mono, &b.sub, cx, cy + 64.0, 12.0, dim);
}
