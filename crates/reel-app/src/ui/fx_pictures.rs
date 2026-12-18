//! Pictures of the dynamic low-pass and the coil reverb, drawn from their values in the colours
//! of the encoders that change them.

use super::module_pictures::{c, lights, line};
use super::paint::KEY;
use crate::panel::Hue;
use egui::{Mesh, Painter, Pos2, Rect, pos2};
use reel_dsp::fx::{coil_seconds, coil_tone_hz, cutoff_hz, hit_drive, hit_octaves, hit_response_db};

/// Seconds across the coil's tail, and the fall it is drawn to is 60 dB.
const LONGEST_TAIL: f32 = 6.0;

/// The filter from 20 Hz to 20 kHz: its resting cutoff an upright line, its corner the curve,
/// and what a hit opens the band out to a second curve. On the right, a wave as driven into it.
pub(super) fn dynamic(p: &Painter, r: Rect, e: [f32; 4], on: bool) {
    let filter = Rect::from_min_max(r.min, pos2(r.left() + 0.7 * r.width(), r.bottom()));
    let wave = Rect::from_min_max(pos2(r.left() + 0.77 * r.width(), r.top()), r.max);
    let rest = cutoff_hz(e[0], 44_100.0);
    let open = (rest * hit_octaves(e[1]).exp2()).min(cutoff_hz(1.0, 44_100.0));
    let n = 120;
    let x_of = |hz: f32| filter.left() + (hz / 20.0).ln() / 1_000f32.ln() * filter.width();
    let curve = |cutoff: f32| -> Vec<Pos2> {
        (0..=n)
            .map(|i| 20.0 * 1_000f32.powf(i as f32 / n as f32))
            .map(|hz| {
                let down = (12.0 - hit_response_db(hz / cutoff, e[2])) / 48.0;
                pos2(x_of(hz), filter.top() + down.clamp(0.0, 1.0) * filter.height())
            })
            .collect()
    };
    let (shut, hit) = (curve(rest), curve(open));
    let mut opened = Mesh::default();
    for (a, b) in shut.iter().zip(&hit) {
        let k = opened.vertices.len() as u32;
        opened.colored_vertex(*a, c(Hue::Green, on).gamma_multiply(0.3));
        opened.colored_vertex(pos2(b.x, b.y.min(a.y)), c(Hue::Green, on).gamma_multiply(0.3));
        if k > 0 {
            opened.add_triangle(k - 2, k - 1, k);
            opened.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(opened);
    line(p, vec![filter.left_bottom(), filter.right_bottom()], 1.0, KEY);
    line(p, hit, 1.5, c(Hue::Green, on));
    line(p, vec![pos2(x_of(rest), filter.top()), pos2(x_of(rest), filter.bottom())], 2.0, c(Hue::Blue, on));
    line(p, shut, 2.5, c(Hue::Violet, on));
    let mid = wave.center().y;
    line(p, vec![pos2(wave.left(), mid), pos2(wave.right(), mid)], 1.0, KEY);
    let top = hit_drive(0.8, e[3]).max(0.01);
    let cycle = (0..=64).map(|i| i as f32 / 64.0).map(|f| {
        let y = hit_drive(0.8 * (std::f32::consts::TAU * f).sin(), e[3]) / top;
        pos2(wave.left() + f * wave.width(), mid - 0.42 * wave.height() * y)
    });
    line(p, cycle.collect(), 2.5, c(Hue::Orange, on));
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
