//! Pictures of the effect and the modulator, drawn from their values. Each element takes the
//! colour of the encoder that changes it; a module that is off is drawn faint.

use super::paint::{DIM, KEY, TEXT, hue};
use crate::panel::Hue;
use crate::panel::modulators::ModLive;
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2};
use reel_core::modulation::{bipolar, options};
use reel_core::{EffectKind, ModKind, Sound};
use reel_dsp::fx::{cutoff_hz, delay_seconds, gate_hold, reverb_seconds};
use reel_dsp::lfo::Shape as Wave;
use std::f32::consts::TAU;

pub(super) fn c(h: Hue, on: bool) -> Color32 {
    if on { hue(h) } else { hue(h).gamma_multiply(0.35) }
}

pub(super) fn line(p: &Painter, pts: Vec<Pos2>, w: f32, col: Color32) {
    p.add(Shape::line(pts, Stroke::new(w, col)));
}

pub fn effect(p: &Painter, r: Rect, s: &Sound, t: f32) {
    let r = r.shrink(8.0);
    let on = s.effect.on;
    let e = s.effect.params;
    match s.effect.kind {
        EffectKind::Delay => delay(p, r, e, on, t, s.effect.shifted[0] >= 0.5),
        EffectKind::Reverb => reverb(p, r, e, on),
        EffectKind::LowPassDrive => low_pass(p, r, e, on),
        EffectKind::GatedSpace => space(p, r, e, on),
        EffectKind::DynamicLowPass => super::fx_pictures::dynamic(p, r, e, on),
        EffectKind::CoilReverb => super::fx_pictures::coil(p, r, e, on),
        EffectKind::FeedbackPlate => super::fx_space_pictures::plate(p, r, e, on),
        EffectKind::DualFilter => super::fx_tone_pictures::dual_filter(p, r, e, on),
        EffectKind::VoiceCodec => super::fx_tone_pictures::codec(p, r, e, on),
        EffectKind::SidebandDelay => super::fx_space_pictures::sideband(p, r, e, on),
        EffectKind::Phaser => super::fx_space_pictures::phaser(p, r, e, on, t),
        EffectKind::BitReducer => super::fx_tone_pictures::reducer(p, r, e, on),
    }
}

/// How much of an effect is heard, as a column of ten lights.
pub(super) fn lights(p: &Painter, meter: Rect, mix: f32, on: bool) {
    let lights = 10;
    let lit = (mix.clamp(0.0, 1.0) * lights as f32).round() as usize;
    let h = meter.height() / lights as f32;
    for k in 0..lights {
        let cell = Rect::from_min_max(
            pos2(meter.left(), meter.bottom() - (k + 1) as f32 * h + 1.0),
            pos2(meter.right(), meter.bottom() - k as f32 * h - 1.0),
        );
        p.rect_filled(cell, 1.0, if k < lit { c(Hue::Orange, on) } else { KEY });
    }
}

/// A listener seen from behind, set into a grid that recedes toward the right: further in as
/// the distance grows, the grid brighter as the color does, the gate a line where the space is
/// cut, and the mix a column of lights.
fn space(p: &Painter, r: Rect, e: [f32; 4], on: bool) {
    let meter = Rect::from_min_max(pos2(r.right() - 10.0, r.top()), r.max);
    let room = Rect::from_min_max(r.min, pos2(meter.left() - 8.0, r.bottom()));
    let vanish = pos2(room.right(), room.center().y);
    let grid = c(Hue::Violet, on).gamma_multiply(0.35 + 0.65 * e[2]);
    for k in 0..=6 {
        let y = room.top() + room.height() * k as f32 / 6.0;
        line(p, vec![pos2(room.left(), y), vanish], 1.0, grid);
    }
    for k in 1..=7 {
        let f = 1.0 - (1.0 - k as f32 / 8.0).powi(2);
        let x = room.left() + f * room.width();
        let squeeze = 0.5 * room.height() * (1.0 - f);
        line(p, vec![pos2(x, vanish.y - squeeze), pos2(x, vanish.y + squeeze)], 1.0, grid);
    }
    if let Some(h) = gate_hold(e[1]) {
        let x = room.left() + room.width() * (0.15 + 0.8 * h);
        line(p, vec![pos2(x, room.top()), pos2(x, room.bottom())], 2.0, c(Hue::Green, on));
    }
    let d = e[0].clamp(0.0, 1.0);
    let size = room.height() * (0.42 - 0.24 * d);
    let base = pos2(room.left() + room.width() * (0.12 + 0.45 * d), room.bottom() - room.height() * 0.08 * (1.0 - d));
    let head = pos2(base.x, base.y - size * 0.95);
    let shoulders: Vec<Pos2> = (0..=16)
        .map(|i| std::f32::consts::PI * i as f32 / 16.0)
        .map(|a| pos2(base.x - 0.55 * size * a.cos(), base.y - 0.45 * size * a.sin()))
        .collect();
    line(p, shoulders, 2.0, c(Hue::Blue, on));
    p.circle_stroke(head, 0.3 * size, Stroke::new(2.0, c(Hue::Blue, on)));
    for side in [-1.0, 1.0] {
        p.circle_filled(pos2(head.x + side * 0.32 * size, head.y), 0.07 * size + 1.0, c(Hue::Orange, on));
    }
    lights(p, meter, e[3], on);
}

/// Echoes along a two-second line: left ones above the middle, right ones below.
fn delay(p: &Painter, r: Rect, e: [f32; 4], on: bool, t: f32, synced: bool) {
    let mid = r.center().y;
    line(p, vec![pos2(r.left(), mid), pos2(r.right(), mid)], 1.0, KEY);
    let secs = delay_seconds(e[0], synced.then_some(120.0)).0.max(0.01);
    let step = r.width() * 0.9 * secs / 2.0;
    let fb = e[2] * 0.95;
    let h = r.height() * 0.45;
    let x0 = r.left() + 4.0;
    p.rect_filled(Rect::from_min_max(pos2(x0, mid - h), pos2(x0 + 5.0, mid + h)), 2.0, TEXT.gamma_multiply(0.8));
    let mut amp = e[3].max(0.05);
    let mut n = 1;
    while amp > 0.03 && n < 40 {
        let wob = if e[1] > 0.005 { 0.04 * step * (t * (1.0 + 6.0 * e[1]) + n as f32).sin() } else { 0.0 };
        let x = x0 + n as f32 * step + wob;
        if x > r.right() - 4.0 {
            break;
        }
        let up = n % 2 == 1;
        let shown = amp.sqrt();
        let bar = if up {
            Rect::from_min_max(pos2(x, mid - h * shown), pos2(x + 5.0, mid))
        } else {
            Rect::from_min_max(pos2(x, mid), pos2(x + 5.0, mid + h * shown))
        };
        let col = if n == 1 { c(Hue::Blue, on) } else { c(Hue::Violet, on) };
        p.rect_filled(bar, 2.0, col);
        amp *= fb;
        n += 1;
    }
    let lvl = Rect::from_min_max(pos2(r.right() - 8.0, r.bottom() - r.height() * e[3]), r.right_bottom());
    p.rect_filled(lvl, 2.0, c(Hue::Orange, on));
    if e[1] > 0.005 {
        let pts = (0..=40)
            .map(|i| {
                let x = r.left() + r.width() * 0.3 * i as f32 / 40.0;
                pos2(x, r.top() + 6.0 + 4.0 * (i as f32 * 0.5 + t * 4.0 * e[1]).sin())
            })
            .collect();
        line(p, pts, 2.0, c(Hue::Green, on));
    }
}

/// A room whose width is its size, with the tail's decay drawn inside it.
fn reverb(p: &Painter, r: Rect, e: [f32; 4], on: bool) {
    let rt = reverb_seconds(e[1]);
    let w = r.width() * (0.25 + 0.75 * (rt / 7.0).sqrt());
    let room = Rect::from_min_max(pos2(r.left(), r.top()), pos2(r.left() + w, r.bottom()));
    p.rect_stroke(room, 4.0, Stroke::new(2.0, c(Hue::Green, on)), egui::StrokeKind::Inside);
    let n = 48;
    let bright = 0.3 + 0.7 * e[0];
    for i in 0..n {
        let f = i as f32 / n as f32;
        let level = (-6.9 * f).exp();
        let x = room.left() + 4.0 + f * (room.width() - 8.0);
        let fuzz = (1.0 - e[2] * f).max(0.0) * level;
        let top = room.bottom() - 4.0 - (room.height() - 8.0) * level;
        line(p, vec![pos2(x, room.bottom() - 4.0), pos2(x, top)], 2.0, c(Hue::Blue, on).gamma_multiply(bright));
        let spike = (room.height() - 8.0) * 0.15 * fuzz * ((i * 7 % 5) as f32 / 4.0);
        line(p, vec![pos2(x, top), pos2(x, top - spike)], 1.5, c(Hue::Violet, on));
    }
    let mix = Rect::from_min_max(pos2(r.right() - 8.0, r.bottom() - r.height() * e[3]), r.right_bottom());
    p.rect_filled(mix, 2.0, c(Hue::Orange, on));
    p.rect_filled(
        Rect::from_min_max(
            pos2(r.right() - 20.0, r.bottom() - r.height() * (1.0 - e[3])),
            pos2(r.right() - 12.0, r.bottom()),
        ),
        2.0,
        DIM,
    );
}

/// The filter's response from 20 Hz to 20 kHz, with the cutoff marked and the drive as a
/// flattened top.
fn low_pass(p: &Painter, r: Rect, e: [f32; 4], on: bool) {
    let fc = cutoff_hz(e[0], 44_100.0);
    let q = reel_dsp::fx::log_scale(e[2], 0.6, 12.0);
    let (lo, hi) = (20f32.ln(), 20_000f32.ln());
    let x_of = |f: f32| r.left() + (f.ln() - lo) / (hi - lo) * r.width();
    let top = r.top() + r.height() * 0.2;
    let db_px = r.height() * 0.8 / 48.0;
    let clip = 1.0 - 0.6 * e[1];
    let pts: Vec<Pos2> = (0..=80)
        .map(|i| {
            let f = (lo + (hi - lo) * i as f32 / 80.0).exp();
            let w = f / fc;
            let mag = 1.0 / ((1.0 - w * w).powi(2) + (w / q).powi(2)).sqrt();
            let db = (20.0 * mag.log10() * e[3].max(0.05)).clamp(-48.0, 24.0);
            let y = (top + r.height() * 0.2 - db * db_px).clamp(r.top() + r.height() * 0.2 * (1.0 - clip), r.bottom());
            pos2(x_of(f), y)
        })
        .collect();
    line(p, pts, 3.0, c(Hue::Orange, on));
    let x = x_of(fc);
    line(p, vec![pos2(x, r.top()), pos2(x, r.bottom())], 2.0, c(Hue::Blue, on));
    let peak = r.height() * 0.3 * (e[2]);
    p.circle_filled(pos2(x, top + r.height() * 0.2 - peak), 4.0 + 4.0 * e[2], c(Hue::Violet, on));
    let drive = Rect::from_min_max(pos2(r.left(), r.top()), pos2(r.left() + r.width() * e[1], r.top() + 5.0));
    p.rect_filled(drive, 2.0, c(Hue::Green, on));
}

pub fn modulator(p: &Painter, r: Rect, s: &Sound, live: &ModLive, t: f32) {
    let r = r.shrink(8.0);
    let on = s.modulator.on;
    let m = s.modulator.params;
    match s.modulator.kind {
        ModKind::Value => value(p, r, s, on, t),
        ModKind::Tremolo => tremolo(p, r, s, on, t),
        ModKind::Velocity => velocity(p, r, m, on),
        ModKind::Follower => super::modulator_pictures::follower(p, r, s, live, t),
        ModKind::Randomiser => super::modulator_pictures::randomiser(p, r, s, t),
        ModKind::MidiControllers => super::modulator_pictures::controllers(p, r, s, live),
    }
}

/// `cycles` cycles of `shape` across `r`, scaled by `amp`, and a dot where it is now.
fn wave(p: &Painter, r: Rect, shape: Wave, cycles: f32, amp: f32, col: Color32, now: Option<f32>) {
    let mid = r.center().y;
    let h = r.height() * 0.45 * amp;
    let n = 160;
    let pts = (0..=n)
        .map(|i| {
            let f = i as f32 / n as f32;
            pos2(r.left() + f * r.width(), mid - h * shape.at((f * cycles) as f64))
        })
        .collect();
    line(p, pts, 3.0, col);
    if let Some(ph) = now {
        let x = r.left() + (ph / cycles).fract() * r.width();
        p.circle_filled(pos2(x, mid - h * shape.at(ph as f64)), 5.0, TEXT);
    }
}

fn value(p: &Painter, r: Rect, s: &Sound, on: bool, t: f32) {
    let m = s.modulator.params;
    let o = options(&s.modulator);
    let cycles = 1.0 + (m[0] * 5.0).round();
    let amount = bipolar(m[1]);
    let mid = r.center().y;
    line(p, vec![pos2(r.left(), mid), pos2(r.right(), mid)], 1.0, KEY);
    let col = c(Hue::Green, on);
    wave(p, r.shrink2(egui::vec2(0.0, 4.0)), o.shape, cycles, amount, col, on.then_some(t * 0.5 * cycles));
    let speed = Rect::from_min_max(pos2(r.left(), r.top()), pos2(r.left() + r.width() * m[0], r.top() + 5.0));
    p.rect_filled(speed, 2.0, c(Hue::Blue, on));
}

fn tremolo(p: &Painter, r: Rect, s: &Sound, on: bool, t: f32) {
    let m = s.modulator.params;
    let o = options(&s.modulator);
    let cycles = 2.0 + (m[0] * 8.0).round();
    let fade = m[3];
    let vol = bipolar(m[2]);
    let pitch = bipolar(m[1]);
    let mid = r.center().y;
    let n = 200;
    let half = r.height() * 0.45;
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    let mut pitch_line = Vec::new();
    for i in 0..=n {
        let f = i as f32 / n as f32;
        let grow = if fade > 0.0 { (f / fade.max(0.05)).min(1.0) } else { 1.0 };
        let w = o.shape.at((f * cycles) as f64) * grow;
        let g = (1.0 + 0.5 * vol * w - 0.5 * vol.abs()).clamp(0.0, 1.0);
        let x = r.left() + f * r.width();
        upper.push(pos2(x, mid - half * g));
        lower.push(pos2(x, mid + half * g));
        let carrier = (f * 60.0 * TAU * (1.0 + 0.05 * pitch * w)).sin();
        pitch_line.push(pos2(x, mid - half * g * 0.8 * carrier));
    }
    line(p, pitch_line, 1.5, c(Hue::Green, on));
    line(p, upper, 3.0, c(Hue::Violet, on));
    line(p, lower, 3.0, c(Hue::Violet, on));
    if fade > 0.0 {
        let x = r.left() + r.width() * fade.max(0.05);
        line(p, vec![pos2(r.left(), r.bottom()), pos2(x, r.top())], 2.0, c(Hue::Orange, on));
    }
    let speed = Rect::from_min_max(pos2(r.left(), r.top()), pos2(r.left() + r.width() * m[0], r.top() + 5.0));
    p.rect_filled(speed, 2.0, c(Hue::Blue, on));
    if on {
        let x = r.left() + ((t * 0.25).fract()) * r.width();
        line(p, vec![pos2(x, r.top() + 8.0), pos2(x, r.bottom())], 1.0, TEXT.gamma_multiply(0.5));
    }
}

/// Level against key velocity (orange) and the target's move against velocity (blue).
fn velocity(p: &Painter, r: Rect, m: [f32; 4], on: bool) {
    let curve = m[1];
    let amount = bipolar(m[0]);
    line(p, vec![r.left_bottom(), r.right_bottom()], 1.0, KEY);
    line(p, vec![r.left_bottom(), r.left_top()], 1.0, KEY);
    let pts = |f: &dyn Fn(f32) -> f32| -> Vec<Pos2> {
        (0..=20)
            .map(|i| {
                let v = i as f32 / 20.0;
                pos2(r.left() + v * r.width(), r.bottom() - f(v).clamp(0.0, 1.0) * r.height())
            })
            .collect()
    };
    line(p, pts(&|v| (1.0 - curve) + curve * v), 3.0, c(Hue::Green, on));
    line(p, pts(&|v| 0.5 + 0.5 * amount * v), 3.0, c(Hue::Blue, on));
}
