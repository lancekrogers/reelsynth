//! Pictures of the split compressor and the coil reverb, drawn from their values in the colours
//! of the encoders that change them.

use super::module_pictures::{c, lights, line};
use super::paint::{DIM, KEY};
use crate::panel::Hue;
use egui::{Painter, Pos2, Rect, pos2};
use reel_dsp::fx::{coil_seconds, coil_tone_hz, power_db, split_hz, steady_gain_db};

const LOWEST_DB: f32 = -48.0;
/// Seconds across the coil's tail, and the fall it is drawn to is 60 dB.
const LONGEST_TAIL: f32 = 6.0;

/// Left, how loud the low band comes out (up) for how loud it goes in (across), against the
/// diagonal of an untouched sound. Right, one hit: the front that gets through, the squeezed
/// body, and the climb back. Below, the frequencies squeezed, up to the split.
pub(super) fn compressor(p: &Painter, r: Rect, e: [f32; 4], on: bool) {
    let strip = Rect::from_min_max(pos2(r.left(), r.bottom() - (0.14 * r.height()).min(12.0)), r.max);
    let main = Rect::from_min_max(r.min, pos2(r.right(), strip.top() - (0.1 * r.height()).min(10.0)));
    let gap = main.width() * 0.06;
    let side = 0.3 * main.width();
    let curve = Rect::from_min_size(main.min, egui::vec2(side, main.height()));
    let hit = Rect::from_min_max(pos2(curve.right() + gap, main.top()), main.max);
    transfer(p, curve, power_db(e[3]), on);
    one_hit(p, hit, e, on);
    bands(p, strip, split_hz(e[0]), on);
}

fn transfer(p: &Painter, r: Rect, power: f32, on: bool) {
    let at = |input: f32, output: f32| {
        let x = r.left() + (input - LOWEST_DB) / -LOWEST_DB * r.width();
        let y = r.bottom() - (output - LOWEST_DB) / -LOWEST_DB * r.height();
        pos2(x, y.clamp(r.top(), r.bottom()))
    };
    line(p, vec![r.left_bottom(), r.right_bottom()], 1.0, KEY);
    line(p, vec![r.left_bottom(), r.left_top()], 1.0, KEY);
    line(p, vec![at(LOWEST_DB, LOWEST_DB), at(0.0, 0.0)], 1.0, DIM);
    let out = (0..=96).map(|i| LOWEST_DB * (1.0 - i as f32 / 96.0)).map(|l| at(l, l + steady_gain_db(l, power)));
    line(p, out.collect(), 3.0, c(Hue::Orange, on));
}

/// The front is wider the more punch lets through; the climb back is shorter the more rounds.
fn one_hit(p: &Painter, r: Rect, e: [f32; 4], on: bool) {
    let full = r.top() + r.height() * 0.1;
    let depth = (-steady_gain_db(0.0, power_db(e[3]))).max(0.0) / 20.0;
    let body = (full + r.height() * 0.85 * depth).min(r.bottom() - 4.0);
    let start = r.left() + r.width() * 0.04;
    let end = r.left() + r.width() * 0.55;
    let front = start + (end - start) * (0.04 + 0.6 * e[1].clamp(0.0, 1.0));
    let climb = end + (r.right() - end) * (0.08 + 0.87 * (1.0 - e[2].clamp(0.0, 1.0)));
    line(p, vec![r.left_bottom(), r.right_bottom()], 1.0, KEY);
    p.rect_filled(Rect::from_min_max(pos2(start, body), pos2(end, r.bottom())), 0.0, KEY);
    let bend = |from: Pos2, to: Pos2| -> Vec<Pos2> {
        (0..=24)
            .map(|i| i as f32 / 24.0)
            .map(|f| {
                pos2(
                    from.x + f * (to.x - from.x),
                    from.y + (1.0 - (-4.0 * f).exp()) / (1.0 - (-4.0f32).exp()) * (to.y - from.y),
                )
            })
            .collect()
    };
    let spike = bend(pos2(start, full), pos2(front, body));
    for w in spike.windows(2) {
        let strip = Rect::from_min_max(pos2(w[0].x, w[0].y.max(w[1].y)), pos2(w[1].x, body));
        p.rect_filled(strip, 0.0, c(Hue::Green, on).gamma_multiply(0.35));
    }
    line(p, vec![pos2(front, body), pos2(end, body)], 2.0, c(Hue::Orange, on));
    line(p, spike, 3.0, c(Hue::Green, on));
    line(p, bend(pos2(end, body), pos2(climb, full)), 3.0, c(Hue::Violet, on));
}

/// The range from 20 Hz to 20 kHz, lit up to `split`.
fn bands(p: &Painter, r: Rect, split: f32, on: bool) {
    let f = (split / 20.0).ln() / 1_000f32.ln();
    let x = r.left() + f.clamp(0.0, 1.0) * r.width();
    p.rect_filled(r, 2.0, KEY);
    p.rect_filled(Rect::from_min_max(r.min, pos2(x, r.bottom())), 2.0, c(Hue::Blue, on).gamma_multiply(0.6));
    line(p, vec![pos2(x, r.top() - 0.4 * r.height()), pos2(x, r.bottom() + 0.25 * r.height())], 3.0, c(Hue::Blue, on));
}

/// A coil with more windings the more turns, its tail dying away beneath it, the tone a bar
/// along the top as far as the highs reach, and the mix a column of lights.
pub(super) fn coil(p: &Painter, r: Rect, e: [f32; 4], on: bool) {
    let meter = Rect::from_min_max(pos2(r.right() - 10.0, r.top()), r.max);
    let room = Rect::from_min_max(r.min, pos2(meter.left() - 8.0, r.bottom()));
    lights(p, meter, e[3], on);
    let bright = (coil_tone_hz(e[0]) / 1_000.0).ln() / 12f32.ln();
    let bar = Rect::from_min_max(
        room.min,
        pos2(room.left() + room.width() * (0.1 + 0.9 * bright), room.top() + (0.07 * room.height()).clamp(2.0, 5.0)),
    );
    p.rect_filled(bar, 2.0, c(Hue::Blue, on));
    let windings = 4 + (14.0 * e[1].clamp(0.0, 1.0)).round() as usize;
    let mid = room.top() + room.height() * 0.37;
    let amp = room.height() * 0.2;
    let pitch = room.width() / (windings as f32 + 1.5);
    let n = windings * 28;
    let turn = |i: usize| std::f32::consts::TAU * i as f32 / 28.0;
    let wire = (0..=n)
        .map(|i| {
            pos2(
                room.left() + pitch * (0.75 + i as f32 / 28.0) + 0.45 * pitch * turn(i).sin(),
                mid - amp * turn(i).cos(),
            )
        })
        .collect();
    line(p, wire, 2.5, c(Hue::Green, on));
    let floor = room.bottom();
    let h = room.height() * 0.3;
    let secs = coil_seconds(e[2]);
    line(p, vec![room.left_bottom(), room.right_bottom()], 1.0, KEY);
    let bars = 48;
    for k in 0..bars {
        let f = (k as f32 + 0.5) / bars as f32;
        let level = 1.0 - f * LONGEST_TAIL / secs;
        if level <= 0.0 {
            break;
        }
        let x = room.left() + room.width() * f;
        line(p, vec![pos2(x, floor), pos2(x, floor - h * level)], 2.5, c(Hue::Violet, on));
    }
}
