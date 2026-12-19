//! The pictures of the sequencers the keys play: the arpeggiator's notes step by step, and the
//! keyboard the note latch keeps keys on. Each part takes the colour of the encoder that
//! changes it.

use super::paint::{DIM, KEY, MIN_SIZE, TEXT, hue};
use crate::panel::{Hue, SeqView};
use egui::{
    Align, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, text::LayoutJob, vec2,
};
use reel_core::seq::{ARP_MAX, ArpOrder, Gaps, PULSES_PER_STEP, arp_notes};

/// Arpeggiator steps drawn at most.
const COLUMNS: usize = 16;

pub(super) fn note_name(n: u8) -> String {
    crate::panel::note_name(n as i32)
}

/// The smallest a note's name is drawn inside its own step or bar.
const NOTE_SIZE: f32 = 6.0;

fn at_least(least: f32, text: &str, size: f32, width: f32) -> Option<FontId> {
    let s = size.max(least).min(width / (text.chars().count().max(1) as f32 * 0.55));
    (s >= least).then(|| FontId::proportional(s))
}

/// A font for `text` no wider than `width`, at most `size`; `None` when it would be unreadable.
pub(super) fn fitted(text: &str, size: f32, width: f32) -> Option<FontId> {
    at_least(MIN_SIZE, text, size, width)
}

/// What to do next, in the middle of `r` on as many lines as it takes, or nothing where those do
/// not fit.
pub(super) fn hint(p: &Painter, r: Rect, text: &str, size: f32) {
    let mut s = size.max(MIN_SIZE);
    let g = loop {
        let mut job = LayoutJob::simple(text.into(), FontId::proportional(s), DIM, r.width());
        job.halign = Align::Center;
        let g = p.layout_job(job);
        if g.size().y <= r.height() || s <= MIN_SIZE {
            break g;
        }
        s = (s - 1.0).max(MIN_SIZE);
    };
    if g.rows.len() == 1 || g.size().y <= r.height() {
        p.galley(r.center() - vec2(0.0, g.size().y / 2.0), g, DIM);
    }
}

/// The picture split into a strip of text along the top, when there is height for it, the
/// body, and the orange line along the top that says the notes are held.
pub(super) fn frame(p: &Painter, r: Rect, unit: f32, hold: bool, left: (&str, Hue), right: (&str, Hue)) -> Rect {
    let r = r.shrink(4.0);
    let mut body = r;
    if r.height() > unit * 3.5 {
        let strip = Rect::from_min_size(r.min, vec2(r.width(), unit * 0.95));
        for ((text, h), at, align) in
            [(left, strip.left_center(), Align2::LEFT_CENTER), (right, strip.right_center(), Align2::RIGHT_CENTER)]
        {
            if let Some(font) = fitted(text, unit * 0.75, r.width() * 0.48) {
                p.text(at, align, text, font, hue(h));
            }
        }
        body.min.y = strip.bottom() + 2.0;
    }
    if hold {
        let y = body.top().max(super::seq_pictures::hold_y(r, unit));
        p.line_segment([pos2(body.left(), y), pos2(body.right(), y)], Stroke::new(2.5, hue(Hue::Orange)));
        body.min.y = y;
    }
    body.min.y += 4.0;
    body
}

/// What one column of the arpeggiator shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Column {
    Rest,
    /// Notes played together, whether a note before them was passed over, and their place in
    /// the pass.
    Notes(Vec<u8>, bool, usize),
}

/// One pass of the arpeggiator step by step.
pub fn columns(s: &SeqView) -> Vec<Column> {
    let a = &s.phrase.arp;
    let mut seq = [0u8; ARP_MAX];
    let n = arp_notes(&s.keys, a, &mut seq);
    if n == 0 {
        return Vec::new();
    }
    let cycle = if a.order == ArpOrder::Chord { a.octaves.clamp(1, 4) as usize } else { n };
    let (mut out, mut pos) = (Vec::new(), 0);
    for step in 0.. {
        if pos >= cycle {
            break;
        }
        if a.gaps.hits(step) {
            match a.gaps {
                Gaps::Rest(_) => {
                    out.push(Column::Rest);
                    continue;
                }
                _ => pos += 1,
            }
        }
        let notes = match a.order {
            ArpOrder::Chord => s.keys.iter().map(|k| k.saturating_add(12 * (pos % cycle) as u8)).collect(),
            ArpOrder::Random => seq[..n].to_vec(),
            _ => vec![seq[pos % n]],
        };
        out.push(Column::Notes(notes, a.gaps.hits(step), pos % cycle));
        pos += 1;
    }
    out
}

/// The columns shown, `COLUMNS` at most, and which of them is playing: a long pass turns its
/// pages as it plays.
fn page(all: Vec<Column>, s: &SeqView) -> (Vec<Column>, Option<usize>) {
    let has = |c: &Column, n: usize| matches!(c, Column::Notes(v, ..) if v.iter().any(|x| *x as usize == n));
    let playing = s.at.and_then(|note| {
        let here = |c: &Column| matches!(c, Column::Notes(_, _, at) if Some(*at) == s.place) && has(c, note);
        all.iter().position(here).or_else(|| all.iter().position(|c| has(c, note)))
    });
    let first = playing.map_or(0, |i| i / COLUMNS * COLUMNS);
    (all.into_iter().skip(first).take(COLUMNS).collect(), playing.map(|i| i - first))
}

pub fn arpeggiator(p: &Painter, r: Rect, s: &SeqView, unit: f32) {
    let a = &s.phrase.arp;
    let gaps = a.gaps.name();
    let right = if a.gaps == Gaps::None { (a.order.name(), Hue::Violet) } else { (gaps.as_str(), Hue::Violet) };
    let body = frame(p, r, unit, a.hold, (a.trigger.name(), Hue::Green), right);
    let (cols, lit) = page(columns(s), s);
    if cols.is_empty() {
        hint(p, body, "Hold a chord: its keys play one after another", unit * 1.1);
        return;
    }
    let ticks = 5.0;
    let notes_area = Rect::from_min_max(body.min, pos2(body.right(), body.bottom() - ticks - 1.0));
    let w = body.width() / cols.len() as f32;
    let mut pitches: Vec<u8> =
        cols.iter().flat_map(|c| if let Column::Notes(n, ..) = c { n.clone() } else { vec![] }).collect();
    pitches.sort_unstable();
    pitches.dedup();
    let row = notes_area.height() / pitches.len().max(1) as f32;
    let y_of = |n: u8| {
        let rank = pitches.iter().position(|x| *x == n).unwrap_or(0);
        notes_area.bottom() - (rank as f32 + 0.5) * row
    };
    let base = s.keys.iter().copied().max().unwrap_or(127);
    let gate = (a.gate as f32 / PULSES_PER_STEP as f32 / s.phrase.step_len() as f32).clamp(0.08, 1.0);
    let mut path: Vec<Pos2> = Vec::new();
    for (i, c) in cols.iter().enumerate() {
        let swung = i % 2 == 1 && a.swing > 0.0;
        let x = body.left() + i as f32 * w + if swung { 0.5 * a.swing * w } else { 0.0 };
        let tick = pos2(x + 1.0, body.bottom());
        let h = if swung { Hue::Orange } else { Hue::Blue };
        p.line_segment([tick, tick - vec2(0.0, ticks)], Stroke::new(2.0, hue(h)));
        let Column::Notes(notes, skipped, _) = c else {
            let y = notes_area.center().y;
            let dash = [pos2(x + w * 0.3, y), pos2(x + w * 0.7, y)];
            p.line_segment(dash, Stroke::new(2.0, hue(Hue::Violet)));
            continue;
        };
        if *skipped {
            let at = pos2(x, notes_area.bottom());
            p.circle_stroke(at, 2.5, Stroke::new(1.5, hue(Hue::Violet)));
        }
        for n in notes {
            let y = y_of(*n);
            let h = (row * 0.8).min(unit * 1.2).max(2.0);
            let bar = Rect::from_min_size(pos2(x + 2.0, y - h / 2.0), vec2(((w - 3.0) * gate).max(3.0), h));
            let playing = lit == Some(i) && (a.order != ArpOrder::Random || s.at == Some(*n as usize));
            let fill = if playing { TEXT } else { hue(Hue::Violet).gamma_multiply(0.5) };
            p.rect_filled(bar, 2.0, fill);
            if *n > base {
                p.rect_stroke(bar, 2.0, Stroke::new(1.5, hue(Hue::Green)), StrokeKind::Inside);
            }
            p.line_segment([bar.right_top(), bar.right_bottom()], Stroke::new(2.0, hue(Hue::Blue)));
            let text_col = if playing { super::paint::DARK_TEXT } else { TEXT };
            let name = note_name(*n);
            if let Some(font) = at_least(NOTE_SIZE, &name, (unit * 0.7).min(h * 0.85), bar.width() - 5.0) {
                p.text(pos2(bar.left() + 3.0, y), Align2::LEFT_CENTER, name, font, text_col);
            }
        }
        if notes.len() == 1 {
            path.push(pos2(x + 2.0, y_of(notes[0])));
        }
    }
    if path.len() > 1 && a.order != ArpOrder::Random {
        p.add(Shape::line(path, Stroke::new(1.0, hue(Hue::Violet).gamma_multiply(0.6))));
    }
}

const BLACK: [bool; 12] = [false, true, false, true, false, false, true, false, true, false, true, false];

pub fn latch(p: &Painter, r: Rect, s: &SeqView, unit: f32) {
    let l = &s.phrase.latch;
    let names = match s.keys.len() {
        0 => "nothing latched".to_string(),
        _ => s.keys.iter().map(|k| note_name(*k)).collect::<Vec<_>>().join(" "),
    };
    let voices = if l.mono { "one note" } else { "many notes" };
    let body = frame(p, r, unit, l.hold, (voices, Hue::Green), (&names, Hue::Green));
    let sounds = |k: u8| (k as i32 + l.transpose as i32).clamp(0, 127) as u8;
    let all = s.keys.iter().flat_map(|k| [*k, sounds(*k)]);
    let lo = all.clone().chain([48]).min().unwrap_or(48) / 12 * 12;
    let hi = (all.chain([83]).max().unwrap_or(83) / 12 * 12 + 11).min(127);
    let whites = (lo..=hi).filter(|n| !BLACK[(*n % 12) as usize]).count().max(1);
    let w = body.width() / whites as f32;
    let white_h = (body.height() - 3.0).min(w * 6.0);
    let top = body.center().y - white_h / 2.0 + 1.5;
    let mut x_of = [0.0f32; 128];
    let mut k = 0;
    for n in lo..=hi {
        if BLACK[(n % 12) as usize] {
            x_of[n as usize] = body.left() + k as f32 * w;
        } else {
            x_of[n as usize] = body.left() + (k as f32 + 0.5) * w;
            k += 1;
        }
    }
    let colour = |n: u8, black: bool| {
        let on = s.keys.contains(&n);
        let below = n < l.split;
        match (on, black) {
            (true, _) => hue(Hue::Green),
            (false, false) => KEY.gamma_multiply(if below { 0.5 } else { 1.2 }),
            (false, true) => Color32::from_rgb(14, 16, 20).gamma_multiply(if below { 0.6 } else { 1.0 }),
        }
    };
    for n in (lo..=hi).filter(|n| !BLACK[(*n % 12) as usize]) {
        let x = x_of[n as usize];
        let key = Rect::from_min_max(pos2(x - w / 2.0 + 1.0, top), pos2(x + w / 2.0 - 1.0, top + white_h));
        p.rect_filled(key, 2.0, colour(n, false));
    }
    for n in (lo..=hi).filter(|n| BLACK[(*n % 12) as usize]) {
        let x = x_of[n as usize];
        let key = Rect::from_min_size(pos2(x - w * 0.3, top), vec2(w * 0.6, white_h * 0.6));
        p.rect_filled(key, 1.0, colour(n, true));
        p.rect_stroke(key, 1.0, Stroke::new(1.0, KEY), StrokeKind::Outside);
    }
    if l.split > 0 && (lo..=hi).contains(&l.split) {
        let x = x_of[l.split as usize] - if BLACK[(l.split % 12) as usize] { w * 0.3 } else { w / 2.0 };
        let line = [pos2(x, top - 3.0), pos2(x, top + white_h + 2.0)];
        p.line_segment(line, Stroke::new(2.5, hue(Hue::Blue)));
    }
    if l.transpose != 0 {
        for k in &s.keys {
            let (from, to) = (x_of[*k as usize], x_of[sounds(*k) as usize]);
            let y = top + white_h * 0.8;
            p.line_segment([pos2(from, y), pos2(to, y)], Stroke::new(1.5, hue(Hue::Violet)));
            p.circle_filled(pos2(to, y), (w * 0.2).max(3.0), hue(Hue::Violet));
        }
    }
}
