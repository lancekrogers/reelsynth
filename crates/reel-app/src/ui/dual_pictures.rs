//! The dual-wave engine's screen: the waveforms down the left with the chosen one boxed, the
//! output's left channel against its right in the middle, and the filter's response below.

use super::paint::{DIM, MIN_SIZE, TEXT, hue};
use crate::panel::Hue;
use egui::{Align2, FontId, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use reel_dsp::Frame;
use reel_dsp::dual::{WAVES, dual_cutoff_hz, dual_q, wave};

/// Points of a stereo scope in `r`: the middle of the field runs up and down, the side across,
/// so a mono sound is a vertical line, left against inverted right a horizontal one, and a
/// sound spread wide an open figure. The scale follows the loudest frame, with a floor.
pub fn scope_points(frames: &[Frame], r: Rect) -> Vec<Pos2> {
    let peak = frames.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs())).max(0.05);
    let k = 0.25 * r.width().min(r.height()) / peak;
    let c = r.center();
    frames
        .iter()
        .filter(|f| f[0].is_finite() && f[1].is_finite())
        .map(|f| pos2(c.x + k * (f[0] - f[1]), c.y - k * (f[0] + f[1])))
        .collect()
}

/// The low-pass's gain at `hz` for cutoff and resonance values, in dB.
fn response_db(cutoff: f32, res: f32, hz: f32) -> f32 {
    let w = hz / dual_cutoff_hz(cutoff);
    let q = dual_q(res);
    let g = 1.0 / ((1.0 - w * w).powi(2) + (w / q).powi(2)).sqrt();
    20.0 * g.max(1e-6).log10()
}

pub fn draw(p: &Painter, r: Rect, params: &[f32; 4], scope: &[Frame], unit: f32) {
    let r = r.shrink(4.0);
    let side = (r.width() * 0.13).min(r.height() / 3.0);
    let waves = Rect::from_min_size(r.min, vec2(side, r.height()));
    let body = Rect::from_min_max(pos2(r.left() + side + 6.0, r.top()), r.max);
    sidebar(p, waves, params[0]);
    if body.width() > 1.6 * body.height() {
        let scope_box = Rect::from_min_size(body.min, vec2(body.height(), body.height()));
        let rest = Rect::from_min_max(pos2(scope_box.right() + 8.0, body.top()), body.max);
        scope_view(p, scope_box, scope, unit);
        filter(p, rest.shrink2(vec2(0.0, body.height() * 0.15)), params[2], params[3]);
    } else {
        let (top, bottom) = body.split_top_bottom_at_fraction(0.72);
        scope_view(p, top, scope, unit);
        filter(p, bottom.shrink2(vec2(0.0, 2.0)), params[2], params[3]);
    }
}

fn sidebar(p: &Painter, r: Rect, w: f32) {
    let chosen = (w.clamp(0.0, 1.0) * 3.0).round() as usize;
    let h = r.height() / WAVES.len() as f32;
    for k in 0..WAVES.len() {
        let cell = Rect::from_min_size(pos2(r.left(), r.top() + k as f32 * h), vec2(r.width(), h)).shrink(2.0);
        let icon = cell.shrink(3.0);
        let pts: Vec<Pos2> = (0..=32)
            .map(|i| i as f64 / 32.0)
            .map(|ph| {
                pos2(
                    icon.left() + ph as f32 * icon.width(),
                    icon.center().y - 0.4 * icon.height() * wave(k as f32 / 3.0, ph, 0.0) as f32,
                )
            })
            .collect();
        let col = if k == chosen { hue(Hue::Blue) } else { DIM };
        p.add(Shape::line(pts, Stroke::new(if k == chosen { 1.8 } else { 1.0 }, col)));
        if k == chosen {
            p.rect_stroke(cell, 2.0, Stroke::new(1.5, hue(Hue::Blue)), egui::StrokeKind::Inside);
        }
    }
}

fn scope_view(p: &Painter, r: Rect, frames: &[Frame], unit: f32) {
    let font = FontId::proportional((unit * 0.7).clamp(MIN_SIZE, 11.0));
    let marks = Rect::from_min_max(pos2(r.left(), r.bottom() - font.size * 1.2), r.max);
    let plot = Rect::from_min_max(r.min, pos2(r.right(), marks.top()));
    let c = plot.center();
    let half = 0.5 * plot.width().min(plot.height());
    let axis = Stroke::new(1.0, DIM.gamma_multiply(0.6));
    p.line_segment([pos2(c.x - half, c.y), pos2(c.x + half, c.y)], axis);
    p.line_segment([pos2(c.x, c.y - half), pos2(c.x, c.y + half)], axis);
    for (x, t) in [(-1.0, "-1"), (0.0, "0"), (1.0, "1")] {
        p.text(pos2(c.x + x * half, marks.center().y), Align2::CENTER_CENTER, t, font.clone(), DIM);
    }
    let pts = scope_points(frames, Rect::from_center_size(c, vec2(2.0 * half, 2.0 * half)));
    if pts.len() > 1 {
        p.add(Shape::line(pts, Stroke::new(1.2, hue(Hue::Green))));
    } else {
        p.circle_filled(c, 2.0, TEXT);
    }
}

fn filter(p: &Painter, r: Rect, cutoff: f32, res: f32) {
    let x = |hz: f32| r.left() + r.width() * (hz / 20.0).log10() / 3.0;
    let y = |db: f32| r.top() + r.height() * (1.0 - ((db + 36.0) / 54.0).clamp(0.0, 1.0));
    let pts: Vec<Pos2> = (0..=90)
        .map(|i| 20.0 * 10f32.powf(3.0 * i as f32 / 90.0))
        .map(|hz| pos2(x(hz), y(response_db(cutoff, res, hz))))
        .collect();
    p.line_segment([pos2(r.left(), y(0.0)), pos2(r.right(), y(0.0))], Stroke::new(1.0, DIM.gamma_multiply(0.5)));
    let fc = dual_cutoff_hz(cutoff).clamp(20.0, 20_000.0);
    p.line_segment([pos2(x(fc), r.top()), pos2(x(fc), r.bottom())], Stroke::new(1.0, hue(Hue::Violet)));
    p.add(Shape::line(pts, Stroke::new(1.6, TEXT)));
    p.circle_filled(pos2(x(fc), y(response_db(cutoff, res, fc))), 3.0, hue(Hue::Orange));
}
