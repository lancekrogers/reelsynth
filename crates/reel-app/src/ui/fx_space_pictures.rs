//! Pictures of the feedback plate, the sideband delay and the phaser, drawn from their values in
//! the colours of the encoders that change them.

use super::module_pictures::{c, lights, line};
use super::paint::{KEY, TEXT};
use crate::panel::Hue;
use egui::{Painter, Rect, Vec2, pos2, vec2};
use reel_dsp::fx::{
    delay_seconds, phaser_hz, phaser_octaves, phaser_response_db, phaser_speed, plate_feedback, shift_hz,
    sideband_balance, sideband_feedback,
};
use std::f32::consts::TAU;

/// The picture's place and, at its right edge, the place of a column of lights.
fn beside_meter(r: Rect) -> (Rect, Rect) {
    let meter = Rect::from_min_max(pos2(r.right() - 10.0, r.top()), r.max);
    (Rect::from_min_max(r.min, pos2(meter.left() - 8.0, r.bottom())), meter)
}

/// A plate seen from above its near corner: as wide as x and as deep as y, with a layer above it
/// for each time the sound is fed back, fading as the sound does.
pub(super) fn plate(p: &Painter, r: Rect, e: [f32; 4], on: bool) {
    let (room, meter) = beside_meter(r);
    lights(p, meter, e[3], on);
    let layers = 6;
    let size = |v: f32| 0.25 + 0.75 * v.clamp(0.0, 1.0);
    let x = vec2(0.6 * room.width(), 0.0) * size(e[0]);
    let y = vec2(0.36 * room.width(), -0.4 * room.height()) * size(e[1]);
    let near = pos2(room.left() + 2.0, room.bottom() - 3.0);
    let gain = plate_feedback(e[2]);
    for k in 1..layers {
        let strength = gain.powi(k);
        if strength < 0.04 {
            break;
        }
        let at = near - vec2(0.0, 0.55 * room.height() * k as f32 / (layers - 1) as f32);
        let w = 0.6 + 2.4 * strength;
        line(p, vec![at, at + x, at + x + y, at + y, at], w, c(Hue::Violet, on));
    }
    let cells = if room.height() < 60.0 { 3 } else { 5 };
    for k in 0..=cells {
        let f = k as f32 / cells as f32;
        let w = if k == 0 || k == cells { 3.0 } else { 1.5 };
        let across = |from: Vec2, along: Vec2| vec![near + from, near + from + along];
        line(p, across(y * f, x), w, c(Hue::Blue, on));
        line(p, across(x * f, y), w, c(Hue::Green, on));
    }
}

/// Repeats from left to right at their times along the foot, each a bar higher or lower than the
/// last by the shift and shorter as they fade; which way they go is the bar on the right.
pub(super) fn sideband(p: &Painter, r: Rect, e: [f32; 4], on: bool) {
    let (room, meter) = beside_meter(r);
    let foot = room.bottom();
    let room = Rect::from_min_max(room.min, pos2(room.right(), foot - 0.12 * room.height()));
    let mid = room.center().y;
    line(p, vec![pos2(room.left(), foot), pos2(room.right(), foot)], 1.0, KEY);
    let step = 0.92 * room.width() * delay_seconds(e[1], None).0 / 1.5;
    let climb = 0.16 * room.height() * (0.02 + 0.98 * (shift_hz(e[0]) / shift_hz(1.0)).cbrt());
    let balance = sideband_balance(e[3]);
    let start = pos2(room.left() + 6.0, mid);
    let across = (room.right() - 4.0 - start.x) / step;
    for k in 1..=(across as usize).min(60) {
        let x = start.x + k as f32 * step;
        line(p, vec![pos2(x, foot), pos2(x, foot - 0.12 * r.height())], 2.0, c(Hue::Green, on));
    }
    for (way, share) in [(-1.0, 0.5 + 0.5 * balance), (1.0, 0.5 - 0.5 * balance)] {
        if share < 0.02 {
            continue;
        }
        let n = (0.48 * room.height() / climb).min(across);
        line(p, vec![start, start + vec2(n * step, way * n * climb)], 0.8 + 1.2 * share, c(Hue::Blue, on));
        let mut half = 0.3 * room.height() * share;
        for k in 1..=(n as usize).min(60) {
            let at = start + vec2(k as f32 * step, way * k as f32 * climb);
            line(p, vec![at - vec2(0.0, half), at + vec2(0.0, half)], 3.0, c(Hue::Violet, on));
            half *= sideband_feedback(e[2]);
            if half < 0.5 {
                break;
            }
        }
    }
    p.circle_filled(start, 5.0, TEXT);
    let split = meter.center().y;
    p.rect_filled(meter, 1.0, KEY);
    let up = split - 0.5 * meter.height() * (0.5 + 0.5 * balance);
    let down = split + 0.5 * meter.height() * (0.5 - 0.5 * balance);
    p.rect_filled(Rect::from_min_max(pos2(meter.left(), up), pos2(meter.right(), down)), 1.0, c(Hue::Orange, on));
    line(p, vec![pos2(meter.left(), split), pos2(meter.right(), split)], 2.0, TEXT);
}

/// What the notches cut out, from 20 Hz to 20 kHz, where they are now; how far they swing either
/// side of the frequency is the bar on top, and how fast the wave beneath.
pub(super) fn phaser(p: &Painter, r: Rect, e: [f32; 4], on: bool, t: f32) {
    let wave_h = 0.16 * r.height();
    let plot =
        Rect::from_min_max(pos2(r.left(), r.top() + 0.1 * r.height()), pos2(r.right(), r.bottom() - 1.4 * wave_h));
    let x_of =
        |hz: f32| (plot.left() + (hz / 20.0).ln() / 1_000f32.ln() * plot.width()).clamp(plot.left(), plot.right());
    let (rest, octaves, speed) = (phaser_hz(e[0]), phaser_octaves(e[3]), phaser_speed(e[2]));
    let swing = if on { (TAU * speed * t).sin() } else { 0.0 };
    let notch = rest * (octaves * swing).exp2();
    line(p, vec![plot.left_bottom(), plot.right_bottom()], 1.0, KEY);
    let n = 240;
    let curve = (0..=n)
        .map(|i| 20.0 * 1_000f32.powf(i as f32 / n as f32))
        .map(|hz| {
            let down = (9.0 - phaser_response_db(hz, notch, e[1])) / 39.0;
            pos2(x_of(hz), plot.top() + down.clamp(0.0, 1.0) * plot.height())
        })
        .collect();
    line(p, curve, 2.5, c(Hue::Green, on));
    line(p, vec![pos2(x_of(rest), plot.top()), pos2(x_of(rest), plot.bottom())], 2.0, c(Hue::Blue, on));
    let reach = [x_of(rest * (-octaves).exp2()), x_of(rest * octaves.exp2())];
    let y = r.top() + 3.0;
    line(p, vec![pos2(reach[0] - 1.0, y), pos2(reach[1] + 1.0, y)], 3.0, c(Hue::Orange, on));
    for x in reach {
        line(p, vec![pos2(x, r.top()), pos2(x, r.top() + 7.0)], 2.0, c(Hue::Orange, on));
    }
    let cycles = 1.0 + 11.0 * e[2].clamp(0.0, 1.0);
    let mid = r.bottom() - 0.5 * wave_h;
    let wave = (0..=n)
        .map(|i| i as f32 / n as f32)
        .map(|f| pos2(r.left() + f * r.width(), mid - 0.42 * wave_h * (TAU * cycles * f).sin()))
        .collect();
    line(p, wave, 2.0, c(Hue::Violet, on));
}
