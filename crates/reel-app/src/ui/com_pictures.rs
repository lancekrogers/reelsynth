//! The pictures behind SHIFT and the output key: what the T keys open, the settings and devices
//! as a list with its values, the MIDI monitor, and the controller.

use super::paint::{ARMED, DIM, KEY, Pen, SCREEN, TEXT, WARN, hue};
use crate::panel::com::{ComView, Mark, Table};
use crate::panel::{Hue, MonitorView};
use egui::{Align2, Color32, CornerRadius, Rect, Stroke, StrokeKind, pos2, vec2};

/// The least height a row of words takes.
pub(super) const ROW: f32 = 13.0;

/// `n` rows of equal height down `r`.
fn rows(r: Rect, n: usize) -> impl Iterator<Item = Rect> {
    let h = r.height() / n.max(1) as f32;
    (0..n).map(move |i| Rect::from_min_size(pos2(r.left(), r.top() + i as f32 * h), vec2(r.width(), h)))
}

/// `r` cut in two where a name at the left and a value at the right both fit whole, if they can.
fn between(pen: &Pen, r: Rect, name: &str, value: &str) -> (Rect, Rect) {
    let cut = |share| split(r, share, 4.0);
    let whole = |c: &(Rect, Rect)| pen.fits(c.0, name, 1) && pen.fits(c.1, value, 1);
    [0.6, 0.7, 0.8, 0.5, 0.4, 0.3].map(cut).into_iter().find(whole).unwrap_or_else(|| cut(0.6))
}

/// `r` cut in two, `share` of its width at the left.
pub(super) fn split(r: Rect, share: f32, gap: f32) -> (Rect, Rect) {
    let x = r.left() + r.width() * share;
    (
        Rect::from_min_max(r.min, pos2(x - gap / 2.0, r.bottom())),
        Rect::from_min_max(pos2(x + gap / 2.0, r.top()), r.max),
    )
}

/// `text` whole, or as much of it as fits on one line with dots after it.
pub(super) fn line(pen: &mut Pen, r: Rect, text: &str, size: f32, c: Color32, align: Align2) {
    let mut said = text.to_string();
    while !pen.fits(r, &said, 1) {
        let keep = said.trim_end_matches("..").chars().count().saturating_sub(1);
        if keep == 0 {
            return;
        }
        said = format!("{}..", said.chars().take(keep).collect::<String>().trim_end());
    }
    pen.text(r, &said, size, c, align, 1);
}

pub fn draw(pen: &mut Pen, r: Rect, v: &ComView, unit: f32) {
    let r = r.shrink(4.0);
    match v {
        ComView::Home { input, output } => home(pen, r, input, output, unit),
        ComView::Table(t) => table(pen, r, t, unit),
        ComView::Outs(o) => super::outs_pictures::draw(pen, r, o, unit),
        ComView::Monitor { names, at, monitor } => {
            // Four columns need the width the names would take on a small display.
            if r.width() < 240.0 && monitor.lines.iter().any(|l| !l.time.is_empty()) {
                return messages(pen, r, monitor, unit);
            }
            let (left, right) = split(r, 0.34, 6.0);
            let names: Vec<_> = names.iter().map(|n| (n.clone(), Mark::None)).collect();
            list(pen, left, &names, *at, unit);
            messages(pen, right, monitor, unit);
        }
        ComView::Control { channel, relative, octave, to } => {
            control(pen, r, *channel, *relative, *octave, to, unit);
        }
    }
}

fn home(pen: &mut Pen, r: Rect, input: &str, output: &str, unit: f32) {
    let words = (2.0 * ROW + 4.0).max(r.height() * 0.38);
    let keys = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - words));
    let pages = [("T1", "system"), ("T2", "control"), ("T3", "devices")];
    let gap = 6.0;
    let w = (keys.width() - 2.0 * gap) / 3.0;
    for (i, (key, name)) in pages.into_iter().enumerate() {
        let b = Rect::from_min_size(keys.min + vec2(i as f32 * (w + gap), 0.0), vec2(w, keys.height()));
        let c = hue(Hue::ALL[i]);
        pen.painter.rect(b, CornerRadius::same(5), SCREEN, Stroke::new(1.5, c), StrokeKind::Inside);
        let mut part = rows(b.shrink(2.0), 2);
        let (top, bottom) = (part.next().unwrap_or(b), part.next().unwrap_or(b));
        pen.text(top, key, unit * 1.5, c, Align2::CENTER_CENTER, 1);
        line(pen, bottom, name, unit, TEXT, Align2::CENTER_CENTER);
    }
    let words = Rect::from_min_max(pos2(r.left(), keys.bottom() + 3.0), r.max);
    for (row, (way, name)) in rows(words, 2).zip([("MIDI in", input), ("MIDI out", output)]) {
        let (a, b) = split(row, 0.36, 4.0);
        line(pen, a, way, unit * 0.9, DIM, Align2::LEFT_CENTER);
        line(pen, b, name, unit * 0.9, TEXT, Align2::LEFT_CENTER);
    }
}

/// The box of what an encoder has picked: outlined where the row leaves room round its words,
/// else with a bar at its left.
fn picked(pen: &mut Pen, r: Rect, c: Color32) {
    if r.height() >= 1.4 * ROW {
        pen.painter.rect(r, CornerRadius::same(3), KEY, Stroke::new(1.0, c), StrokeKind::Inside);
    } else {
        pen.painter.rect_filled(r, CornerRadius::same(2), KEY);
        pen.painter.rect_filled(r.with_max_x(r.left() + 2.0), CornerRadius::ZERO, c);
    }
}

/// Names in blue with the one picked filled in; as many as there is room for, the picked one
/// always among them.
pub(super) fn list(pen: &mut Pen, r: Rect, names: &[(String, Mark)], at: usize, unit: f32) {
    let room = ((r.height() / (unit * 1.35).max(ROW)) as usize).clamp(1, names.len().max(1));
    let from = (at + 1).saturating_sub(room);
    let h = (r.height() / room as f32).min(unit * 2.0);
    let blue = hue(Hue::Blue);
    for (k, (name, mark)) in names.iter().enumerate().skip(from).take(room) {
        let y = r.top() + (k - from) as f32 * h;
        let row = Rect::from_min_size(pos2(r.left(), y), vec2(r.width(), h)).shrink2(vec2(0.0, 1.0));
        if k == at {
            picked(pen, row, blue);
        }
        let mut text = row.shrink2(vec2(5.0, 0.0));
        if *mark != Mark::None {
            let rad = (h * 0.16).clamp(2.0, 4.0);
            let c = if *mark == Mark::Missing { WARN } else { hue(Hue::Green) };
            pen.painter.circle_filled(pos2(text.left() + rad, row.center().y), rad, c);
            text.min.x += 2.0 * rad + 4.0;
        }
        let c = if *mark == Mark::Missing {
            WARN
        } else if k == at {
            TEXT
        } else {
            blue
        };
        line(pen, text, name, unit, c, Align2::LEFT_CENTER);
    }
}

fn table(pen: &mut Pen, r: Rect, t: &Table, unit: f32) {
    let foot = if t.foot[0].is_empty() { 0.0 } else { (unit * 2.2).max(2.0 * ROW).min(r.height() * 0.35) };
    let top = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - foot));
    if foot > 0.0 {
        let words = Rect::from_min_max(pos2(r.left(), top.bottom() + 1.0), r.max);
        if pen.fits(words, &t.foot[0], 2) {
            pen.text(words, &t.foot[0], unit * 0.85, DIM, Align2::LEFT_CENTER, 2);
        } else {
            line(pen, words, &t.foot[1], unit * 0.85, DIM, Align2::LEFT_CENTER);
        }
    }
    if t.names.is_empty() {
        pen.text(top, "no MIDI device connected", unit * 1.1, TEXT, Align2::CENTER_CENTER, 2);
        return;
    }
    let (left, right) = split(top, 0.38, 10.0);
    list(pen, left, &t.names, t.at, unit);
    let at = t.row.unwrap_or(0);
    let room = ((right.height() / ROW) as usize).clamp(1, t.rows.len().max(1));
    let from = (at + 1).saturating_sub(room);
    let h = (right.height() / room as f32).min(unit * 2.0);
    for (k, (name, text)) in t.rows.iter().enumerate().skip(from).take(room) {
        let row = Rect::from_min_size(pos2(right.left(), right.top() + (k - from) as f32 * h), vec2(right.width(), h));
        if t.row == Some(k) {
            picked(pen, row.shrink2(vec2(0.0, 1.0)), hue(Hue::Green));
        }
        let (a, b) = between(pen, row.shrink2(vec2(5.0, 0.0)), name, text);
        line(pen, a, name, unit * 0.95, hue(Hue::Green), Align2::LEFT_CENTER);
        line(pen, b, text, unit * 0.95, hue(Hue::Orange), Align2::RIGHT_CENTER);
    }
}

fn messages(pen: &mut Pen, r: Rect, v: &MonitorView, unit: f32) {
    let h = (unit * 1.2).min(r.height() / 6.0).max(ROW);
    let headed = r.height() >= 5.0 * h;
    let foot = Rect::from_min_max(pos2(r.left(), r.bottom() - h), r.max);
    let room = (((r.height() + 0.5) / h) as usize).saturating_sub(1 + usize::from(headed)).max(1);
    let stamped = v.lines.iter().any(|l| !l.time.is_empty());
    let shares: [f32; 4] = if stamped { [0.26, 0.36, 0.13, 0.25] } else { [0.0, 0.5, 0.16, 0.34] };
    let cells = |row: Rect| {
        let mut x = row.left();
        shares.map(|s| {
            let c = Rect::from_min_max(pos2(x, row.top()), pos2(x + s * row.width() - 3.0, row.bottom()));
            x += s * row.width();
            c
        })
    };
    let row = |k: usize| Rect::from_min_size(pos2(r.left(), r.top() + k as f32 * h), vec2(r.width(), h));
    let first = usize::from(headed);
    let head = cells(row(0));
    if stamped && headed {
        line(pen, head[0], "time", unit * 0.85, DIM, Align2::LEFT_CENTER);
    }
    for (c, name) in head[1..].iter().zip(["incoming", "ch", "val"]).filter(|_| headed) {
        line(pen, *c, name, unit * 0.85, DIM, Align2::LEFT_CENTER);
    }
    if v.lines.is_empty() {
        let all = Rect::from_min_max(row(first).min, pos2(r.right(), foot.top()));
        pen.text(all, "nothing has arrived yet", unit, TEXT, Align2::CENTER_CENTER, 2);
    }
    for (k, l) in v.lines.iter().skip(v.lines.len().saturating_sub(room)).enumerate() {
        let c = cells(row(k + first));
        let [name, ch, val] = if l.kept_out { [DIM; 3] } else { [hue(Hue::Blue), hue(Hue::Green), hue(Hue::Orange)] };
        line(pen, c[0], &l.time, unit * 0.85, DIM, Align2::LEFT_CENTER);
        line(pen, c[1], &l.what, unit * 0.95, name, Align2::LEFT_CENTER);
        line(pen, c[2], &l.channel, unit * 0.95, ch, Align2::LEFT_CENTER);
        line(pen, c[3], &l.value, unit * 0.95, val, Align2::LEFT_CENTER);
    }
    line(pen, foot, &v.foot, unit * 0.85, if v.hold { ARMED } else { DIM }, Align2::LEFT_CENTER);
}

/// The keys, where they play, and the plain words that they play nothing here.
fn control(pen: &mut Pen, r: Rect, channel: u8, relative: bool, octave: i32, to: &Result<String, String>, unit: f32) {
    let [say, end, keys, set] = {
        let h = r.height();
        let cut = |a: f32, b: f32| {
            Rect::from_min_max(pos2(r.left(), r.top() + a * h), pos2(r.right(), r.top() + b * h))
                .shrink2(vec2(0.0, 1.0))
        };
        [cut(0.0, 0.28), cut(0.28, 0.51), cut(0.51, 0.77), cut(0.77, 1.0)]
    };
    pen.painter.rect_filled(say, CornerRadius::same(4), ARMED);
    let ink = Color32::from_rgb(20, 20, 22);
    let words = say.shrink2(vec2(6.0, 1.0));
    let rows_said = if words.height() > 2.0 * ROW { 2 } else { 1 };
    pen.text(words, "KEYS PLAY NO SOUND HERE", unit * 1.2, ink, Align2::CENTER_CENTER, rows_said);
    line(pen, end, "T2 or BACK ends it", unit, ARMED, Align2::CENTER_CENTER);
    let (left, right) = split(keys.shrink2(vec2(0.0, 1.0)), 0.42, 0.0);
    let lit = if to.is_ok() { TEXT } else { DIM };
    let board = Rect::from_center_size(left.center(), vec2(left.width(), left.height().min(left.width() * 0.4)));
    for (i, k) in (0..7).zip(0..) {
        let w = board.width() / 7.0;
        let white = Rect::from_min_size(board.min + vec2(k as f32 * w, 0.0), vec2(w, board.height()));
        pen.painter.rect_stroke(white.shrink(1.0), CornerRadius::same(2), Stroke::new(1.2, lit), StrokeKind::Inside);
        if ![2, 6].contains(&i) {
            let black = Rect::from_center_size(
                pos2(white.right(), board.top() + board.height() * 0.3),
                vec2(w * 0.5, board.height() * 0.5),
            );
            pen.painter.rect_filled(black, CornerRadius::same(1), lit);
        }
    }
    let y = right.center().y;
    let arrow = (right.width() * 0.14).min(unit * 2.0);
    let (a, b) = (pos2(right.left() + 5.0, y), pos2(right.left() + 5.0 + arrow, y));
    let c = if to.is_ok() { hue(Hue::Blue) } else { WARN };
    let s = Stroke::new(2.0, c);
    pen.painter.line_segment([a, b], s);
    pen.painter.line_segment([b, b + vec2(-5.0, -5.0)], s);
    pen.painter.line_segment([b, b + vec2(-5.0, 5.0)], s);
    let name = Rect::from_min_max(pos2(b.x + 5.0, right.top()), right.max);
    let (text, c) = match to {
        Ok(name) => (name, TEXT),
        Err(why) => (why, WARN),
    };
    let lines = if name.height() > 2.0 * ROW { 2 } else { 1 };
    if pen.fits(name, text, lines) {
        pen.text(name, text, unit, c, Align2::LEFT_CENTER, lines);
    } else {
        line(pen, name, text, unit, c, Align2::LEFT_CENTER);
    }
    let said = [
        (format!("ch {channel}"), Hue::Blue),
        (if relative { "relative" } else { "absolute" }.to_string(), Hue::Green),
        (format!("oct {octave:+}"), Hue::Violet),
    ];
    let w = set.width() / 3.0;
    for (i, (text, h)) in said.into_iter().enumerate() {
        let cell = Rect::from_min_size(set.min + vec2(i as f32 * w, 0.0), vec2(w - 4.0, set.height()));
        line(pen, cell, &text, unit, hue(h), Align2::CENTER_CENTER);
    }
}
