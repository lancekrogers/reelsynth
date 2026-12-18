//! The output's channels in pairs, each with what it carries.

use super::com_pictures::{ROW, line, list, split};
use super::paint::{DIM, KEY, Pen, TEXT, WARN, hue};
use crate::panel::Hue;
use crate::panel::outs::OutsView;
use egui::{Align2, CornerRadius, Rect, Stroke, StrokeKind, pos2, vec2};

/// Below this width five pairs take the place of the settings' names.
const NARROW: f32 = 240.0;

pub fn draw(pen: &mut Pen, r: Rect, v: &OutsView, unit: f32) {
    let narrow = r.width() < NARROW;
    let area = if narrow {
        r
    } else {
        let (left, right) = split(r, 0.3, 10.0);
        list(pen, left, &v.names, v.at, unit);
        right
    };
    // The pairs and the line under them come first: what is left is for the devices.
    let left = area.height() - 3.0 * ROW;
    let shown = if narrow || left < 2.0 * ROW { 1 } else { 2 };
    let row = (unit * 1.4).max(ROW).min(left / shown as f32);
    let mut y = area.top();
    let mut next = |h: f32| {
        let b = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), h));
        y += h;
        b
    };
    let devices = [("sound out", &v.output), ("sound in", &v.input)];
    for (name, device) in devices.into_iter().take(shown) {
        let (a, b) = split(next(row), if narrow { 0.32 } else { 0.28 }, 4.0);
        line(pen, a, name, unit * 0.95, DIM, Align2::LEFT_CENTER);
        line(pen, b, device, unit * 0.95, TEXT, Align2::LEFT_CENTER);
    }
    let rest = area.height() - shown as f32 * row;
    let foot = (2.0 * row).min((rest - 2.0 * ROW).max(ROW));
    pairs(pen, next((rest - foot).min(4.0 * row)).shrink2(vec2(0.0, 1.0)), v, unit);
    let words = next(foot);
    let (said, c) = v.short.as_ref().map_or((&v.foot, DIM), |s| (s, WARN));
    let rows = if words.height() >= 2.0 * ROW { 2 } else { 1 };
    match said.iter().find(|s| pen.fits(words, s, rows)) {
        Some(s) => pen.text(words, s, unit * 0.85, c, Align2::LEFT_CENTER, rows),
        None => line(pen, words, &said[1], unit * 0.85, c, Align2::LEFT_CENTER),
    }
}

/// A box for each pair: its channels over what it carries, outlined where the keys are heard.
fn pairs(pen: &mut Pen, r: Rect, v: &OutsView, unit: f32) {
    let w = (r.width() / v.pairs.len().max(1) as f32).min(r.width() / 3.0);
    for (i, (channels, what, keys)) in v.pairs.iter().enumerate() {
        let b = Rect::from_min_size(r.min + vec2(i as f32 * w, 0.0), vec2(w, r.height())).shrink2(vec2(1.0, 0.0));
        let edge = if *keys { hue(Hue::Orange) } else { KEY };
        pen.painter.rect_stroke(b, CornerRadius::same(3), Stroke::new(1.0, edge), StrokeKind::Inside);
        let (top, bottom) = (b.with_max_y(b.center().y), b.with_min_y(b.center().y));
        line(pen, top, channels, unit, hue(Hue::Orange), Align2::CENTER_CENTER);
        line(pen, bottom, what, unit, TEXT, Align2::CENTER_CENTER);
    }
}
