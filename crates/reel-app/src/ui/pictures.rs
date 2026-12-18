//! The pictures on the screen, drawn from the sound's values. Each element takes the colour of
//! the encoder that changes it.

use super::paint::{DIM, KEY, TEXT, hue};
use crate::panel::{Hue, Light, Mode, View};
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use reel_dsp::{Kind, PhaseVoice, PlayMode, Topology};
use std::f32::consts::{PI, TAU};

fn at(r: Rect, x: f32, y: f32) -> Pos2 {
    pos2(r.left() + x * r.width(), r.top() + y * r.height())
}

pub(super) fn line(p: &Painter, pts: Vec<Pos2>, w: f32, c: Color32) {
    p.add(Shape::line(pts, Stroke::new(w, c)));
}

pub fn draw(p: &Painter, r: Rect, v: &View, unit: f32) {
    let s = &v.sound;
    let t = v.time as f32;
    if let Some(tv) = &v.tempo {
        return super::seq_pictures::tempo(p, r, tv, unit);
    }
    if let Some(sv) = &v.seq {
        return super::seq_pictures::draw(p, r, sv, unit);
    }
    if let Some(iv) = v
        .input
        .as_ref()
        .filter(|i| i.choices.is_some() || i.tuner.is_some() || v.picture_page == 0 && s.engine.takes_input())
    {
        return super::input_pictures::draw(p, r, iv, s.engine, &s.params, t, unit);
    }
    match (v.mode, v.picture_page) {
        (Mode::Tape, _) => match &v.tape {
            Some(t) => lanes(p, r, t),
            None => tape(p, r),
        },
        (Mode::Mixer, _) => {
            if let Some(mv) = &v.mixer {
                super::mix_pictures::draw(p, r, mv, unit, t)
            }
        }
        (_, 0) if v.wave.is_some() => {
            if let Some(w) = &v.wave {
                super::sample_pictures::draw(p, r, w, unit)
            }
        }
        (_, 0) => match s.engine {
            Kind::Fm => fm(p, r, &s.params, t),
            Kind::String => string(p, r, &s.params, t),
            Kind::Phase if super::paint::hardware() => phase(p, r, &s.params, t),
            Kind::Phase => studio_phase(p, r, &s.params, t),
            Kind::Dual => super::dual_pictures::draw(p, r, &s.params, &v.scope, unit),
            Kind::Stack => super::oscillator_pictures::stack(p, r, &s.params, t, unit),
            Kind::Shaper => super::oscillator_pictures::shaper(p, r, &s.params, t, unit),
            Kind::PulsePair => super::oscillator_pictures::pulse_pair(p, r, &s.params, t),
            Kind::Spectral => super::oscillator_pictures::spectral(p, r, &s.params, t),
            Kind::Bits => super::oscillator_pictures::bits(p, r, &s.params, v.machine, t),
            Kind::Layers => {
                let shifted = v.shift != Light::Off;
                super::layered_pictures::layers(p, r, &s.params, &s.engine_shifted, shifted, t, unit)
            }
            Kind::Noisy => super::layered_pictures::noisy(p, r, &s.params, t),
            Kind::TwoTone => {
                let key = v.key.clone().unwrap_or_default();
                super::tone_pictures::draw(p, r, &s.tones, &key, v.shift != Light::Off, unit)
            }
            Kind::Sampler | Kind::Drums | Kind::InputProcessor | Kind::Vocoder => {}
        },
        (_, 1) if v.shift != Light::Off => {
            // The drum sampler has no glide or bend to show.
            let used = if s.engine == Kind::Drums { 0.0 } else { 1.0 };
            play(p, r, s.play.mode, used * s.play.portamento, used * s.play.bend_range, s.play.volume)
        }
        (_, 1) if v.shaping => super::hit_pictures::draw(p, r, &s.params),
        (_, 1) => envelope(p, r, v),
        (_, 2) => super::module_pictures::effect(p, r, s, t),
        _ => super::module_pictures::modulator(p, r, s, &v.modulator, t),
    }
}

/// Operator places, modulation edges, carriers and whether the top operator feeds back.
type Routing = ([(f32, f32); 4], &'static [(usize, usize)], &'static [usize], bool);

fn fm(p: &Painter, r: Rect, params: &[f32; 4], t: f32) {
    let r = r.shrink(6.0);
    let topo = Topology::from_param(params[2]);
    let (pos, edges, carriers, feedback): Routing = match topo {
        Topology::Pair => ([(0.3, 0.72), (0.3, 0.28), (0.7, 0.72), (0.7, 0.28)], &[(1, 0), (3, 2)], &[0, 2], false),
        Topology::Stack => ([(0.5, 0.82), (0.5, 0.58), (0.5, 0.34), (0.5, 0.1)], &[(3, 2), (2, 1), (1, 0)], &[0], true),
        Topology::Branch => {
            ([(0.5, 0.74), (0.25, 0.26), (0.5, 0.26), (0.75, 0.26)], &[(1, 0), (2, 0), (3, 0)], &[0], false)
        }
        Topology::Parallel => ([(0.2, 0.45), (0.4, 0.45), (0.6, 0.45), (0.8, 0.45)], &[], &[0, 1, 2, 3], true),
    };
    let ratio = crate::panel::fm_ratio(params[1]) as f32;
    let rad = (r.height() * 0.1).min(r.width() * 0.07).max(4.0);
    let amount = params[0];
    let out_y = r.bottom();
    for &c in carriers {
        let a = at(r, pos[c].0, pos[c].1);
        line(p, vec![a, pos2(a.x, out_y)], 2.0, hue(Hue::Violet));
    }
    line(
        p,
        vec![pos2(r.left() + r.width() * 0.1, out_y), pos2(r.right() - r.width() * 0.1, out_y)],
        3.0,
        hue(Hue::Violet),
    );
    for &(from, to) in edges {
        let (a, b) = (at(r, pos[from].0, pos[from].1), at(r, pos[to].0, pos[to].1));
        line(p, vec![a, b], 1.0 + 5.0 * amount, hue(Hue::Blue).gamma_multiply(0.4 + 0.6 * amount));
    }
    if feedback {
        let c = at(r, pos[3].0, pos[3].1);
        p.circle_stroke(c + vec2(rad * 0.9, -rad * 0.9), rad * 0.7, Stroke::new(1.0 + 3.0 * amount, hue(Hue::Blue)));
    }
    for (i, &(x, y)) in pos.iter().enumerate() {
        let c = at(r, x, y);
        let carrier = carriers.contains(&i);
        let pulse = if carrier { 1.0 } else { 1.0 + 0.12 * (t * TAU * 0.5 * ratio.min(9.0)).sin() };
        let detune = params[3] * rad * 0.5 * (i as f32 - 1.5);
        if params[3] > 0.02 {
            p.circle_stroke(c + vec2(detune, 0.0), rad * pulse, Stroke::new(1.5, hue(Hue::Orange)));
        }
        let fill = if carrier { hue(Hue::Violet) } else { hue(Hue::Green) };
        p.circle_filled(c, rad * pulse, fill);
        let dots = if carrier { 1 } else { (ratio.round() as usize).clamp(1, 9) };
        for k in 0..dots {
            let a = TAU * k as f32 / dots as f32 + t;
            p.circle_filled(c + vec2(a.cos(), a.sin()) * rad * 0.55, (rad * 0.12).max(1.5), TEXT);
        }
    }
}

fn string(p: &Painter, r: Rect, params: &[f32; 4], t: f32) {
    let r = r.shrink(8.0);
    let (x0, x1, mid) = (r.left() + r.width() * 0.06, r.right() - r.width() * 0.06, r.center().y);
    for x in [x0, x1] {
        p.rect_filled(Rect::from_center_size(pos2(x, mid), vec2(6.0, r.height() * 0.7)), 2.0, KEY);
    }
    let tension = params[0];
    let speed = 2.0 + 10.0 * tension;
    let decay = 0.4 + 3.0 * params[1];
    let life = (-(t % 3.0) / decay).exp();
    let amp = r.height() * 0.32 * life;
    let shape = |x: f32, phase: f32| -> f32 {
        let fund = (PI * x).sin() * phase.cos();
        let partial = 0.3 * (1.0 - tension) * (3.0 * PI * x).sin() * (3.0 * phase).cos();
        fund + partial
    };
    let curve = |phase: f32| -> Vec<Pos2> {
        (0..=64)
            .map(|i| {
                let x = i as f32 / 64.0;
                pos2(x0 + x * (x1 - x0), mid - amp * shape(x, phase))
            })
            .collect()
    };
    if params[2] > 0.05 {
        line(p, curve(t * speed * (1.0 + 0.15 * params[2]) + 0.6), 2.0, hue(Hue::Violet));
    }
    line(p, curve(t * speed), 2.5 + 2.0 * tension, hue(Hue::Blue));
    let decay_w = (x1 - x0) * (0.15 + 0.85 * params[1]);
    line(p, vec![pos2(x0, r.bottom()), pos2(x0 + decay_w, r.bottom())], 3.0, hue(Hue::Green));
    let pluck = pos2(x0 + (x1 - x0) * 0.18, r.top() + 6.0);
    let kind = (params[3].clamp(0.0, 1.0) * 3.999) as usize;
    let size = 7.0;
    match kind {
        0 | 1 => {
            let n = if kind == 0 { 7 } else { 4 };
            let pts: Vec<Pos2> =
                (0..n).map(|i| pluck + vec2(i as f32 * 4.0, if i % 2 == 0 { -size } else { size } * 0.6)).collect();
            line(p, pts, 2.0, hue(Hue::Orange));
        }
        2 => line(
            p,
            vec![pluck + vec2(0.0, size), pluck + vec2(20.0, -size), pluck + vec2(20.0, size)],
            2.0,
            hue(Hue::Orange),
        ),
        _ => line(
            p,
            (0..=16).map(|i| pluck + vec2(i as f32 * 1.4, -size * (i as f32 / 16.0 * TAU).sin())).collect(),
            2.0,
            hue(Hue::Orange),
        ),
    }
}

/// The phase engine as two panels: PHASE, the bent wave over one cycle with the knee the
/// amount moves; FILTER, the levels of the wave's first harmonics, where a note starts (dashed)
/// and where the filter closes them to (solid), with a dot at the tilt's resonance.
fn phase(p: &Painter, r: Rect, params: &[f32; 4], t: f32) {
    let r = r.shrink(6.0);
    let gap = r.width() * 0.04;
    let half = (r.width() - gap) / 2.0;
    let left = Rect::from_min_size(r.min, vec2(half, r.height()));
    let right = Rect::from_min_size(pos2(r.left() + half + gap, r.top()), vec2(half, r.height()));
    phase_wave(p, left, params, t);
    phase_filter(p, right, params, t);
}

/// A panel's frame: its name at the top, an axis along the bottom and up the left with arrow
/// heads, and the name of what the orange or ochre encoder sets under it; returns the plot area.
fn panel(p: &Painter, r: Rect, title: &str, under: &str, under_col: Color32) -> Rect {
    let font = egui::FontId::proportional((r.height() * 0.11).clamp(7.0, 12.0));
    let h = font.size * 1.3;
    p.text(r.left_top(), egui::Align2::LEFT_TOP, title, font.clone(), DIM);
    p.text(pos2(r.center().x, r.bottom()), egui::Align2::CENTER_BOTTOM, under, font, under_col);
    let plot = Rect::from_min_max(pos2(r.left() + 4.0, r.top() + h), pos2(r.right(), r.bottom() - h));
    let axis = Stroke::new(1.0, DIM);
    let (o, x_end, y_end) = (plot.left_bottom(), plot.right_bottom(), plot.left_top());
    p.line_segment([o, x_end], axis);
    p.line_segment([o, y_end], axis);
    let a = 3.0;
    p.add(Shape::line(vec![x_end + vec2(-a, -a), x_end, x_end + vec2(-a, a)], axis));
    p.add(Shape::line(vec![y_end + vec2(-a, a), y_end, y_end + vec2(a, a)], axis));
    plot.shrink2(vec2(4.0, 2.0))
}

pub(super) fn dashed(p: &Painter, pts: &[Pos2], w: f32, c: Color32) {
    p.extend(Shape::dashed_line(pts, Stroke::new(w, c), 4.0, 3.0));
}

fn phase_wave(p: &Painter, r: Rect, params: &[f32; 4], t: f32) {
    let r = panel(p, r, "PHASE", "DIST", hue(Hue::Green));
    let mid = r.center().y;
    let amt = PhaseVoice::effective_amount(params, (t % 2.0) as f64);
    let y = |v: f64| mid - v as f32 * r.height() * 0.45;
    let x = |f: f64| r.left() + f as f32 * r.width();
    let sine: Vec<Pos2> =
        (0..=60).map(|i| i as f64 / 60.0).map(|f| pos2(x(f), y((std::f64::consts::TAU * f).cos()))).collect();
    line(p, sine, 1.0, hue(Hue::Violet).gamma_multiply(0.4));
    for level in [1.0, -1.0] {
        dashed(p, &[pos2(r.left(), y(level)), pos2(r.right(), y(level))], 1.0, DIM.gamma_multiply(0.7));
    }
    let d = PhaseVoice::knee(amt);
    dashed(p, &[pos2(x(d), r.top()), pos2(x(d), r.bottom())], 1.0, hue(Hue::Green).gamma_multiply(0.8));
    let pts: Vec<Pos2> =
        (0..=160).map(|i| i as f64 / 160.0).map(|f| pos2(x(f), y(PhaseVoice::wave_at(params, amt, f)))).collect();
    line(p, pts, 2.0, hue(Hue::Blue));
    p.circle_filled(pos2(x(d), y(PhaseVoice::wave_at(params, amt, d))), 3.5, hue(Hue::Green));
}

/// Harmonics shown in the filter panel.
const HARMONICS: usize = 16;
/// The filter panel's floor, in dB below a full-scale harmonic.
const FLOOR_DB: f64 = 40.0;

/// How loud each of the first harmonics of the phase wave is with distortion `amt`, 0 (the
/// floor) to 1 (full scale): a Fourier sum over one cycle of the engine's own wave.
fn phase_harmonics(params: &[f32; 4], amt: f64) -> [f32; HARMONICS] {
    const N: usize = 512;
    let wave: Vec<f64> = (0..N).map(|k| PhaseVoice::wave_at(params, amt, k as f64 / N as f64)).collect();
    std::array::from_fn(|i| {
        let h = (i + 1) as f64;
        let (mut re, mut im) = (0.0, 0.0);
        for (k, v) in wave.iter().enumerate() {
            let a = std::f64::consts::TAU * h * k as f64 / N as f64;
            re += v * a.cos();
            im -= v * a.sin();
        }
        let mag = 2.0 * (re * re + im * im).sqrt() / N as f64;
        let db = 20.0 * mag.max(1e-9).log10();
        ((db + FLOOR_DB) / FLOOR_DB).clamp(0.0, 1.0) as f32
    })
}

fn phase_filter(p: &Painter, r: Rect, params: &[f32; 4], _t: f32) {
    let r = panel(p, r, "FILTER", "TILT", hue(Hue::Orange));
    let x = |h: f32| r.left() + (h - 1.0) / (HARMONICS as f32 - 1.0) * r.width();
    let y = |v: f32| r.bottom() - v * r.height();
    let curve = |levels: [f32; HARMONICS]| -> Vec<Pos2> {
        levels.iter().enumerate().map(|(i, v)| pos2(x((i + 1) as f32), y(*v))).collect()
    };
    let open = PhaseVoice::effective_amount(params, 0.0);
    let closed = PhaseVoice::effective_amount(params, f64::INFINITY);
    dashed(p, &curve(phase_harmonics(params, open)), 1.0, DIM);
    let settled = phase_harmonics(params, closed);
    line(p, curve(settled), 2.0, hue(Hue::Violet));
    let tilt = params[3].clamp(0.0, 1.0);
    if tilt > 0.02 {
        let at = ((1.0 + 12.0 * closed).round() as usize).clamp(1, HARMONICS);
        p.circle_filled(pos2(x(at as f32), y(settled[at - 1])), 3.0 + 2.0 * tilt, hue(Hue::Orange));
    }
}

/// The studio look's phase picture: the bent wave over a sine in one plot.
fn studio_phase(p: &Painter, r: Rect, params: &[f32; 4], t: f32) {
    let r = r.shrink(8.0);
    let mid = r.center().y;
    let since = (t % 2.0) as f64;
    let amt = (params[1] as f64 * (1.0 - params[2] as f64 * (1.0 - (-since / 0.35).exp()))) as f32;
    let d = 0.5 - 0.49 * amt;
    let one = |f: f32| if f < d { 0.5 * f / d } else { 0.5 + 0.5 * (f - d) / (1.0 - d) };
    let two = |f: f32| {
        let h = d.min(0.5);
        if f < 0.5 {
            if f < h { 0.5 * f / h } else { 0.5 }
        } else if f - 0.5 < h {
            0.5 + 0.5 * (f - 0.5) / h
        } else {
            1.0
        }
    };
    let (shape, tilt) = (params[0], params[3]);
    let wave = |x: f32| {
        let f = (x * 2.0).fract();
        let w = (1.0 - shape) * (TAU * one(f)).cos() + shape * (TAU * two(f)).cos();
        let res = (PI * f).sin() * (TAU * (1.0 + 12.0 * amt) * f).cos();
        (1.0 - tilt) * w + tilt * res
    };
    let sine: Vec<Pos2> = (0..=80)
        .map(|i| {
            let x = i as f32 / 80.0;
            pos2(r.left() + x * r.width(), mid - (TAU * x * 2.0).cos() * r.height() * 0.4)
        })
        .collect();
    let pts: Vec<Pos2> = (0..=240)
        .map(|i| i as f32 / 240.0)
        .map(|x| pos2(r.left() + x * r.width(), mid - wave(x) * r.height() * 0.4))
        .collect();
    line(p, sine, 1.0, hue(Hue::Violet).gamma_multiply(0.5));
    line(p, pts, 2.5, hue(Hue::Green));
    for c in 0..2 {
        let x = r.left() + (c as f32 + d) / 2.0 * r.width();
        p.circle_filled(pos2(x, mid), 4.0, hue(Hue::Blue));
    }
    let tilt_h = tilt * r.height() * 0.2;
    line(p, vec![pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom() - tilt_h)], 2.0, hue(Hue::Orange));
}

fn envelope(p: &Painter, r: Rect, v: &View) {
    let r = r.shrink(8.0);
    let pos: Vec<f32> = v.encoders.iter().map(|e| e.position).collect();
    let w = r.width() / 4.0;
    let (a, d, s, rel) = (w * (0.1 + 0.9 * pos[0]), w * (0.1 + 0.9 * pos[1]), pos[2], w * (0.1 + 0.9 * pos[3]));
    let (bottom, top) = (r.bottom(), r.top() + 4.0);
    let y = |level: f32| bottom - level * (bottom - top);
    let p0 = pos2(r.left(), bottom);
    let p1 = pos2(p0.x + a, top);
    let p2 = pos2(p1.x + d, y(s));
    let p3 = pos2(r.right() - rel, y(s));
    let p4 = pos2(r.right(), bottom);
    line(p, vec![p0, p1], 3.0, hue(Hue::Blue));
    line(p, vec![p1, p2], 3.0, hue(Hue::Green));
    line(p, vec![p2, p3], 3.0, hue(Hue::Violet));
    line(p, vec![p3, p4], 3.0, hue(Hue::Orange));
    for c in [p1, p2, p3] {
        p.circle_filled(c, 4.0, TEXT);
    }
}

fn play(p: &Painter, r: Rect, mode: PlayMode, glide: f32, bend: f32, volume: f32) {
    let r = r.shrink(10.0);
    let voices = match mode {
        PlayMode::Poly | PlayMode::Unison => 8,
        _ => 1,
    };
    let rad = (r.height() * 0.08).min(r.width() / 24.0);
    for i in 0..voices {
        let x = if mode == PlayMode::Unison {
            r.left() + r.width() * 0.3 + i as f32 * rad * 0.5
        } else {
            r.left() + r.width() * (0.08 + 0.07 * i as f32)
        };
        p.circle_filled(pos2(x, r.top() + rad * 2.0), rad, hue(Hue::Blue));
    }
    let gx = r.width() * 0.4 * (glide / 2.0).clamp(0.0, 1.0);
    let base = r.top() + r.height() * 0.6;
    line(
        p,
        vec![
            pos2(r.left(), base),
            pos2(r.left() + r.width() * 0.2, base),
            pos2(r.left() + r.width() * 0.2 + gx, base - r.height() * 0.25),
        ],
        3.0,
        hue(Hue::Green),
    );
    let bx = r.left() + r.width() * 0.72;
    let bh = r.height() * 0.4 * (bend / 24.0).clamp(0.0, 1.0);
    line(p, vec![pos2(bx, base), pos2(bx, base - bh)], 4.0, hue(Hue::Violet));
    let vol = Rect::from_min_max(
        pos2(r.right() - 14.0, r.bottom() - r.height() * 0.8 * volume.clamp(0.0, 1.0)),
        pos2(r.right(), r.bottom()),
    );
    p.rect_filled(vol, 2.0, hue(Hue::Orange));
}

/// Two reels that turn with the tape, the full one shrinking as it plays onto the other, the
/// tape between them with the loop's in and out, and the head.
pub fn reels(p: &Painter, r: Rect, t: &crate::panel::tape::TapeView, _time: f32) {
    if r.height() < 12.0 {
        return;
    }
    let ruler_h = (r.height() * 0.16).clamp(6.0, 16.0);
    let body = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - ruler_h));
    let rad = (body.height() * 0.48).min(r.width() * 0.16);
    let (a, b) =
        (pos2(r.left() + r.width() * 0.26, body.center().y), pos2(r.left() + r.width() * 0.74, body.center().y));
    let turn = -t.seconds * 1.3;
    let disc = rad * 0.5;
    let hub = rad * 0.16;
    for (c, full) in [(a, 1.0 - t.wound), (b, t.wound)] {
        p.circle_stroke(c, rad, Stroke::new(1.5, hue(Hue::Orange).gamma_multiply(0.8)));
        let pack = disc + (rad * 0.9 - disc) * full.clamp(0.0, 1.0);
        p.circle_filled(c, pack, hue(Hue::Blue).gamma_multiply(0.55));
        p.circle_filled(c, disc, hue(Hue::Orange));
        p.circle_filled(c, hub, SCREEN_INK);
        let mark = c + vec2(turn.cos(), turn.sin()) * (disc + hub) * 0.5;
        p.circle_filled(mark, (hub * 0.35).max(1.0), SCREEN_INK);
    }
    transport(p, pos2(r.center().x, body.center().y), rad * 0.22, t);
    let y = r.bottom() - ruler_h * 0.5;
    let (x0, x1) = (a.x - rad, b.x + rad);
    let x = |f: f32| x0 + f.clamp(0.0, 1.0) * (x1 - x0);
    if let Some((i, o, on)) = t.loop_span {
        let band = Rect::from_min_max(pos2(x(i.min(o)), y - ruler_h * 0.3), pos2(x(i.max(o)), y + ruler_h * 0.3));
        let c = if on { hue(Hue::Green) } else { DIM };
        p.rect_filled(band, 0.0, c.gamma_multiply(0.45));
        for f in [i, o] {
            p.circle_stroke(pos2(x(f), y), ruler_h * 0.3, Stroke::new(1.5, c));
        }
    }
    line(p, vec![pos2(x0, y), pos2(x1, y)], 1.0, DIM);
    for k in 0..=TICKS {
        let tx = x(k as f32 / TICKS as f32);
        let h = if k % 4 == 0 { ruler_h * 0.45 } else { ruler_h * 0.25 };
        line(p, vec![pos2(tx, y - h), pos2(tx, y + h)], 1.0, DIM);
    }
    if (0.0..=1.0).contains(&t.head) {
        let hx = x(t.head);
        line(p, vec![pos2(hx, y - ruler_h * 0.5), pos2(hx, y + ruler_h * 0.5)], 2.0, TEXT);
    }
}

/// Ticks along the ruler under the reels, a longer one every fourth.
const TICKS: usize = 16;

/// Between the reels: a dot while recording, a play arrow (turned while in reverse) while the
/// tape runs, two bars while it stands.
fn transport(p: &Painter, c: Pos2, s: f32, t: &crate::panel::tape::TapeView) {
    let s = s.max(3.0);
    if t.recording.is_some() {
        p.circle_filled(c, s, super::banner::REC_RED);
    } else if t.rolling {
        let d = if t.reverse { -1.0 } else { 1.0 };
        let pts = vec![c + vec2(-s * d, -s), c + vec2(s * d, 0.0), c + vec2(-s * d, s)];
        p.add(Shape::convex_polygon(pts, TEXT, Stroke::NONE));
    } else {
        for dx in [-0.45, 0.45] {
            p.rect_filled(Rect::from_center_size(c + vec2(dx * s, 0.0), vec2(s * 0.5, s * 2.0)), 0.0, TEXT);
        }
    }
}

const SCREEN_INK: Color32 = Color32::from_rgb(12, 12, 14);

fn tape(p: &Painter, r: Rect) {
    let r = r.shrink(10.0);
    let rad = (r.height() * 0.28).min(r.width() * 0.15);
    for x in [0.25, 0.75] {
        let c = at(r, x, 0.35);
        p.circle_stroke(c, rad, Stroke::new(3.0, DIM));
        p.circle_filled(c, rad * 0.25, DIM);
    }
    for i in 0..4 {
        let y = r.top() + r.height() * (0.75 + 0.06 * i as f32);
        line(p, vec![pos2(r.left(), y), pos2(r.right(), y)], 2.0, hue(Hue::ALL[i]).gamma_multiply(0.35));
    }
}

pub fn lanes(p: &Painter, r: Rect, t: &crate::panel::tape::TapeView) {
    let lane_h = r.height() / 4.0;
    let x = |f: f32| r.left() + f.clamp(0.0, 1.0) * r.width();
    for b in &t.bars {
        p.line_segment([pos2(x(*b), r.top()), pos2(x(*b), r.bottom())], Stroke::new(1.0, DIM.gamma_multiply(0.6)));
    }
    if let Some((a, b, on)) = t.loop_span {
        let band = Rect::from_min_max(pos2(x(a), r.top()), pos2(x(b), r.bottom()));
        let c = if on { hue(Hue::Green).gamma_multiply(0.25) } else { KEY.gamma_multiply(0.5) };
        p.rect_filled(band, 0.0, c);
    }
    for k in 0..4 {
        let lane = Rect::from_min_size(pos2(r.left(), r.top() + k as f32 * lane_h), vec2(r.width(), lane_h));
        let colour = hue(Hue::ALL[k]);
        let edge = if t.recording == Some(k) {
            Color32::from_rgb(236, 98, 84)
        } else if t.armed == Some(k) {
            Color32::from_rgb(242, 196, 64)
        } else if t.selected == k {
            TEXT
        } else {
            KEY
        };
        p.rect_stroke(
            lane.shrink(1.0),
            3.0,
            Stroke::new(if t.selected == k { 2.0 } else { 1.0 }, edge),
            egui::StrokeKind::Inside,
        );
        for (a, b, under) in &t.lanes[k] {
            let take =
                Rect::from_min_max(pos2(x(*a), lane.top() + 4.0), pos2(x(*b).max(x(*a) + 2.0), lane.bottom() - 4.0));
            p.rect_filled(take, 2.0, colour.gamma_multiply(if *under { 1.0 } else { 0.55 }));
            if *under {
                p.rect_stroke(take, 2.0, Stroke::new(1.5, TEXT), egui::StrokeKind::Inside);
            }
        }
        if let Some((_, a, b)) = t.growing.filter(|g| g.0 == k) {
            let take =
                Rect::from_min_max(pos2(x(a), lane.top() + 3.0), pos2(x(b).max(x(a) + 3.0), lane.bottom() - 3.0));
            p.rect_filled(take, 2.0, super::banner::REC_RED);
        }
    }
    if (0.0..=1.0).contains(&t.head) {
        let h = x(t.head).clamp(r.left() + 2.0, r.right() - 2.0);
        line(p, vec![pos2(h, r.top()), pos2(h, r.bottom())], 2.0, TEXT);
    }
}
