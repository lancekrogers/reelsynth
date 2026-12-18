//! The sequencers' and the tempo's pictures: the step grid (tapped to set steps), the note
//! loop's notes, and the beat with the tempo.

use super::paint::{ARMED, DIM, KEY, TEXT, hue};
use crate::panel::{Hue, SeqView, TempoView};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};
use reel_core::seq::{NOTE_VALUES, STEPS, SeqKind, TRIGGERS};

const COLUMNS: usize = 8;
/// Notes of the note loop shown at once.
const SHOWN: usize = 16;

fn cells(r: Rect, n: usize) -> impl Iterator<Item = Rect> {
    let r = r.shrink(6.0);
    let rows = n.div_ceil(COLUMNS).max(1);
    let gap = 4.0;
    let w = (r.width() - gap * (COLUMNS - 1) as f32) / COLUMNS as f32;
    let h = ((r.height() - gap * (rows - 1) as f32) / rows as f32).min(w * 1.2);
    let top = r.center().y - (h * rows as f32 + gap * (rows - 1) as f32) / 2.0;
    (0..n).map(move |i| {
        let (row, col) = (i / COLUMNS, i % COLUMNS);
        let min = pos2(r.left() + col as f32 * (w + gap), top + row as f32 * (h + gap));
        Rect::from_min_size(min, vec2(w, h))
    })
}

pub fn step_cell(r: Rect, i: usize) -> Option<Rect> {
    cells(r, STEPS).nth(i)
}

/// The step of the grid under `p`, if any.
pub fn cell_at(r: Rect, p: Pos2) -> Option<usize> {
    cells(r, STEPS).position(|c| c.expand(2.0).contains(p))
}

/// Where the orange line that says the notes are held goes: under the title, whose letters
/// reach a little into the picture.
pub fn hold_y(r: Rect, unit: f32) -> f32 {
    r.top() + unit * 0.3 + 2.0
}

pub fn draw(p: &Painter, r: Rect, s: &SeqView, unit: f32) {
    if s.phrase.hold && s.phrase.kind.stores_notes() {
        let y = hold_y(r, unit);
        p.line_segment([pos2(r.left() + 6.0, y), pos2(r.right() - 6.0, y)], Stroke::new(2.5, hue(Hue::Orange)));
    }
    match s.kind {
        Some(SeqKind::Steps) => grid(p, r, s, unit),
        Some(SeqKind::Arp) => super::key_pictures::arpeggiator(p, r, s, unit),
        Some(SeqKind::Latch) => super::key_pictures::latch(p, r, s, unit),
        Some(SeqKind::Pairs) => super::play_pictures::pairs(p, r, s, unit),
        Some(SeqKind::Line) => super::play_pictures::line(p, r, s, unit),
        Some(SeqKind::Bounce) => super::play_pictures::bounce(p, r, s, unit),
        _ => notes(p, r, s, unit),
    }
}

fn cell(p: &Painter, c: Rect, text: &str, fill: Color32, edge: Color32, unit: f32) {
    p.rect_filled(c, 4.0, fill);
    p.rect_stroke(c, 4.0, Stroke::new(1.5, edge), StrokeKind::Inside);
    if !text.is_empty() {
        let size = (unit * 0.95).min(c.height() * 0.4);
        p.text(c.center(), Align2::CENTER_CENTER, text, FontId::proportional(size), TEXT);
    }
}

fn grid(p: &Painter, r: Rect, s: &SeqView, unit: f32) {
    let start = s.phrase.start as usize;
    for (i, c) in cells(r, STEPS).enumerate() {
        let used = (i + STEPS - start) % STEPS < s.length;
        let set = s.cells.get(i).is_some_and(|t| !t.is_empty());
        let fill = match (s.at == Some(i), set) {
            (true, _) => TEXT.gamma_multiply(0.45),
            (false, true) => hue(Hue::Green).gamma_multiply(if used { 0.35 } else { 0.12 }),
            (false, false) => KEY.gamma_multiply(if used { 0.6 } else { 0.2 }),
        };
        let edge = DIM.gamma_multiply(if used { 0.8 } else { 0.3 });
        let text = s.cells.get(i).map(String::as_str).unwrap_or("");
        cell(p, c, text, fill, edge, unit);
        if s.cursor == Some(i) {
            p.rect_stroke(c, 4.0, Stroke::new(2.5, hue(Hue::Blue)), StrokeKind::Inside);
        }
        if used {
            let y = c.bottom() - 2.0;
            let (l, r) = (c.left() + 4.0, c.right() - 4.0);
            let mark = hue(Hue::Violet);
            p.line_segment([pos2(l, y), pos2(r, y)], Stroke::new(1.5, mark.gamma_multiply(0.7)));
            if i == start {
                p.circle_filled(pos2(l, y - 3.0), 3.0, mark);
            }
        }
        if i % 4 == 0 {
            let at = pos2(c.left() + 3.0, c.top() + 2.0);
            p.text(at, Align2::LEFT_TOP, (i + 1).to_string(), FontId::proportional(unit * 0.6), DIM);
        }
    }
}

fn notes(p: &Painter, r: Rect, s: &SeqView, unit: f32) {
    if s.cells.is_empty() {
        let text = "No notes yet: hold SHIFT and play keys";
        p.text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(unit * 1.2), DIM);
        return;
    }
    let first = s.at.map_or(0, |a| a / SHOWN * SHOWN);
    let shown = (s.cells.len() - first).min(SHOWN);
    for (k, c) in cells(r, shown.max(COLUMNS)).enumerate().take(shown) {
        let i = first + k;
        let text = &s.cells[i];
        let rest = text == "-";
        let fill = if s.at == Some(i) {
            TEXT.gamma_multiply(0.45)
        } else if rest {
            KEY.gamma_multiply(0.25)
        } else {
            hue(Hue::Green).gamma_multiply(0.3)
        };
        cell(p, c, if rest { "rest" } else { text }, fill, DIM.gamma_multiply(0.8), unit);
    }
    let count = format!("{} notes{}", s.cells.len(), if s.cells.len() > SHOWN { ", shown in sixteens" } else { "" });
    let small = FontId::proportional(unit * 0.7);
    let base = r.bottom() - 2.0;
    let left = p.text(pos2(r.left() + 6.0, base), Align2::LEFT_BOTTOM, count, small.clone(), DIM);
    let value = if s.phrase.manual { "by hand" } else { NOTE_VALUES[s.phrase.value as usize % NOTE_VALUES.len()].0 };
    let right = p.text(pos2(r.right() - 6.0, base), Align2::RIGHT_BOTTOM, value, small, hue(Hue::Blue));
    if !s.phrase.manual {
        rhythm(p, Rect::from_min_max(left.right_top(), right.left_bottom()).shrink2(vec2(unit, 0.0)), s);
    }
}

/// The trigger's rhythm: a filled dot on each step that moves to the next note.
fn rhythm(p: &Painter, r: Rect, s: &SeqView) {
    let n = TRIGGERS[s.phrase.trigger as usize % TRIGGERS.len()].1.max(4);
    let gap = (r.width() / n as f32).min(10.0);
    if gap < 4.0 {
        return;
    }
    for i in 0..n {
        let at = pos2(r.center().x + (i as f32 - (n - 1) as f32 / 2.0) * gap, r.center().y);
        let mark = hue(Hue::Violet);
        if s.phrase.triggers(i as u64) {
            p.circle_filled(at, gap * 0.28, mark);
        } else {
            p.circle_stroke(at, gap * 0.28, Stroke::new(1.0, mark.gamma_multiply(0.6)));
        }
    }
}

pub fn tempo(p: &Painter, r: Rect, t: &TempoView, unit: f32) {
    let r = r.shrink(6.0);
    let top = Rect::from_min_max(r.min, pos2(r.right(), r.top() + r.height() * 0.55));
    let size = (top.height() * 0.55).min(unit * 3.2);
    let number = top.center() - vec2(0.0, unit * 0.5);
    p.text(number, Align2::CENTER_CENTER, format!("{:.1}", t.bpm), FontId::proportional(size), hue(Hue::Blue));
    let label = pos2(top.center().x, top.bottom());
    p.text(label, Align2::CENTER_BOTTOM, format!("BPM, {}", t.source), FontId::proportional(unit * 0.8), DIM);
    let row = Rect::from_min_max(pos2(r.left(), top.bottom() + 6.0), r.max);
    let rad = (row.height() * 0.22).min(row.width() / 16.0);
    for i in 0..4u64 {
        let c = pos2(row.left() + row.width() * (0.2 + 0.2 * i as f32), row.center().y);
        let lit = t.beat % 4 == i;
        let col = if lit { if i == 0 { ARMED } else { hue(Hue::Green) } } else { KEY };
        p.circle_filled(c, rad, col);
        p.circle_stroke(c, rad, Stroke::new(1.0, DIM));
    }
    let click = if t.metronome > 0.0 { format!("click {:.0}", t.metronome * 100.0) } else { "click off".into() };
    let at = pos2(row.right(), row.bottom());
    p.text(at, Align2::RIGHT_BOTTOM, click, FontId::proportional(unit * 0.7), hue(Hue::Violet));
}
