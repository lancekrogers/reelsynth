//! Pictures of the follower, the randomiser and the MIDI controllers: what drives them at the
//! left, how far in the middle, and where it goes at the right.

use super::module_pictures::{c, line};
use super::paint::{DIM, KEY, TEXT};
use crate::panel::Hue;
use crate::panel::modulators::ModLive;
use egui::{Color32, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};
use reel_core::Sound;
use reel_core::modulation::{Follows, Target, bipolar, contour, destination, follows, randomised, route};

/// The four targets from the top, each with its values in a row: the target in gray, the values
/// moved in orange.
fn targets(p: &Painter, r: Rect, target: Target, which: Option<usize>, on: bool) {
    let h = r.height() / 4.0;
    let w = r.width() / 4.0;
    for (k, t) in Target::WITH_MAIN.into_iter().enumerate() {
        let row = Rect::from_min_size(pos2(r.left(), r.top() + k as f32 * h), vec2(r.width(), h)).shrink(1.5);
        let chosen = t == target;
        let frame = if chosen { c(Hue::Violet, on) } else { KEY };
        p.rect_stroke(row, 3.0, Stroke::new(if chosen { 2.0 } else { 1.0 }, frame), StrokeKind::Inside);
        for i in 0..t.values() {
            let at = pos2(r.left() + (i as f32 + 0.5) * w, row.center().y);
            let size = (0.28 * h).min(0.25 * w).max(1.5);
            if chosen && which.is_none_or(|x| x == i) {
                p.circle_filled(at, size, c(Hue::Orange, on));
            } else {
                p.circle_filled(at, 0.6 * size, KEY);
            }
        }
    }
}

/// The source, its push and the target's places.
fn parts(r: Rect) -> [Rect; 3] {
    let gap = (r.width() * 0.04).max(6.0);
    let side = r.width() * 0.26;
    [
        Rect::from_min_size(r.min, vec2(side, r.height())),
        Rect::from_min_max(pos2(r.left() + side + gap, r.top()), pos2(r.right() - side - gap, r.bottom())),
        Rect::from_min_size(pos2(r.right() - side, r.top()), vec2(side, r.height())),
    ]
}

/// What the follower hears, drawn at the left; the slope it pushes along in the middle, with a
/// dot where it is now.
pub(super) fn follower(p: &Painter, r: Rect, s: &Sound, live: &ModLive, t: f32) {
    let on = s.modulator.on;
    let source = follows(&s.modulator);
    let [left, mid, right] = parts(r);
    let blue = c(Hue::Blue, on);
    let dots = Rect::from_min_max(pos2(left.left(), left.bottom() - 8.0), left.max);
    for (k, f) in Follows::ALL.into_iter().enumerate() {
        let at = pos2(dots.center().x + (k as f32 - 1.0) * 14.0, dots.center().y);
        p.circle_filled(at, 3.5, if f == source { blue } else { KEY });
    }
    let icon = Rect::from_min_max(left.min, pos2(left.right(), dots.top() - 4.0));
    let size = icon.width().min(icon.height());
    match source {
        Follows::Input => {
            let w = 0.2 * size;
            let head = Rect::from_center_size(icon.center() - vec2(0.0, 0.14 * size), vec2(w, 0.48 * size));
            p.rect_filled(head, 0.5 * w, blue);
            let y = head.center().y + 0.08 * size;
            let cup = (0..=16).map(|i| std::f32::consts::PI * i as f32 / 16.0);
            line(p, cup.map(|a| pos2(icon.center().x + w * a.cos(), y + 1.1 * w * a.sin())).collect(), 2.0, blue);
            line(p, vec![pos2(icon.center().x, y + 1.1 * w), pos2(icon.center().x, icon.bottom())], 2.0, blue);
        }
        Follows::Envelope => {
            let e = s.env;
            let share = |x: f32| (x.max(0.0).sqrt() * 0.4).clamp(0.04, 1.0);
            let (a, d, rel) = (share(e.attack), share(e.decay), share(e.release));
            let unit = icon.width() / (a + d + 0.4 + rel);
            let at = |x: f32, y: f32| pos2(icon.left() + x * unit, icon.bottom() - 2.0 - y * (icon.height() - 6.0));
            let pts = vec![at(0.0, 0.0), at(a, 1.0), at(a + d, e.sustain), at(a + d + 0.4, e.sustain)];
            let end = at(a + d + 0.4 + rel, 0.0);
            line(p, pts.into_iter().chain([end]).collect(), 3.0, blue);
        }
        Follows::Sum => {
            let n = 7;
            let w = icon.width() / n as f32;
            for k in 0..n {
                let wave = 0.35 + 0.3 * (k as f32 * 2.1 + t * 3.0 * on as u8 as f32).sin().abs() + 0.3 * live.level;
                let x = icon.left() + (k as f32 + 0.5) * w;
                let half = vec2(0.0, 0.5 * icon.height() * wave.min(1.0));
                let at = pos2(x, icon.center().y);
                line(p, vec![at - half, at + half], (0.4 * w).max(2.0), blue);
            }
        }
    }
    let amount = bipolar(s.modulator.params[1]);
    let y = |push: f32| mid.center().y - 0.5 * (mid.height() - 10.0) * amount * push;
    line(p, vec![mid.left_center(), mid.right_center()], 1.0, KEY);
    let end = pos2(mid.right(), y(1.0));
    line(p, vec![mid.left_center(), end], 3.0, c(Hue::Green, on));
    let head = vec2(-8.0, 0.0);
    line(p, vec![end + head + vec2(0.0, -5.0), end, end + head + vec2(0.0, 5.0)], 2.0, c(Hue::Green, on));
    if source != Follows::Envelope && on {
        p.circle_filled(pos2(mid.left() + live.level * mid.width(), y(live.level)), 5.0, TEXT);
    }
    let (target, i) = destination(&s.modulator);
    targets(p, right, target, Some(i), on);
}

/// A fixed run of places that look random.
fn chance(k: i64) -> f32 {
    let x = (k as f32 * 12.9898).sin() * 43_758.547;
    2.0 * x.rem_euclid(1.0) - 1.0
}

/// A run of random values at the speed and amount set, each step with the envelope's shape.
pub(super) fn randomiser(p: &Painter, r: Rect, s: &Sound, t: f32) {
    let on = s.modulator.on;
    let [speed, amount, _, envelope] = s.modulator.params;
    let [left, mid, right] = parts(r);
    let run = Rect::from_min_max(left.min, pos2(mid.center().x, r.bottom()));
    let one = Rect::from_min_max(pos2(run.right() + 12.0, r.top()), mid.max);
    let cycles = 3.0 + (speed * 7.0).round();
    let bar = Rect::from_min_size(run.min, vec2(run.width() * speed, 5.0));
    p.rect_filled(bar, 2.0, c(Hue::Blue, on));
    let body = Rect::from_min_max(pos2(run.left(), run.top() + 10.0), run.max);
    line(p, vec![body.left_center(), body.right_center()], 1.0, KEY);
    let half = 0.5 * body.height() * amount;
    let place = |x: f32| {
        let k = x.floor() as i64;
        let (arrived, remains) = contour(envelope, x.fract());
        let from = chance(k - 1);
        (from + (chance(k) - from) * arrived) * remains
    };
    let n = 320;
    let at = |i: usize| {
        let f = i as f32 / n as f32;
        pos2(body.left() + f * body.width(), body.center().y - half * place(f * cycles))
    };
    line(p, (0..=n).map(at).collect(), 2.5, c(Hue::Green, on));
    for k in 0..=cycles as usize {
        let x = body.left() + k as f32 / cycles * body.width();
        line(p, vec![pos2(x, body.bottom() - 4.0), pos2(x, body.bottom())], 1.5, c(Hue::Blue, on));
    }
    if on {
        p.circle_filled(at(((0.15 * t).fract() * n as f32) as usize), 4.0, TEXT);
    }
    let shape = one.shrink2(vec2(0.0, 0.2 * one.height()));
    p.rect_stroke(one, 3.0, Stroke::new(1.0, KEY), StrokeKind::Inside);
    let pts: Vec<Pos2> = (0..=40)
        .map(|i| i as f32 / 40.0)
        .map(|x| {
            let (arrived, remains) = contour(envelope, x);
            pos2(shape.left() + 4.0 + x * (shape.width() - 8.0), shape.bottom() - shape.height() * arrived * remains)
        })
        .collect();
    line(p, pts, 2.5, c(Hue::Orange, on));
    let (target, which) = randomised(&s.modulator);
    targets(p, right, target, which, on);
}

/// Four sliders, one a controller, each beside the target and the value it reaches.
pub(super) fn controllers(p: &Painter, r: Rect, s: &Sound, live: &ModLive) {
    let on = s.modulator.on;
    let w = r.width() / 4.0;
    for (i, h) in Hue::ALL.into_iter().enumerate() {
        let col = Rect::from_min_size(pos2(r.left() + i as f32 * w, r.top()), vec2(w, r.height()));
        let col = col.shrink2(vec2((0.08 * w).max(3.0), 0.0));
        let ink = c(h, on);
        let side = 0.36 * col.width();
        let cells = Rect::from_min_max(pos2(col.left() + side + 3.0, col.top()), col.max);
        let track = Rect::from_min_size(col.min, vec2(side, col.height())).shrink2(vec2(0.0, 3.0));
        line(p, vec![track.center_top(), track.center_bottom()], 2.0, KEY);
        let knob = |x: f32| {
            let at = pos2(track.center().x, track.bottom() - x * track.height());
            Rect::from_center_size(at, vec2(track.width().min(24.0), 5.0))
        };
        match live.controllers[i] {
            Some(x) => {
                line(p, vec![track.center_bottom(), knob(x).center()], 4.0, ink);
                p.rect_filled(knob(x), 2.0, ink);
            }
            None => {
                p.rect_stroke(knob(0.5), 2.0, Stroke::new(1.5, DIM), StrokeKind::Inside);
            }
        }
        let (target, value) = route(&s.modulator, i);
        grid(p, cells, target, value, ink);
    }
}

/// The targets as rows and their values as places, the one reached filled.
fn grid(p: &Painter, r: Rect, target: Target, value: usize, ink: Color32) {
    let (w, h) = (r.width() / 4.0, r.height() / 4.0);
    for (k, t) in Target::WITH_MAIN.into_iter().enumerate() {
        for i in 0..t.values() {
            let cell = Rect::from_min_size(pos2(r.left() + i as f32 * w, r.top() + k as f32 * h), vec2(w, h));
            let reached = t == target && i == value;
            p.rect_filled(cell.shrink(1.0), 1.0, if reached { ink } else { KEY });
        }
    }
}
