//! The screens of the two-layer and noisy-saw engines, drawn with the engines' own functions so
//! that each shows what is heard.

use super::oscillator_pictures::{curve, filter, split_left, wave_and_filter};
use super::paint::{DIM, MIN_SIZE, TEXT, hue};
use super::pictures::{dashed, line};
use crate::panel::Hue;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};
use reel_dsp::layers::{Contour, MAX_INDEX, cross_index, layer_shape, layer_wave, second_cents};
use reel_dsp::noisy::{MAX_DETUNE, SAWS, beat_level, hum, notches, saw_cents};

type Params = [f32; 4];

/// Seconds of a held note that the envelopes are drawn over.
const SPAN: f64 = 2.0;
/// The share of the height the layer being turned takes; the other is drawn small.
const LARGE: f32 = 0.72;
/// Cycles of the first layer drawn across its strip.
const CYCLES: f64 = 4.0;

/// One layer as drawn: its wave, its envelope, its share of the sound and its pitch ratio.
struct Strip {
    wave: usize,
    contour: Contour,
    share: f32,
    ratio: f64,
    /// Cross modulation, in radians of swing from the other layer.
    index: f64,
}

/// The two layers as strips, each wave inside its envelope, faded by the slider between them;
/// the filter beside or under them. What the encoders turn now is in their colours: the first
/// layer, or with SHIFT the second and the filter; the other layer is small and dim.
pub(super) fn layers(p: &Painter, r: Rect, params: &Params, shifted: &Params, shift: bool, t: f32, unit: f32) {
    let (strips, response) = wave_and_filter(r.shrink(6.0));
    let (slider, strips) = split_left(strips, (unit * 1.6 / strips.width()).min(0.15), 4.0);
    let fade = params[0].clamp(0.0, 1.0);
    let ratio = 2f64.powf(second_cents(shifted[0]) / 1200.0);
    let index = cross_index(params[3]);
    let one =
        Strip { wave: layer_wave(params[1]), contour: Contour::of(params[2]), share: 1.0 - fade, ratio: 1.0, index };
    let two = Strip { wave: layer_wave(shifted[1]), contour: Contour::of(shifted[2]), share: fade, ratio, index: 0.0 };
    let gap = (strips.height() * 0.14).clamp(6.0, 22.0);
    let foot = 5.0;
    let share = if shift { 1.0 - LARGE } else { LARGE };
    let h = (strips.height() - gap - foot) * share;
    let top = Rect::from_min_size(strips.min, vec2(strips.width(), h));
    let low = Rect::from_min_max(pos2(strips.left(), top.bottom() + gap), strips.max - vec2(0.0, foot));
    strip(p, top, &one, &two, !shift, t, unit, "1");
    strip(p, low, &two, &two, shift, t, unit, "2");
    crossfader(p, slider, fade, if shift { DIM } else { hue(Hue::Blue) });
    cross_link(p, Rect::from_min_max(top.left_bottom(), low.right_top()), index, MAX_INDEX, t, !shift);
    pitch_mark(p, low, second_cents(shifted[0]), if shift { hue(Hue::Blue) } else { DIM });
    filter(p, response, shifted[3], if shift { hue(Hue::Orange) } else { DIM });
}

/// One layer: its envelope's outline over two seconds with the place a note struck every so
/// often has reached, and its wave inside it, swung by the other layer.
#[allow(clippy::too_many_arguments)]
fn strip(p: &Painter, r: Rect, s: &Strip, other: &Strip, lit: bool, t: f32, unit: f32, name: &str) {
    let col = |h: Hue| if lit { hue(h) } else { DIM };
    p.rect_stroke(r, 2.0, Stroke::new(1.0, DIM.gamma_multiply(0.4)), StrokeKind::Inside);
    let r = r.shrink(2.0);
    let level = |x: f64| s.contour.level(x * SPAN);
    let wave = |x: f64| {
        let ph = x * CYCLES;
        let swing = if s.index > 0.0 { s.index * swing(other, ph) * other.contour.level(x * SPAN) } else { 0.0 };
        level(x) * layer_shape(s.wave, (ph * s.ratio + swing).rem_euclid(1.0), 0.0)
    };
    line(p, curve(r, 700, wave), 1.0 + s.share, col(Hue::Green));
    for side in [1.0, -1.0] {
        line(p, curve(r, 80, |x| side * level(x)), if lit { 2.0 } else { 1.0 }, col(Hue::Violet));
    }
    let x = (t as f64 / SPAN).fract();
    let at = pos2(r.left() + x as f32 * r.width(), r.center().y - 0.5 * r.height() * level(x) as f32);
    if !lit {
        return;
    }
    p.circle_filled(at, 3.0, col(Hue::Violet));
    let font = FontId::proportional((unit * 0.8).clamp(MIN_SIZE, 13.0));
    let tag = r.right_top() + vec2(-3.0, 1.0);
    let plate = p.text(tag, Align2::RIGHT_TOP, name, font.clone(), TEXT).expand(1.0);
    p.rect_filled(plate, 2.0, super::paint::SCREEN);
    p.text(tag, Align2::RIGHT_TOP, name, font, TEXT);
}

/// How far the second layer has swung the first one's phase, in cycles, `ph` of the first's
/// cycles in: the running sum of its wave, for one radian of cross modulation.
fn swing(other: &Strip, ph: f64) -> f64 {
    const STEPS: usize = 24;
    let u = (ph * other.ratio).fract();
    let step = u / STEPS as f64;
    (0..STEPS).map(|i| layer_shape(other.wave, (i as f64 + 0.5) * step, 0.0) * step).sum()
}

/// The fade between the layers: up for the first, down for the second.
fn crossfader(p: &Painter, r: Rect, fade: f32, col: Color32) {
    let x = r.center().x;
    line(p, vec![pos2(x, r.top()), pos2(x, r.bottom())], 2.0, DIM.gamma_multiply(0.6));
    let y = r.top() + 5.0 + fade * (r.height() - 10.0);
    let knob = Rect::from_center_size(pos2(x, y), vec2(r.width().min(14.0), 8.0));
    p.rect_filled(knob, 2.0, col);
}

/// The second layer reaching up into the first: a wave as tall as the cross modulation.
pub(super) fn cross_link(p: &Painter, r: Rect, index: f64, most: f64, t: f32, lit: bool) {
    let col = if lit { hue(Hue::Orange) } else { DIM };
    let amount = index / most;
    let r = r.shrink2(vec2(4.0, 2.0));
    let turn = |x: f64| amount * (std::f64::consts::TAU * (8.0 * x - 0.5 * t as f64)).sin();
    let faint = if amount > 0.0 { 1.0 } else { 0.4 };
    line(p, curve(r, 160, turn), 2.0, col.gamma_multiply(faint));
}

/// Where the second layer's pitch stands, two octaves either side of the first's, along the
/// foot of its strip. The middle fifth is the fine range.
fn pitch_mark(p: &Painter, r: Rect, cents: f64, col: Color32) {
    let y = r.bottom() + 3.0;
    let x = |c: f64| {
        let far = (c.abs() / 2400.0).sqrt() * c.signum();
        r.center().x + 0.5 * r.width() * far as f32
    };
    line(p, vec![pos2(r.left(), y), pos2(r.right(), y)], 1.0, DIM.gamma_multiply(0.6));
    for octave in -2..=2 {
        let at = x(octave as f64 * 1200.0);
        line(p, vec![pos2(at, y - 3.0), pos2(at, y + 2.0)], 1.0, DIM);
    }
    line(p, vec![pos2(x(0.0), y), pos2(x(cents), y)], 2.0, col);
    p.circle_filled(pos2(x(cents), y), 4.0, col);
}

/// The four saws apart in pitch, their level beaten every second cycle, over the hum and hiss
/// of the ground, with the filter's two notches.
pub(super) fn noisy(p: &Painter, r: Rect, params: &Params, t: f32) {
    let (waves, response) = wave_and_filter(r.shrink(6.0));
    let (saws, ground) = waves.split_top_bottom_at_fraction(0.68);
    beaten_saws(p, saws.shrink2(vec2(0.0, 2.0)), params, t);
    ground_line(p, ground.shrink2(vec2(0.0, 2.0)), params[1], t);
    notch_response(p, response, params[2]);
}

fn beaten_saws(p: &Painter, r: Rect, params: &Params, t: f32) {
    let drift = |k: usize| saw_cents(k, params[3]) / (MAX_DETUNE / 2.0);
    let detuned = params[3] > 0.0;
    for k in 0..SAWS {
        let lead = 0.16 * drift(k) * (1.0 + 0.25 * (0.8 * t as f64).sin());
        let saw = |x: f64| beat_level(params[0], x * 2.0) * (2.0 * (x * 4.0 + lead).rem_euclid(1.0) - 1.0);
        let col = if detuned { hue(Hue::Orange) } else { TEXT };
        line(p, curve(r, 600, saw), 1.5, col);
    }
    for side in [1.0, -1.0] {
        line(p, curve(r, 160, |x| side * beat_level(params[0], x * 2.0)), 2.0, hue(Hue::Blue));
    }
}

/// The ground: a flat line when quiet, the hum roughened by hiss as it comes up.
fn ground_line(p: &Painter, r: Rect, v: f32, t: f32) {
    let v = v.clamp(0.0, 1.0) as f64;
    let pass = (t * 12.0) as u64;
    let hiss = |i: u64| {
        let mut z = (pass << 32) ^ i.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z >> 40) as f64 / (1u64 << 23) as f64 - 1.0
    };
    let y = |x: f64| v * (0.6 * hum((x * 3.0).fract()) + 0.4 * hiss((x * 240.0) as u64));
    line(p, curve(r, 240, y), 1.5, hue(Hue::Green));
}

/// What the notch filter lets through, over eight octaves from the note up.
fn notch_response(p: &Painter, r: Rect, v: f32) {
    const OCTAVES: f64 = 8.0;
    line(p, vec![r.left_bottom(), r.right_bottom()], 1.0, DIM.gamma_multiply(0.5));
    let x = |h: f64| r.left() + r.width() * (h.log2() / OCTAVES).clamp(0.0, 1.0) as f32;
    let found = notches(v);
    let gain = |h: f64| {
        let Some(([low, high], deep)) = found else { return 1.0 };
        let turn = 4.0 * (h / (low * high).sqrt()).atan();
        let wet = 0.5 * deep;
        (1.0 - 2.0 * wet * (1.0 - wet) * (1.0 - (2.0 * turn).cos())).max(0.0).sqrt()
    };
    let y = |g: f64| r.bottom() - r.height() * (0.9 * g) as f32;
    let pts: Vec<Pos2> =
        (0..=240).map(|i| 2f64.powf(OCTAVES * i as f64 / 240.0)).map(|h| pos2(x(h), y(gain(h)))).collect();
    line(p, pts, 2.0, hue(Hue::Violet));
    for h in found.map(|f| f.0).into_iter().flatten().filter(|h| h.log2() < OCTAVES) {
        dashed(p, &[pos2(x(h), r.top()), pos2(x(h), r.bottom())], 1.0, hue(Hue::Violet).gamma_multiply(0.6));
    }
}
