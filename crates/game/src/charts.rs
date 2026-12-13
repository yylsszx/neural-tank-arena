//! Small in-house chart kit for the ladder page: multi-series line charts
//! on the Painter's design grid (no texture atlases, no deps). Series are
//! drawn with 1.6px lines, 2px markers on the last point, a 5-lane grid,
//! an auto-fitted value range and an inline legend.

use macroquad::prelude::*;

use crate::theme::{col, Fonts, Painter, C_BORDER, C_DIM, C_DIMMER, C_TEXT};

pub struct Series<'a> {
    pub label: &'a str,
    pub color: Color,
    pub data: &'a [f32],
}

/// Draw a line chart card at (x, y) of w x h design units. Returns the
/// legend line height used, so callers can stack charts.
pub fn line_chart(p: &Painter, f: &Fonts, x: f32, y: f32, w: f32, h: f32, title: &str, series: &[Series]) {
    // card
    p.round_rect(x, y, w, h, 0.04, col(crate::theme::C_PANEL, 0.96));
    p.round_lines(x, y, w, h, 0.04, 1.0, col(C_BORDER, 0.9));
    let pad_l = 14.0;
    let pad_r = 14.0;
    let pad_t = 30.0;
    let pad_b = 16.0;
    p.text(&f.semi, title, x + pad_l, y + 10.0, 15.0, col(C_TEXT, 0.95));

    let plot_x = x + pad_l;
    let plot_y = y + pad_t;
    let plot_w = w - pad_l - pad_r;
    let plot_h = h - pad_t - pad_b;

    let has_any = series.iter().any(|s| s.data.len() >= 2);
    if !has_any {
        p.text(
            &f.medium,
            "—",
            x + w * 0.5 - 4.0,
            plot_y + plot_h * 0.5 - 6.0,
            13.0,
            col(C_DIMMER, 0.9),
        );
        return;
    }

    // value range across all series (with a little headroom)
    let mut lo = f32::MAX;
    let mut hi = f32::MIN;
    for s in series.iter() {
        for v in s.data.iter() {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
    }
    if hi - lo < 1e-3 {
        hi = lo + 1.0;
    }
    let pad_v = (hi - lo) * 0.12;
    lo -= pad_v;
    hi += pad_v;

    // 5-lane grid with axis labels
    for g in 0..=4 {
        let fy = plot_y + plot_h * (1.0 - g as f32 / 4.0);
        p.line(plot_x, fy, plot_x + plot_w, fy, 0.7, col(C_BORDER, 0.35));
        let val = lo + (hi - lo) * (g as f32 / 4.0);
        p.text(&f.mono, &format!("{:>6.0}", val), plot_x - 2.0, fy - 5.0, 7.5, col(C_DIMMER, 0.9));
    }

    // each series
    for s in series.iter() {
        let n = s.data.len();
        let n1 = (n - 1) as f32;
        let px = |i: usize| plot_x + plot_w * (i as f32 / n1);
        let py = |v: f32| plot_y + plot_h * (1.0 - (v - lo) / (hi - lo));
        for i in 0..n.saturating_sub(1) {
            p.line(
                px(i),
                py(s.data[i]),
                px(i + 1),
                py(s.data[i + 1]),
                1.8,
                Color::new(s.color.r, s.color.g, s.color.b, 0.92),
            );
        }
        if let Some(last) = s.data.last() {
            p.circle(px(n - 1), py(*last), 2.4, s.color);
        }
    }

    // legend (bottom strip, inline)
    let mut lx = plot_x;
    for s in series.iter() {
        p.rect(lx, y + h - 9.0, 9.0, 3.0, s.color);
        let tw = p.text_w(&f.mono, s.label, 9.0);
        p.text(&f.mono, s.label, lx + 13.0, y + h - 15.0, 9.0, col(C_DIM, 0.95));
        lx += 13.0 + tw + 18.0;
    }
}
