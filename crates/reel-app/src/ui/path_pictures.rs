//! The sound path: a box per level from the keys to the output, and under it in words the levels
//! that let nothing through, or a short summary when every one does.

use super::com_pictures::line;
use super::paint::{DIM, KEY, Pen, TEXT, WARN};
use crate::panel::path::{Stage, summary, troubles};
use egui::{Align2, CornerRadius, Rect, pos2, vec2};

/// The least height a line of words takes.
const ROW: f32 = 13.0;
const GAP: f32 = 3.0;

/// The boxes' places: in one row, or in two where that is what their words need and leaves room
/// for the lines under them. The last says whether the words fit at all.
fn boxes(pen: &Pen, r: Rect, stages: &[Stage], unit: f32) -> (Vec<Rect>, bool) {
    let h = (unit * 1.2).max(ROW);
    let laid = |rows: usize, h: f32| -> Vec<Rect> {
        let cols = stages.len().div_ceil(rows).max(1);
        let w = (r.width() - GAP * (cols as f32 - 1.0)) / cols as f32;
        let at = |k: usize| vec2((k % cols) as f32 * (w + GAP), (k / cols) as f32 * (h + GAP));
        (0..stages.len()).map(|k| Rect::from_min_size(r.min + at(k), vec2(w, h))).collect()
    };
    for rows in [1, 2] {
        let cells = laid(rows, h);
        let words = cells.iter().zip(stages).all(|(c, s)| pen.fits(c.shrink2(vec2(1.0, 0.0)), &s.short, 1));
        if words && r.height() - rows as f32 * (h + GAP) >= 4.0 * ROW {
            return (cells, true);
        }
    }
    (laid(1, unit * 0.5), false)
}

pub fn draw(pen: &mut Pen, r: Rect, stages: &[Stage], unit: f32) {
    let r = r.shrink2(vec2(2.0, 1.0));
    let (cells, words) = boxes(pen, r, stages, unit);
    for (cell, s) in cells.iter().zip(stages) {
        pen.painter.rect_filled(*cell, CornerRadius::same(3), if s.stops { WARN } else { KEY });
        if words {
            pen.text(cell.shrink2(vec2(1.0, 0.0)), &s.short, unit * 0.85, TEXT, Align2::CENTER_CENTER, 1);
        }
    }
    let top = cells.last().map_or(r.top(), |c| c.bottom()) + GAP;
    let list = Rect::from_min_max(pos2(r.left(), top), r.max);
    let room = ((list.height() / ROW) as usize).max(1);
    let bad = troubles(stages);
    let (said, col) = if bad.is_empty() { (summary(stages, room), DIM) } else { (bad, WARN) };
    let cols = said.len().div_ceil(room).max(1);
    let rows = said.len().div_ceil(cols).max(1);
    let (w, h) = (list.width() / cols as f32, (list.height() / rows as f32).min(unit * 1.5));
    for (k, text) in said.iter().enumerate() {
        let at = list.min + vec2((k / rows) as f32 * w, (k % rows) as f32 * h);
        let first = col == DIM && k == 0;
        let ink = if first { TEXT } else { col };
        line(pen, Rect::from_min_size(at, vec2(w - GAP, h)), text, unit, ink, Align2::LEFT_CENTER);
    }
}
