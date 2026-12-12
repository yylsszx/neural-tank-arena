use macroquad::prelude::*;
use tanksim::Vec2;

pub const BASE_W: f32 = 1920.0;
pub const BASE_H: f32 = 1080.0;

pub const HEADER_H: f32 = 96.0;
pub const ARENA_X: f32 = 32.0;
pub const ARENA_Y: f32 = 110.0;
pub const ARENA_W: f32 = 1420.0;
pub const ARENA_H: f32 = 884.0;
pub const PANEL_X: f32 = 1476.0;
pub const PANEL_Y: f32 = 110.0;
pub const PANEL_W: f32 = 412.0;
pub const PANEL_H: f32 = 884.0;
pub const CARD_X: f32 = 1488.0;
pub const CARD_Y: f32 = 158.0;
pub const CARD_W: f32 = 388.0;
pub const CARD_H: f32 = 94.0;
pub const CARD_GAP: f32 = 6.5;
pub const FOOTER_Y: f32 = 1002.0;

/// Camera mode for the battle view.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CamMode {
    /// Whole battlefield fitted into the arena frame.
    Overview,
    /// Zoomed ~1.9x onto the inspected tank, smooth follow.
    Focus,
    /// Free pan (drag) and zoom (wheel): the developer eye.
    Free,
}

/// Smoothed battle camera state.
pub struct BattleCam {
    pub mode: CamMode,
    /// Follow target in world coordinates (Focus mode).
    pub follow: Vec2,
    /// Free-mode centre in world coordinates.
    pub free_center: Vec2,
    /// Free-mode zoom multiplier over the base fit scale.
    pub free_zoom: f32,
    /// Smoothed centre actually used for rendering.
    pub smooth_center: Vec2,
    /// Smoothed zoom multiplier actually used for rendering.
    pub smooth_zoom: f32,
}

impl Default for BattleCam {
    fn default() -> Self {
        Self {
            mode: CamMode::Overview,
            follow: Vec2::new(tanksim::WORLD_W * 0.5, tanksim::WORLD_H * 0.5),
            free_center: Vec2::new(tanksim::WORLD_W * 0.5, tanksim::WORLD_H * 0.5),
            free_zoom: 1.0,
            smooth_center: Vec2::new(tanksim::WORLD_W * 0.5, tanksim::WORLD_H * 0.5),
            smooth_zoom: 1.0,
        }
    }
}

impl BattleCam {
    /// Zoom multiplier for the current mode.
    fn zoom_target(&self) -> f32 {
        match self.mode {
            CamMode::Overview => 1.0,
            CamMode::Focus => 1.9,
            CamMode::Free => self.free_zoom,
        }
    }

    fn center_target(&self) -> Vec2 {
        match self.mode {
            CamMode::Overview => Vec2::new(tanksim::WORLD_W * 0.5, tanksim::WORLD_H * 0.5),
            CamMode::Focus | CamMode::Free => {
                if self.mode == CamMode::Free {
                    self.free_center
                } else {
                    self.follow
                }
            }
        }
    }

    /// Exponential smoothing towards the mode targets.
    pub fn update(&mut self, dt: f32) {
        let k = 1.0 - (-7.0 * dt).exp();
        let ct = self.center_target();
        self.smooth_center += (ct - self.smooth_center) * k;
        let zt = self.zoom_target();
        self.smooth_zoom += (zt - self.smooth_zoom) * k;
    }

    /// Cycle Overview -> Focus -> Free.
    pub fn cycle(&mut self) {
        self.mode = match self.mode {
            CamMode::Overview => CamMode::Focus,
            CamMode::Focus => CamMode::Free,
            CamMode::Free => CamMode::Overview,
        };
    }
}

pub const C_BG: u32 = 0x04070D;
pub const C_PANEL: u32 = 0x0A111D;
pub const C_PANEL_2: u32 = 0x0C1523;
pub const C_BORDER: u32 = 0x1B2A41;
pub const C_TEXT: u32 = 0xE8F2FF;
pub const C_DIM: u32 = 0x7286A0;
pub const C_DIMMER: u32 = 0x435268;
pub const C_CYAN: u32 = 0x3BE8FF;
pub const C_ORANGE: u32 = 0xFF9F43;
pub const C_RED: u32 = 0xFF5C6C;
pub const C_GREEN: u32 = 0x6BFFA8;
pub const C_BRICK: u32 = 0x9B5A3C;

// ---- v6 HUD design tokens ----------------------------------------------
// One shared set of button/deck colours instead of ad-hoc hexes scattered
// through the drawing code: every control on screen uses exactly the same
// chrome, so hover/active states read consistently everywhere.
pub const C_BTN_BG: u32 = 0x0C1523;
pub const C_BTN_HOVER: u32 = 0x152234;
pub const C_BTN_ACTIVE: u32 = 0x123242;
pub const C_DECK_BG: u32 = 0x060B14;

pub const TANK_HEX: [u32; 8] = [
    0x3BE8FF, 0xFF9F43, 0xFF5C9D, 0x9DFF6A, 0xB48CFF, 0xFFD23F, 0xFF5C5C, 0x4DFFC3,
];

/// The Warden's order-keeper livery: cold steel-silver, worn by no brawler.
pub const WARDEN_HEX: u32 = 0xBFD4F2;

#[inline]
pub fn warden_col(a: f32) -> Color {
    col(WARDEN_HEX, a)
}

pub const CALLSIGNS: [&str; 8] = [
    "NOVA", "VIPER", "ECHO", "RAVEN", "ATLAS", "GHOST", "ONYX", "BLAZE",
];

#[inline]
pub fn col(hex: u32, a: f32) -> Color {
    Color::new(
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0,
        a,
    )
}

#[inline]
pub fn tank_color(i: usize) -> Color {
    col(TANK_HEX[i % TANK_HEX.len()], 1.0)
}

pub struct Fonts {
    pub bold: Font,
    pub semi: Font,
    pub medium: Font,
    pub mono: Font,
}

impl Fonts {
    pub fn load() -> Self {
        let bold = load_ttf_font_from_bytes(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/fonts/Rajdhani-Bold.ttf"
        )))
        .expect("bold font");
        let semi = load_ttf_font_from_bytes(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/fonts/Rajdhani-SemiBold.ttf"
        )))
        .expect("semibold font");
        let medium = load_ttf_font_from_bytes(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/fonts/Rajdhani-Medium.ttf"
        )))
        .expect("medium font");
        let mono = load_ttf_font_from_bytes(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/fonts/ShareTechMono-Regular.ttf"
        )))
        .expect("mono font");
        Self {
            bold,
            semi,
            medium,
            mono,
        }
    }
}

/// Maps 1920x1080 design coordinates onto the real window and draws shapes
/// with consistent scaling.
#[derive(Clone, Copy)]
pub struct Painter {
    pub s: f32,
    pub ox: f32,
    pub oy: f32,
}

impl Painter {
    pub fn new() -> Self {
        let sw = screen_width();
        let sh = screen_height();
        let s = (sw / BASE_W).min(sh / BASE_H);
        Self {
            s,
            ox: (sw - BASE_W * s) * 0.5,
            oy: (sh - BASE_H * s) * 0.5,
        }
    }

    #[inline]
    pub fn sx(&self, x: f32) -> f32 {
        self.ox + x * self.s
    }

    #[inline]
    pub fn sy(&self, y: f32) -> f32 {
        self.oy + y * self.s
    }

    #[inline]
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        draw_rectangle(self.sx(x), self.sy(y), w * self.s, h * self.s, color);
    }

    #[inline]
    pub fn rect_lines(&self, x: f32, y: f32, w: f32, h: f32, t: f32, color: Color) {
        draw_rectangle_lines(
            self.sx(x),
            self.sy(y),
            w * self.s,
            h * self.s,
            t * self.s,
            color,
        );
    }

    pub fn round_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
        let rr = (r * w.min(h) * 0.5).min(w * 0.5).min(h * 0.5);
        self.rect(x + rr, y, w - rr * 2.0, h, color);
        self.rect(x, y + rr, rr, h - rr * 2.0, color);
        self.rect(x + w - rr, y + rr, rr, h - rr * 2.0, color);
        for (cx, cy) in [
            (x + rr, y + rr),
            (x + w - rr, y + rr),
            (x + rr, y + h - rr),
            (x + w - rr, y + h - rr),
        ] {
            self.circle(cx, cy, rr, color);
        }
    }

    pub fn round_lines(&self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32, color: Color) {
        let rr = (r * w.min(h) * 0.5).min(w * 0.5).min(h * 0.5);
        self.line(x + rr, y, x + w - rr, y, t, color);
        self.line(x + rr, y + h, x + w - rr, y + h, t, color);
        self.line(x, y + rr, x, y + h - rr, t, color);
        self.line(x + w, y + rr, x + w, y + h - rr, t, color);
        let seg = 6;
        for (cx, cy, start) in [
            (x + rr, y + rr, std::f32::consts::PI),
            (x + w - rr, y + rr, -std::f32::consts::FRAC_PI_2),
            (x + rr, y + h - rr, std::f32::consts::FRAC_PI_2),
            (x + w - rr, y + h - rr, 0.0),
        ] {
            for k in 0..seg {
                let a0 = start + k as f32 / seg as f32 * std::f32::consts::FRAC_PI_2;
                let a1 = start + (k + 1) as f32 / seg as f32 * std::f32::consts::FRAC_PI_2;
                self.line(
                    cx + a0.cos() * rr,
                    cy + a0.sin() * rr,
                    cx + a1.cos() * rr,
                    cy + a1.sin() * rr,
                    t,
                    color,
                );
            }
        }
    }

    #[inline]
    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, t: f32, color: Color) {
        draw_line(
            self.sx(x1),
            self.sy(y1),
            self.sx(x2),
            self.sy(y2),
            (t * self.s).max(0.5),
            color,
        );
    }

    #[inline]
    pub fn circle(&self, x: f32, y: f32, r: f32, color: Color) {
        draw_circle(self.sx(x), self.sy(y), (r * self.s).max(0.2), color);
    }

    #[inline]
    pub fn circle_lines(&self, x: f32, y: f32, r: f32, t: f32, color: Color) {
        draw_circle_lines(
            self.sx(x),
            self.sy(y),
            (r * self.s).max(0.2),
            (t * self.s).max(0.5),
            color,
        );
    }

    pub fn tri(&self, a: Vec2, b: Vec2, c: Vec2, color: Color) {
        draw_triangle(
            macroquad::prelude::Vec2::new(self.sx(a.x), self.sy(a.y)),
            macroquad::prelude::Vec2::new(self.sx(b.x), self.sy(b.y)),
            macroquad::prelude::Vec2::new(self.sx(c.x), self.sy(c.y)),
            color,
        );
    }

    /// Filled rotated rectangle centered at (x, y) in design space.
    pub fn quad(&self, x: f32, y: f32, w: f32, h: f32, angle: f32, color: Color) {
        let (sn, cs) = angle.sin_cos();
        let hw = w * 0.5;
        let hh = h * 0.5;
        let pts = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
        let mut spts = [macroquad::prelude::Vec2::ZERO; 4];
        for (i, (px, py)) in pts.iter().enumerate() {
            let rx = px * cs - py * sn;
            let ry = px * sn + py * cs;
            spts[i] = macroquad::prelude::Vec2::new(self.sx(x + rx), self.sy(y + ry));
        }
        draw_triangle(spts[0], spts[1], spts[2], color);
        draw_triangle(spts[0], spts[2], spts[3], color);
    }

    pub fn ellipse(&self, x: f32, y: f32, rx: f32, ry: f32, angle: f32, color: Color) {
        let (sn, cs) = angle.sin_cos();
        let n = 20;
        let center = macroquad::prelude::Vec2::new(self.sx(x), self.sy(y));
        let mut prev = macroquad::prelude::Vec2::ZERO;
        for i in 0..=n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let (sa, ca) = a.sin_cos();
            let px = ca * rx * self.s;
            let py = sa * ry * self.s;
            let p = macroquad::prelude::Vec2::new(
                center.x + px * cs - py * sn,
                center.y + px * sn + py * cs,
            );
            if i > 0 {
                draw_triangle(center, prev, p, color);
            }
            prev = p;
        }
    }

    pub fn text(&self, font: &Font, text: &str, x: f32, y: f32, size: f32, color: Color) {
        let fs = (size * self.s).round().max(1.0) as u16;
        let dim = measure_text(text, Some(font), fs, 1.0);
        draw_text_ex(
            text,
            self.sx(x),
            self.sy(y) + dim.offset_y,
            TextParams {
                font: Some(font),
                font_size: fs,
                color,
                ..Default::default()
            },
        );
    }

    pub fn text_w(&self, font: &Font, text: &str, size: f32) -> f32 {
        let fs = (size * self.s).round().max(1.0) as u16;
        measure_text(text, Some(font), fs, 1.0).width / self.s
    }

    pub fn text_right(&self, font: &Font, text: &str, right: f32, y: f32, size: f32, color: Color) {
        let w = self.text_w(font, text, size);
        self.text(font, text, right - w, y, size, color);
    }

    pub fn text_center(&self, font: &Font, text: &str, cx: f32, y: f32, size: f32, color: Color) {
        let w = self.text_w(font, text, size);
        self.text(font, text, cx - w * 0.5, y, size, color);
    }

    pub fn dashed(&self, a: Vec2, b: Vec2, t: f32, dash: f32, color: Color) {
        let d = b - a;
        let len = d.len();
        if len < 1.0 {
            return;
        }
        let dir = d * (1.0 / len);
        let mut t0 = 0.0;
        while t0 < len {
            let t1 = (t0 + dash).min(len);
            let p0 = a + dir * t0;
            let p1 = a + dir * t1;
            self.line(p0.x, p0.y, p1.x, p1.y, t, color);
            t0 += dash * 2.0;
        }
    }
}

/// World-to-design-space transform for the arena, now camera-aware.
#[derive(Clone, Copy)]
pub struct View {
    pub scale: f32,
    pub ox: f32,
    pub oy: f32,
    /// True when the view is zoomed in past the full-battle overview.
    pub zoomed: bool,
}

impl View {
    /// Base scale that fits the whole (2048x1280) battlefield into the frame.
    pub fn base_scale() -> f32 {
        (ARENA_W / tanksim::WORLD_W).min(ARENA_H / tanksim::WORLD_H)
    }

    pub fn new(camera: &BattleCam, shake: Vec2) -> Self {
        let base = Self::base_scale();
        let scale = (base * camera.smooth_zoom).max(base);
        let view_w = tanksim::WORLD_W * scale;
        let view_h = tanksim::WORLD_H * scale;
        // Centre on the camera, then clamp so we never show outside the map
        // (when zoomed out the clamps collapse to the fitted overview).
        let mut ox = ARENA_X + (ARENA_W - view_w) * 0.5
            + (camera.smooth_center.x - tanksim::WORLD_W * 0.5) * scale;
        let mut oy = ARENA_Y + (ARENA_H - view_h) * 0.5
            + (camera.smooth_center.y - tanksim::WORLD_H * 0.5) * scale;
        if view_w <= ARENA_W {
            ox = ox.clamp(ARENA_X, ARENA_X + ARENA_W - view_w);
        } else {
            ox = ARENA_X + (ARENA_W - view_w) * 0.5;
        }
        if view_h <= ARENA_H {
            oy = oy.clamp(ARENA_Y, ARENA_Y + ARENA_H - view_h);
        } else {
            oy = ARENA_Y + (ARENA_H - view_h) * 0.5;
        }
        Self {
            scale,
            ox: ox + shake.x,
            oy: oy + shake.y,
            zoomed: camera.smooth_zoom > 1.12,
        }
    }

    #[inline]
    pub fn pt(&self, v: Vec2) -> (f32, f32) {
        (self.ox + v.x * self.scale, self.oy + v.y * self.scale)
    }

    #[inline]
    pub fn len(&self, l: f32) -> f32 {
        l * self.scale
    }

    /// Screen (design) coordinates -> world coordinates.
    #[inline]
    pub fn world(&self, x: f32, y: f32) -> Vec2 {
        Vec2::new((x - self.ox) / self.scale, (y - self.oy) / self.scale)
    }
}
