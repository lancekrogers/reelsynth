//! The screens of the stacked, shaped, pulse, spectral and bit-pattern engines, drawn with the
//! engines' own functions so that each shows what is heard.

use super::paint::{DIM, MIN_SIZE, TEXT, hue};
use super::pictures::{dashed, line};
use crate::panel::Hue;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, pos2, vec2};
use reel_dsp::pulse_pair::{pulse_interval, pulse_widths};
use reel_dsp::shaper::{Beside, OCTAVES, beside, crush, crush_bits, fold, fold_gain, octave};
use reel_dsp::spectral::{chorus_cents, spectral_cutoff, spectral_wave, spectrum, steps};
use reel_dsp::stack::{MAX_WAVES, entry_level, stack_entry, stack_spread, stack_wander, stack_waves};
use reel_dsp::stack::{wander_cents, wave_cents};
use reel_dsp::{bits as rows, follow_hz};
use std::f64::consts::TAU;

type Params = [f32; 4];

/// Points of `f` over 0 to 1 across `r`, where 1 is the top and -1 the bottom.
pub(super) fn curve(r: Rect, n: usize, f: impl Fn(f64) -> f64) -> Vec<Pos2> {
    (0..=n)
        .map(|i| i as f64 / n as f64)
        .map(|x| pos2(r.left() + x as f32 * r.width(), r.center().y - 0.5 * r.height() * f(x) as f32))
        .collect()
}

pub(super) fn split_left(r: Rect, share: f32, gap: f32) -> (Rect, Rect) {
    let x = r.left() + r.width() * share;
    (
        Rect::from_min_max(r.min, pos2(x - gap / 2.0, r.bottom())),
        Rect::from_min_max(pos2(x + gap / 2.0, r.top()), r.max),
    )
}

/// Room for a wave and its filter: side by side in a wide picture, else the filter below.
pub(super) fn wave_and_filter(r: Rect) -> (Rect, Rect) {
    if r.width() > 2.2 * r.height() {
        split_left(r, 0.7, 12.0)
    } else {
        let (a, b) = r.split_top_bottom_at_fraction(0.7);
        (a.shrink2(vec2(0.0, 3.0)), b.shrink2(vec2(0.0, 3.0)))
    }
}

/// The low-pass's response to a note at the left edge, over eight octaves, with its corner.
pub(super) fn filter(p: &Painter, r: Rect, v: f32, col: Color32) {
    const NOTE: f64 = 70.0;
    let cut = follow_hz(v, NOTE) / NOTE;
    let x = |h: f64| r.left() + r.width() * (h.log2() / 8.0).clamp(0.0, 1.0) as f32;
    let y = |h: f64| {
        let db = -10.0 * (1.0 + (h / cut).powi(4)).log10();
        r.bottom() - r.height() * ((db + 36.0) / 40.0).clamp(0.0, 1.0) as f32
    };
    let pts: Vec<Pos2> = (0..=80).map(|i| 2f64.powf(i as f64 / 10.0)).map(|h| pos2(x(h), y(h))).collect();
    line(p, vec![r.left_bottom(), r.right_bottom()], 1.0, DIM.gamma_multiply(0.5));
    line(p, pts, 2.0, col);
    p.circle_filled(pos2(x(cut), y(cut)), 3.5, col);
}

/// The waves side by side in pitch, the note's own pitch in the middle and the whole width a
/// semitone, each bar filling as its wave comes in, over a line of when each one starts.
pub(super) fn stack(p: &Painter, r: Rect, params: &Params, t: f32, unit: f32) {
    let r = r.shrink2(vec2(10.0, 4.0));
    let n = stack_waves(params[0]);
    let (spread, wander, entry) = (stack_spread(params[2]), stack_wander(params[3]), stack_entry(params[1]));
    let font = FontId::proportional((unit * 0.75).clamp(MIN_SIZE, 12.0));
    let times = Rect::from_min_max(pos2(r.left(), r.bottom() - 8.0), r.max);
    let plot = Rect::from_min_max(pos2(r.left(), r.top() + 6.0), pos2(r.right(), times.top() - 10.0));
    let x = |cents: f64| plot.center().x + (cents / 100.0) as f32 * plot.width() * 0.86;
    dashed(p, &[pos2(x(0.0), plot.top()), pos2(x(0.0), plot.bottom())], 1.0, DIM);
    let ends = [-spread / 2.0, spread / 2.0].map(|c| pos2(x(c), plot.bottom() + 4.0));
    line(p, ends.to_vec(), 2.0, hue(Hue::Violet));
    for e in ends {
        line(p, vec![e - vec2(0.0, 3.0), e + vec2(0.0, 3.0)], 2.0, hue(Hue::Violet));
    }
    let now = t as f64 % (entry * n as f64 + 1.5);
    let width = (plot.width() * 0.012).clamp(2.0, 5.0);
    for k in 0..n {
        let home = wave_cents(k, n, spread);
        let at = x(home + wander_cents(k, t as f64, wander));
        let top = plot.top() + 5.0;
        let fill = plot.bottom() - (plot.bottom() - top) * entry_level(k, now, entry) as f32;
        line(p, vec![pos2(at, plot.bottom()), pos2(at, top)], width, hue(Hue::Blue).gamma_multiply(0.3));
        line(p, vec![pos2(at, plot.bottom()), pos2(at, fill)], width, hue(Hue::Blue));
        if wander > 0.0 {
            let y = plot.top() + if k % 2 == 0 { 0.0 } else { 3.0 };
            line(p, vec![pos2(x(home - wander), y), pos2(x(home + wander), y)], 2.0, hue(Hue::Orange));
        }
    }
    p.text(plot.left_top(), Align2::LEFT_TOP, format!("{n} of {MAX_WAVES}"), font, hue(Hue::Blue));
    let y = times.center().y;
    line(p, vec![pos2(times.left(), y), pos2(times.right(), y)], 1.0, DIM);
    let full = (entry * (MAX_WAVES - 1) as f64).max(1.0);
    for k in 0..n {
        let from = (k as f64 - 1.0).max(0.0) * entry / full;
        let to = k as f64 * entry / full;
        let at = |s: f64| times.left() + s as f32 * times.width();
        line(p, vec![pos2(at(from), y + 3.0), pos2(at(to), y - 3.0)], 2.0, hue(Hue::Green));
        p.circle_filled(pos2(at(to), y - 3.0), 2.5, hue(Hue::Green));
    }
}

/// The transfer curve the wave is folded by, with the crusher's steps, beside the octave and
/// the wave that comes out; under it the twin or the ring modulator.
pub(super) fn shaper(p: &Painter, r: Rect, params: &Params, t: f32, unit: f32) {
    let r = r.shrink(6.0);
    let side = (r.width() * 0.4).min(r.height());
    let (left, right) = split_left(r, side / r.width(), 10.0);
    let plot = Rect::from_center_size(left.center(), vec2(left.width(), left.width().min(left.height())));
    let g = fold_gain(params[0]);
    let bits = crush_bits(params[3]);
    let axis = Stroke::new(1.0, DIM.gamma_multiply(0.6));
    p.line_segment([pos2(plot.left(), plot.center().y), pos2(plot.right(), plot.center().y)], axis);
    p.line_segment([pos2(plot.center().x, plot.top()), pos2(plot.center().x, plot.bottom())], axis);
    let bend = |x: f64| fold(2.0 * x - 1.0, g);
    if bits.is_some() {
        line(p, curve(plot.shrink(2.0), 320, |x| crush(bend(x), bits)), 3.0, hue(Hue::Orange));
    }
    line(p, curve(plot.shrink(2.0), 160, bend), if bits.is_some() { 1.0 } else { 2.0 }, hue(Hue::Blue));

    let (ladder, rest) = right.split_top_bottom_at_fraction(0.2);
    let font = FontId::proportional((unit * 0.7).clamp(MIN_SIZE, 11.0));
    let chosen = octave(params[1]);
    for (i, o) in OCTAVES.iter().enumerate() {
        let x = ladder.left() + ladder.width() * (i as f32 + 0.5) / OCTAVES.len() as f32;
        let at = pos2(x, ladder.center().y);
        let lit = *o == chosen;
        if lit {
            let size = vec2(ladder.width() / OCTAVES.len() as f32 - 3.0, ladder.height().max(font.size * 1.3));
            let cell = Rect::from_center_size(at, size);
            p.rect_stroke(cell, 2.0, Stroke::new(1.5, hue(Hue::Green)), egui::StrokeKind::Inside);
        }
        let label = if *o > 0 { format!("+{o}") } else { o.to_string() };
        p.text(at, Align2::CENTER_CENTER, label, font.clone(), if lit { hue(Hue::Green) } else { DIM });
    }

    let (wave, partner) = rest.split_top_bottom_at_fraction(0.68);
    let wave = wave.shrink2(vec2(0.0, 4.0));
    let partner = partner.shrink2(vec2(0.0, 2.0));
    const CYCLES: f64 = 2.0;
    let turn = |x: f64, ratio: f64| (TAU * CYCLES * x * ratio).sin();
    let drift = t as f64 * 0.15;
    let (ratio, ring) = match beside(params[2]) {
        Beside::Detune(c) if c < 0.05 => (None, false),
        Beside::Detune(c) => (Some(2f64.powf(c / 1200.0 * 6.0)), false),
        Beside::Ring(r) => (Some(r), true),
    };
    let other = |x: f64| ratio.map(|r| turn(x + if ring { 0.0 } else { drift / CYCLES }, r));
    let out = |x: f64| {
        let one = fold(turn(x, 1.0), g);
        let x = match other(x) {
            Some(b) if ring => one * b,
            Some(b) => 0.5 * (one + fold(b, g)),
            None => one,
        };
        crush(x, bits)
    };
    line(p, vec![wave.left_center(), wave.right_center()], 1.0, DIM.gamma_multiply(0.5));
    line(p, curve(wave, 400, out), 2.0, TEXT);
    if let Some(r) = ratio {
        let shape = |x: f64| if ring { turn(x, r) } else { fold(turn(x + drift / CYCLES, r), g) };
        line(p, curve(partner, 200, shape), 1.5, hue(Hue::Violet));
    } else {
        line(p, vec![partner.left_center(), partner.right_center()], 1.0, hue(Hue::Violet).gamma_multiply(0.35));
    }
}

/// The two pulse trains, the second at its interval and its height, their edges moving with
/// the sweep, over the filter's response.
pub(super) fn pulse_pair(p: &Painter, r: Rect, params: &Params, t: f32) {
    let r = r.shrink(6.0);
    let (trains, response) = wave_and_filter(r);
    let (first, second) = trains.split_top_bottom_at_fraction(0.5);
    let widths = pulse_widths(params[3], t as f64);
    let ratio = 2f64.powf(pulse_interval(params[2]) as f64 / 12.0);
    const CYCLES: f64 = 3.0;
    let height = 0.12 + 0.88 * params[1].clamp(0.0, 1.0) as f64;
    let rows = [(first, widths[0], 1.0, 0.0, 1.0, TEXT), (second, widths[1], ratio, 0.25, height, hue(Hue::Violet))];
    for (i, (row, width, ratio, start, tall, col)) in rows.into_iter().enumerate() {
        let row = row.shrink2(vec2(8.0, (row.height() * 0.12).min(4.0)));
        let x = |cycle: f64| row.left() + ((cycle - start) / (CYCLES * ratio)) as f32 * row.width();
        let low = row.bottom();
        let high = low - tall as f32 * row.height();
        let last = start + CYCLES * ratio;
        let first_edge = start.ceil() as i64 - 1;
        let mut pts = vec![pos2(row.left(), if start.fract() < width { high } else { low })];
        for c in first_edge..=last.ceil() as i64 {
            let c = c as f64;
            for (at, from, to) in [(c, low, high), (c + width, high, low)] {
                if at > start && at < last {
                    pts.extend([pos2(x(at), from), pos2(x(at), to)]);
                }
            }
        }
        let end = pts[pts.len() - 1].y;
        pts.push(pos2(row.right(), end));
        line(p, pts, 2.0, col);
        if params[3] > 0.0 {
            for c in first_edge..=last as i64 {
                let at = x(c as f64 + width);
                if at > row.left() && at < row.right() {
                    line(p, vec![pos2(at, low), pos2(at, high)], 2.5, hue(Hue::Orange));
                }
            }
        }
        if i == 1 {
            let meter = row.right() + 5.0;
            line(p, vec![pos2(meter, low), pos2(meter, row.top())], 3.0, DIM.gamma_multiply(0.5));
            let lit = low - params[1].clamp(0.0, 1.0) * row.height();
            line(p, vec![pos2(meter, low), pos2(meter, lit)], 3.0, hue(Hue::Green));
        }
    }
    filter(p, response, params[0], hue(Hue::Blue));
}

/// The harmonics the wave is made of, the filter over them and what the phase takes away,
/// beside the steps one cycle is drawn with and its chorus copies.
pub(super) fn spectral(p: &Painter, r: Rect, params: &Params, t: f32) {
    let r = r.shrink(6.0);
    let (left, right) = split_left(r, 0.5, 12.0);
    let (_, len) = spectral_wave(params[0]);
    let shown = (len / 2).clamp(4, 16);
    let y =
        |v: f64| left.bottom() - left.height() * ((20.0 * v.max(1e-6).log10() + 42.0) / 46.0).clamp(0.0, 1.0) as f32;
    let x = |h: f64| left.left() + left.width() * ((h - 0.5) / shown as f64) as f32;
    let levels = spectrum(params);
    let whole = spectrum(&[params[0], params[1], 0.0, 0.0]);
    let bar = (left.width() / shown as f32 * 0.5).max(1.5);
    for h in 1..=shown.min(levels.len()) {
        let at = x(h as f64);
        let (top, full) = (y(levels[h - 1]), y(whole[h - 1]));
        if full < top - 0.5 {
            line(p, vec![pos2(at, top), pos2(at, full)], bar, hue(Hue::Violet));
        }
        if top < left.bottom() - 0.5 {
            line(p, vec![pos2(at, left.bottom()), pos2(at, top)], bar, hue(Hue::Blue));
        }
    }
    line(p, vec![left.left_bottom(), left.right_bottom()], 1.0, DIM);
    let cut = spectral_cutoff(params[1]) as f64;
    let response: Vec<Pos2> = (0..=60)
        .map(|i| 0.5 + shown as f64 * i as f64 / 60.0)
        .map(|h| pos2(x(h), y((1.0 + (h / cut).powi(4)).powf(-0.5))))
        .collect();
    line(p, response, 1.5, hue(Hue::Green));

    let table = steps(params);
    let cycle = |shift: f64| {
        curve(right, 8 * len, |u| table[((u + shift).rem_euclid(1.0) * len as f64) as usize % len] as f64 / 127.0)
    };
    line(p, vec![right.left_center(), right.right_center()], 1.0, DIM.gamma_multiply(0.5));
    if let Some(c) = chorus_cents(params[3]) {
        let shift = (0.03 + 0.1 * params[3] as f64) * (1.0 + 0.5 * (TAU * t as f64 * c / 60.0).sin());
        for s in [-shift, shift] {
            line(p, cycle(s), 1.2, hue(Hue::Orange));
        }
    }
    line(p, cycle(0.0), 2.0, hue(Hue::Blue));
}

/// The row of steps this machine plays, its length ticked below, the steps that are noise this
/// time round, and the filter's response.
pub(super) fn bits(p: &Painter, r: Rect, params: &Params, machine: u64, t: f32) {
    let r = r.shrink(6.0);
    let (row, response) = wave_and_filter(r);
    let wave = rows::row_steps(machine, params[1], params[2]);
    let n = wave.len();
    let w = row.width() / n as f32;
    let plot = Rect::from_min_max(row.min, pos2(row.right(), row.bottom() - 7.0));
    let pass = (t * 3.0) as u64;
    let noisy = |i: usize, salt: u64| {
        let mut z = (pass << 20) ^ ((i as u64) << 4) ^ salt;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z >> 40) as f32 / (1u64 << 24) as f32).fract()
    };
    let mid = plot.center().y;
    line(p, vec![plot.left_center(), plot.right_center()], 1.0, DIM.gamma_multiply(0.5));
    for (i, v) in wave.iter().enumerate() {
        let random = noisy(i, 1) < params[3].clamp(0.0, 1.0);
        let (v, col) = if random { (2.0 * noisy(i, 2) as f64 - 1.0, hue(Hue::Orange)) } else { (*v, hue(Hue::Green)) };
        let x = plot.left() + i as f32 * w;
        let y = mid - 0.5 * plot.height() * v as f32;
        let cell = Rect::from_two_pos(pos2(x + 0.5, mid), pos2(x + w.max(1.5) - 0.5, y));
        p.rect_filled(cell, 0.0, col.gamma_multiply(0.45));
        line(p, vec![pos2(x, y), pos2(x + w, y)], 2.0, col);
    }
    for i in 0..=n {
        let x = row.left() + i as f32 * w;
        let tall = if i % 4 == 0 { 6.0 } else { 3.0 };
        line(p, vec![pos2(x, row.bottom()), pos2(x, row.bottom() - tall)], 1.0, hue(Hue::Violet));
    }
    filter(p, response, params[0], hue(Hue::Blue));
}
