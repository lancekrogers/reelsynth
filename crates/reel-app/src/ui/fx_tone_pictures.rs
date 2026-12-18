//! Pictures of the dual filter, the voice codec and the bit reducer, drawn from their values in
//! the colours of the encoders that change them.

use super::module_pictures::{c, lights, line};
use super::paint::KEY;
use crate::panel::Hue;
use egui::{Painter, Pos2, Rect, pos2};
use reel_dsp::fx::{
    MAX_BITS, baud_rate, codec_band, codec_bits, codec_loss, dual_high_hz, dual_low_hz, dual_octaves, dual_response_db,
    reducer_bits, reducer_curve, reducer_hz, reducer_model,
};
use std::f32::consts::TAU;

/// The band between the two filters from 20 Hz to 20 kHz, each filter an upright line at its
/// frequency, and where a loud sound lifts the band to as a thinner curve.
pub(super) fn dual_filter(p: &Painter, r: Rect, e: [f32; 4], on: bool) {
    let (low, high) = (dual_low_hz(e[0]), dual_high_hz(e[3]));
    let x_of = |hz: f32| (r.left() + (hz / 20.0).ln() / 1_000f32.ln() * r.width()).clamp(r.left(), r.right());
    let n = 200;
    let curve = |lift: f32| -> Vec<Pos2> {
        (0..=n)
            .map(|i| 20.0 * 1_000f32.powf(i as f32 / n as f32))
            .map(|hz| {
                let down = (30.0 - dual_response_db(hz, low * lift, high * lift, e[2])) / 66.0;
                pos2(x_of(hz), r.top() + down.clamp(0.0, 1.0) * r.height())
            })
            .collect()
    };
    line(p, vec![r.left_bottom(), r.right_bottom()], 1.0, KEY);
    line(p, curve(dual_octaves(e[1]).exp2()), 1.5, c(Hue::Green, on));
    for (hz, h) in [(low, Hue::Blue), (high, Hue::Orange)] {
        line(p, vec![pos2(x_of(hz), r.top()), pos2(x_of(hz), r.bottom())], 2.0, c(h, on));
    }
    line(p, curve(1.0), 2.5, c(Hue::Violet, on));
}

/// The line's band on top, a wave as the codec sends it with its lost pieces left out, a tick
/// for each symbol under it, and at the bottom the data pulses as strong as the telemetry.
pub(super) fn codec(p: &Painter, r: Rect, e: [f32; 4], on: bool) {
    let x_of = |hz: f32| r.left() + (hz / 60.0).ln() / 200f32.ln() * r.width();
    let bar = (0.1 * r.height()).clamp(3.0, 8.0);
    let top = r.top() + 0.5 * bar;
    line(p, vec![pos2(r.left(), top), pos2(r.right(), top)], 1.0, KEY);
    let [low, high] = codec_band(e[0]).map(x_of);
    p.rect_filled(Rect::from_min_max(pos2(low, r.top()), pos2(high, r.top() + bar)), 0.4 * bar, c(Hue::Blue, on));

    let symbols = (64.0 * baud_rate(e[2]) / baud_rate(1.0)).round().max(4.0) as usize;
    let sound =
        Rect::from_min_max(pos2(r.left(), r.top() + 0.18 * r.height()), pos2(r.right(), r.top() + 0.66 * r.height()));
    let width = sound.width() / symbols as f32;
    let pieces = 16;
    let gone = (codec_loss(e[1]) * pieces as f32).round() as usize;
    let lost = |k: usize| (k * 7 + 5) % pieces < gone;
    let mut run: Vec<Pos2> = Vec::new();
    for k in 0..symbols {
        let x = sound.left() + k as f32 * width;
        if lost(k * pieces / symbols) {
            line(p, std::mem::take(&mut run), 2.5, c(Hue::Green, on));
        } else {
            let level = reducer_curve(
                (1.5 * TAU * (k as f32 + 0.5) / symbols as f32).sin(),
                codec_bits(e[1]).round() as usize,
                2,
            );
            let y = sound.center().y - 0.48 * sound.height() * level;
            run.extend([pos2(x, y), pos2(x + width, y)]);
        }
        let tick = r.top() + 0.7 * r.height();
        line(
            p,
            vec![pos2(x + 0.5 * width, tick), pos2(x + 0.5 * width, tick + 0.06 * r.height())],
            1.5,
            c(Hue::Violet, on),
        );
    }
    line(p, run, 2.5, c(Hue::Green, on));

    let floor = r.bottom() - 2.0;
    let h = 0.16 * r.height() * e[3].clamp(0.0, 1.0);
    let bits = 24;
    let pulses = (0..bits)
        .flat_map(|k| {
            let y = floor - if 0b1011_0010_1110_0101_1010_0110u32 >> k & 1 == 1 { h } else { 0.0 };
            [k, k + 1].map(|k| pos2(r.left() + r.width() * k as f32 / bits as f32, y))
        })
        .collect();
    line(p, pulses, 2.0, c(Hue::Orange, on));
}

/// A wave as it leaves the converter, hanging from a stem at each new sample, and a row of
/// cells lit for the bits that are kept.
pub(super) fn reducer(p: &Painter, r: Rect, e: [f32; 4], on: bool) {
    let meter = Rect::from_min_max(pos2(r.right() - 10.0, r.top()), r.max);
    let room = Rect::from_min_max(r.min, pos2(meter.left() - 8.0, r.bottom()));
    lights(p, meter, e[3], on);
    let (bits, model) = (reducer_bits(e[1]), reducer_model(e[2]));
    let cell = room.width() / MAX_BITS as f32;
    let h = (0.09 * room.height()).clamp(4.0, 10.0);
    for k in 0..MAX_BITS {
        let x = room.left() + k as f32 * cell;
        let lit = Rect::from_min_max(pos2(x + 1.0, room.top()), pos2(x + cell - 1.0, room.top() + h));
        p.rect_filled(lit, 1.0, if k < bits { c(Hue::Green, on) } else { KEY });
    }
    let wave = Rect::from_min_max(pos2(room.left(), room.top() + 2.0 * h), room.max);
    let mid = wave.center().y;
    line(p, vec![pos2(wave.left(), mid), pos2(wave.right(), mid)], 1.0, KEY);
    let octaves = (reducer_hz(e[0], 48_000.0) / reducer_hz(0.0, 48_000.0)).log2();
    let samples = (6.0 * (0.55 * octaves).exp2()).round() as usize;
    let width = wave.width() / samples as f32;
    let mut held = Vec::new();
    for k in 0..samples {
        let x = wave.left() + k as f32 * width;
        let level = reducer_curve((1.5 * TAU * (k as f32 + 0.5) / samples as f32).sin(), bits, model);
        let y = mid - 0.46 * wave.height() * level;
        line(p, vec![pos2(x + 0.5 * width, mid), pos2(x + 0.5 * width, y)], 1.5, c(Hue::Blue, on));
        if model == 1 {
            held.push(pos2(x + 0.5 * width, y));
        } else {
            held.extend([pos2(x, y), pos2(x + width, y)]);
        }
    }
    line(p, held, 2.5, c(Hue::Violet, on));
}
