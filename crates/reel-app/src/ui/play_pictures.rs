//! The pictures of the sequencers made of movement: the paired loops side by side, the page of
//! the drawn line and the container with its bouncing notes. Each part takes the colour of the
//! encoder that changes it.

use super::key_pictures::{fitted, frame, note_name};
use super::paint::{DIM, KEY, TEXT, hue};
use crate::panel::{Hue, SeqView};
use egui::{Align2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};
use reel_core::seq::{BALL, COLUMNS, DIVIDERS, KeyLoop, LINE_LOW, LOOP_STEPS, REST, ROWS, SHAPES, loop_of};
use std::f32::consts::{PI, TAU};

/// The white keys of the hardware's keyboard, F3 to E5: one for each loop.
const WHITES: [u8; 14] = [53, 55, 57, 59, 60, 62, 64, 65, 67, 69, 71, 72, 74, 76];

/// The keys whose loops play now, at most two.
fn playing(s: &SeqView) -> Vec<u8> {
    if s.at.is_some() { s.keys.iter().copied().take(2).collect() } else { Vec::new() }
}

pub fn pairs(p: &Painter, r: Rect, s: &SeqView, unit: f32) {
    let pairs = &s.phrase.pairs;
    let playing = playing(s);
    let plays = |k: u8| playing.iter().any(|x| loop_of(*x) == loop_of(k));
    let mut keys = playing.clone();
    if !plays(s.loop_key) {
        keys.truncate(1);
        keys.push(s.loop_key);
    }
    let heard = if playing.is_empty() { &keys } else { &playing };
    let names = heard.iter().map(|k| note_name(*k)).collect::<Vec<_>>().join(" + ");
    let body = frame(p, r, unit, pairs.hold, (&names, Hue::Blue), (pairs.mode.name(), Hue::Orange));
    let keyboard = (body.height() * 0.16).clamp(5.0, unit * 1.4);
    let strips = Rect::from_min_max(body.min, pos2(body.right(), body.bottom() - keyboard - 4.0));
    let gap = 4.0;
    let h = (strips.height() - gap) / 2.0;
    for i in 0..2 {
        let top = strips.top() + i as f32 * (h + gap);
        let strip = Rect::from_min_size(pos2(strips.left(), top), vec2(strips.width(), h));
        match keys.get(i) {
            Some(k) => {
                let cursor = s.cursor.filter(|_| loop_of(*k) == loop_of(s.loop_key));
                let l = &pairs.loops[loop_of(*k).unwrap_or(0)];
                let at = s.at.filter(|_| plays(*k)).map(|a| l.place(a));
                one_loop(p, strip, l, (&note_name(*k), at, cursor, pairs.swing), unit);
            }
            None => {
                let text = "a second white key plays here";
                if let Some(font) = fitted(text, unit * 0.9, strip.width() * 0.9) {
                    p.text(strip.center(), Align2::CENTER_CENTER, text, font, DIM);
                }
            }
        }
    }
    let w = body.width() / WHITES.len() as f32;
    for (i, k) in WHITES.iter().enumerate() {
        let min = pos2(body.left() + i as f32 * w + 1.0, body.bottom() - keyboard);
        let key = Rect::from_min_size(min, vec2(w - 2.0, keyboard));
        let on = plays(*k);
        p.rect_filled(key, 1.0, if on { TEXT } else { KEY.gamma_multiply(1.2) });
        if loop_of(*k) == loop_of(s.loop_key) {
            p.rect_stroke(key, 1.0, Stroke::new(1.5, hue(Hue::Blue)), StrokeKind::Outside);
        }
    }
}

/// A loop as a small roll of 32 steps: its notes by height, the steps that play underlined, and
/// a mark under each where it falls in time.
fn one_loop(p: &Painter, r: Rect, l: &KeyLoop, how: (&str, Option<usize>, Option<usize>, f32), unit: f32) {
    let (name, at, cursor, swing) = how;
    let label = (unit * 2.2).min(r.width() * 0.16);
    if let Some(font) = fitted(name, (unit * 0.85).min(r.height()), label) {
        p.text(r.left_center(), Align2::LEFT_CENTER, name, font, TEXT);
    }
    let roll = Rect::from_min_max(pos2(r.left() + label, r.top()), r.max);
    p.rect_filled(roll, 2.0, KEY.gamma_multiply(0.25));
    let w = roll.width() / LOOP_STEPS as f32;
    let notes = l.steps.iter().flatten().filter(|n| **n != REST);
    let (lo, hi) = notes.fold((127u8, 0u8), |(a, b), n| (a.min(*n), b.max(*n)));
    let marks = 4.0;
    let area = Rect::from_min_max(roll.min + vec2(0.0, 1.0), pos2(roll.right(), roll.bottom() - marks));
    let bar = (area.height() * 0.22).clamp(2.0, unit * 0.5);
    for (i, step) in l.steps.iter().enumerate() {
        let used = i < l.length as usize;
        let x = roll.left() + i as f32 * w;
        if at == Some(i) && used {
            let here = Rect::from_min_max(pos2(x, roll.top()), pos2(x + w, area.bottom()));
            p.rect_filled(here, 0.0, TEXT.gamma_multiply(0.35));
        }
        for n in step.iter().filter(|n| **n != REST) {
            let up = if hi > lo { (*n - lo) as f32 / (hi - lo) as f32 } else { 0.5 };
            let y = area.bottom() - bar - up * (area.height() - bar);
            let colour = if used { TEXT } else { DIM.gamma_multiply(0.5) };
            p.rect_filled(Rect::from_min_size(pos2(x + 0.5, y), vec2((w - 1.0).max(2.0), bar)), 0.0, colour);
        }
        if used {
            let late = if i % 2 == 1 { 0.5 * swing * w } else { 0.0 };
            let mark = if late > 0.0 { Hue::Green } else { Hue::Violet };
            let foot = pos2(x + late + 1.0, roll.bottom());
            p.line_segment([foot, foot - vec2(0.0, marks - 1.0)], Stroke::new(1.5, hue(mark)));
        }
        if cursor == Some(i) {
            let c = Rect::from_min_max(pos2(x, roll.top()), pos2(x + w, roll.bottom()));
            p.rect_stroke(c, 1.0, Stroke::new(1.5, hue(Hue::Blue)), StrokeKind::Outside);
        }
    }
    let end = roll.left() + l.length as f32 * w;
    p.line_segment([pos2(end, roll.top()), pos2(end, roll.bottom())], Stroke::new(1.5, hue(Hue::Violet)));
}

/// Where a place on the page is drawn.
fn on_page(page: Rect, x: f32, y: f32) -> Pos2 {
    pos2(
        page.left() + (x + 0.5) * page.width() / COLUMNS as f32,
        page.bottom() - (y + 0.5) * page.height() / ROWS as f32,
    )
}

pub fn line(p: &Painter, r: Rect, s: &SeqView, unit: f32) {
    let (l, d) = (&s.phrase.line, &s.drawing);
    let speed = DIVIDERS[l.speed as usize % DIVIDERS.len()].0;
    let height = note_name(LINE_LOW + d.y);
    let page = frame(p, r, unit, l.hold, (&format!("speed {speed}"), Hue::Green), (&height, Hue::Orange));
    p.rect_stroke(page, 2.0, Stroke::new(1.0, KEY), StrokeKind::Inside);
    if l.grid {
        let faint = hue(Hue::Violet).gamma_multiply(0.35);
        for beat in 1..COLUMNS / 8 {
            let x = page.left() + page.width() * beat as f32 / 8.0;
            let wide = if beat == 4 { 2.0 } else { 1.0 };
            p.line_segment([pos2(x, page.top()), pos2(x, page.bottom())], Stroke::new(wide, faint));
        }
        for row in (0..ROWS).step_by(12) {
            let y = on_page(page, 0.0, row as f32).y;
            p.line_segment([pos2(page.left(), y), pos2(page.right(), y)], Stroke::new(1.0, faint));
        }
    }
    if let Some(at) = s.at {
        let x = on_page(page, at as f32, 0.0).x;
        p.line_segment([pos2(x, page.top()), pos2(x, page.bottom())], Stroke::new(1.5, TEXT));
    }
    strokes(p, page, s);
    let c = on_page(page, d.x as f32, d.y as f32);
    let arm = (unit * 0.55).clamp(4.0, 9.0);
    p.line_segment([c - vec2(0.0, arm), c + vec2(0.0, arm)], Stroke::new(1.5, hue(Hue::Violet)));
    p.line_segment([c - vec2(arm, 0.0), c + vec2(arm, 0.0)], Stroke::new(1.5, hue(Hue::Orange)));
    if d.points.is_empty() && !d.can_bring_back() {
        let text = "Turn the first two encoders to draw";
        if let Some(font) = fitted(text, unit, page.width() * 0.9) {
            let at = pos2(page.center().x, page.top() + page.height() * 0.22);
            p.text(at, Align2::CENTER_CENTER, text, font, DIM);
        }
    }
}

/// The line in runs: along in blue, up and down in the second encoder's colour, and what the
/// playhead is on in white.
fn strokes(p: &Painter, page: Rect, s: &SeqView) {
    let points = &s.drawing.points;
    let mut run: Vec<Pos2> = Vec::new();
    let mut along = true;
    let end = |run: &mut Vec<Pos2>, along: bool| {
        if run.len() > 1 {
            let (a, b) = (run[0], run[run.len() - 1]);
            let h = if along { Hue::Blue } else { Hue::Green };
            p.line_segment([a, b], Stroke::new(2.0, hue(h)));
        }
        run.clear();
    };
    for (i, pt) in points.iter().enumerate() {
        let at = on_page(page, pt.x as f32, pt.y as f32);
        if pt.joined && i > 0 {
            let from = points[i - 1];
            let flat = from.y == pt.y;
            let turned = run.len() > 1 && {
                let (a, b) = (run[run.len() - 2], run[run.len() - 1]);
                (b - a).dot(at - b) < 0.0
            };
            if run.len() > 1 && (flat != along || turned) {
                let last = run[run.len() - 1];
                end(&mut run, along);
                run.push(last);
            }
            along = flat;
        } else {
            end(&mut run, along);
        }
        run.push(at);
    }
    end(&mut run, along);
    if let Some(x) = s.at.filter(|x| *x < COLUMNS) {
        let rows = s.phrase.line.columns[x];
        for row in (0..ROWS).filter(|r| rows >> r & 1 == 1) {
            p.circle_filled(on_page(page, x as f32, row as f32), 3.5, TEXT);
        }
    }
}

pub fn bounce(p: &Painter, r: Rect, s: &SeqView, unit: f32) {
    let t = &s.phrase.tumble;
    let r = r.shrink(3.0);
    let size = (r.height() / 2.0 - 4.0).min(r.width() / 3.0);
    let c = r.center();
    let place = |x: f32, y: f32| c + vec2(x, -y) * size;
    let (_, sides, open) = SHAPES[t.shape as usize % SHAPES.len()];
    let corner = |i: usize| {
        let a = s.turned as f32 - PI / 2.0 + (2.0 * i as f32 - 1.0) * PI / sides as f32;
        place(a.cos(), a.sin())
    };
    let wall = Stroke::new(2.0, hue(Hue::Violet));
    for i in 0..sides {
        let (a, b) = (corner(i), corner(i + 1));
        let half = (1.0 - if i == 0 { open as f32 } else { 0.0 }) / 2.0;
        if half >= 0.5 {
            p.line_segment([a, b], wall);
        } else if half > 0.0 {
            p.line_segment([a, a + (b - a) * half], wall);
            p.line_segment([b, b + (a - b) * half], wall);
        }
    }
    rotation(p, c, size, s, corner(0));
    for (note, [x, y]) in &s.balls {
        let lit = s.at == Some(*note as usize);
        let at = place(*x, *y);
        p.circle_filled(at, (size * BALL as f32).max(3.0), if lit { TEXT } else { hue(Hue::Green) });
        if size > 60.0 {
            let at = at + vec2(size * 0.1, 0.0);
            let font = egui::FontId::proportional((size * 0.11).min(unit * 0.8));
            p.text(at, Align2::LEFT_CENTER, note_name(*note), font, DIM);
        }
    }
    if s.balls.is_empty()
        && let Some(font) = fitted("press keys", unit * 0.9, size * 1.2)
    {
        p.text(c, Align2::CENTER_CENTER, "press keys", font, DIM);
    }
    let side = Rect::from_min_max(r.min, pos2(c.x - size - 8.0, r.bottom()));
    pull(p, side.center(), side.height() * 0.8, t.weight as f32 / 100.0, unit);
    let side = Rect::from_min_max(pos2(c.x + size + 8.0, r.top()), r.max);
    hops(p, side.shrink2(vec2(side.width() * 0.12, side.height() * 0.2)), t.bounce as f32 / 100.0);
}

/// The way and speed the container turns, as an arc with an arrow; by hand, a handle.
fn rotation(p: &Painter, c: Pos2, size: f32, s: &SeqView, corner: Pos2) {
    let t = &s.phrase.tumble;
    let blue = Stroke::new(2.0, hue(Hue::Blue));
    if t.by_hand {
        p.line_segment([c, corner], blue);
        p.circle_filled(corner, 4.5, hue(Hue::Blue));
        return;
    }
    if t.speed == 0 {
        return;
    }
    let sweep = t.speed as f32 / reel_core::seq::FASTEST as f32 * TAU * 0.4;
    let at = |a: f32| c + vec2(a.sin(), -a.cos()) * (size + 4.0);
    let points: Vec<Pos2> = (0..=24).map(|i| at(sweep * i as f32 / 24.0)).collect();
    let tip = points[24];
    let back = (points[23] - tip).normalized();
    p.add(Shape::line(points, blue));
    for turn in [0.6f32, -0.6] {
        let (sin, cos) = turn.sin_cos();
        let barb = vec2(back.x * cos - back.y * sin, back.x * sin + back.y * cos) * 6.0;
        p.line_segment([tip, tip + barb], blue);
    }
}

/// An arrow down as long as the notes are heavy.
fn pull(p: &Painter, c: Pos2, height: f32, weight: f32, unit: f32) {
    let colour = hue(Hue::Green);
    let long = height * weight;
    let (top, tip) = (pos2(c.x, c.y - long / 2.0), pos2(c.x, c.y + long / 2.0));
    if long < 4.0 {
        p.circle_stroke(c, 3.0, Stroke::new(1.5, colour));
        return;
    }
    let barb = (unit * 0.4).min(long * 0.4);
    p.line_segment([top, tip], Stroke::new(2.0, colour));
    for x in [-barb, barb] {
        p.line_segment([tip, tip + vec2(x, -barb)], Stroke::new(2.0, colour));
    }
}

/// A ball's hops, each lower than the last by what a hit takes.
fn hops(p: &Painter, r: Rect, spring: f32) {
    let colour: Color32 = hue(Hue::Orange);
    let keeps = (0.2 + 0.8 * spring).powi(2);
    let w = r.width() / 3.5;
    let mut points = Vec::new();
    for i in 0..=56 {
        let u = i as f32 / 16.0 + 0.5;
        let (hop, along) = (u.floor(), u.fract());
        let h = r.height() * keeps.powf(hop) * 4.0 * along * (1.0 - along);
        points.push(pos2(r.left() + (u - 0.5) * w, r.bottom() - h));
    }
    p.add(Shape::line(points, Stroke::new(2.0, colour)));
}
