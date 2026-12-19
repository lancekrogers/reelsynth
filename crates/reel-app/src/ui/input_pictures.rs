//! The screens of the engines that work on the sound input: the input processor, the tuner, the
//! channel vocoder, and the list the input is chosen from.

use super::oscillator_pictures::{curve, split_left};
use super::paint::{DIM, KEY, MIN_SIZE, TEXT, WARN, hue};
use super::pictures::{dashed, line};
use crate::panel::intake::InputView;
use crate::panel::{Hue, note_name};
use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, pos2, vec2};
use reel_dsp::Kind;
use reel_dsp::input_proc::{REFERENCE_DB, driven, makeup_db, reduction_db, tilt_db, volume_gain};
use reel_dsp::tuner::Pitch;
use reel_dsp::vocoder::{band_count, band_hz, carrier, formant_semitones};

type Params = [f32; 4];

fn small(unit: f32) -> f32 {
    (unit * 0.8).clamp(MIN_SIZE, 14.0)
}

/// One line of text, cut short with an ellipsis where it does not fit.
fn words(p: &Painter, r: Rect, text: &str, size: f32, col: Color32, align: Align2) {
    let format = TextFormat { font_id: FontId::proportional(size), color: col, ..Default::default() };
    let mut job = LayoutJob::single_section(text.into(), format);
    job.wrap.max_width = r.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let g = p.layout_job(job);
    p.galley(align.align_size_within_rect(g.size(), r).min, g, col);
}

fn bar(p: &Painter, r: Rect, share: f32, col: Color32) {
    p.rect_filled(r, 1.0, KEY);
    let top = r.bottom() - r.height() * share.clamp(0.0, 1.0);
    p.rect_filled(Rect::from_min_max(pos2(r.left(), top), r.max), 1.0, col);
}

pub(super) fn draw(p: &Painter, r: Rect, v: &InputView, kind: Kind, params: &Params, t: f32, unit: f32) {
    let r = r.shrink2(vec2(10.0, 4.0));
    if let Some((all, picked)) = &v.choices {
        return choices(p, r, all, *picked, v, unit);
    }
    let short = r.height() < 70.0;
    if let Some(pitch) = v.tuner.filter(|_| short) {
        return tuner(p, r, pitch, v, unit);
    }
    let head = Rect::from_min_size(r.min, vec2(r.width(), small(unit) * 1.4));
    let state = match (v.on, &v.trouble) {
        (_, Some(_)) => "nothing coming in".into(),
        (false, None) => "input off".into(),
        (true, None) => v.name.clone(),
    };
    let lit = if v.trouble.is_some() {
        WARN
    } else if v.on {
        TEXT
    } else {
        DIM
    };
    words(p, head, &state, small(unit), lit, Align2::RIGHT_CENTER);
    let body = Rect::from_min_max(pos2(r.left(), head.bottom() + 4.0), r.max);
    match v.tuner {
        Some(pitch) => tuner(p, body, pitch, v, unit),
        None if kind == Kind::Vocoder => vocoder(p, body, params, v, t),
        None => processor(p, body, params, v, t),
    }
}

/// The inputs found, the one picked in the middle, with how it would be heard below.
fn choices(p: &Painter, r: Rect, all: &[String], picked: usize, v: &InputView, unit: f32) {
    let size = (unit * 0.95).clamp(9.0, 18.0);
    if all.is_empty() {
        return words(p, r, "No sound input was found", size, DIM, Align2::CENTER_CENTER);
    }
    let (list, side) = split_left(r, 0.86, 12.0);
    let row = size * 1.7;
    let fit = ((list.height() / row) as usize).clamp(1, all.len());
    let from = picked.saturating_sub(fit / 2).min(all.len() - fit);
    let top = list.center().y - 0.5 * fit as f32 * row;
    for (k, name) in all.iter().enumerate().skip(from).take(fit) {
        let at = Rect::from_min_size(pos2(list.left(), top + (k - from) as f32 * row), vec2(list.width(), row));
        if k == picked {
            p.rect_stroke(at.shrink(1.0), 4.0, Stroke::new(2.0, hue(Hue::Blue)), egui::StrokeKind::Inside);
        }
        let used = v.on && *name == v.name;
        if used {
            p.circle_filled(pos2(at.left() + 9.0, at.center().y), 3.0, hue(Hue::Orange));
        }
        let col = if k == picked { TEXT } else { DIM };
        let room = Rect::from_min_max(pos2(at.left() + 16.0, at.top()), pos2(at.right() - 6.0, at.bottom()));
        words(p, room, name, size, col, Align2::LEFT_CENTER);
    }
    let w = side.width() / 3.0;
    let meter = |x: f32| Rect::from_min_size(pos2(side.left() + x * w, side.top()), vec2(w * 0.8, side.height()));
    bar(p, meter(0.0), v.level, hue(Hue::Orange));
    bar(p, meter(1.0), if v.mono { v.level } else { 0.6 * v.level }, hue(Hue::Orange));
    let (a, b) = (meter(0.0).center_bottom(), meter(1.0).center_bottom());
    let y = side.bottom() + 3.0;
    if v.mono {
        line(p, vec![pos2(a.x - w * 0.4, y), pos2(b.x + w * 0.4, y)], 3.0, hue(Hue::Green));
    } else {
        for c in [a, b] {
            line(p, vec![pos2(c.x - w * 0.25, y), pos2(c.x + w * 0.25, y)], 3.0, hue(Hue::Green));
        }
    }
    if v.always {
        p.circle_filled(pos2(side.right() - w * 0.4, side.center().y), w * 0.35, hue(Hue::Violet));
    } else {
        p.circle_stroke(pos2(side.right() - w * 0.4, side.center().y), w * 0.35, Stroke::new(1.5, hue(Hue::Violet)));
    }
}

/// Left to right as the sound goes: the input's level, what the compressor makes of each level,
/// what the overdrive makes of a wave, the tone's slope and the level that comes out.
fn processor(p: &Painter, r: Rect, params: &Params, v: &InputView, t: f32) {
    let [volume, squeeze, tone, drive] = *params;
    let bar_w = (r.width() * 0.03).clamp(6.0, 16.0);
    let gap = (r.width() * 0.03).max(8.0);
    let level_in = Rect::from_min_size(r.min, vec2(bar_w, r.height()));
    let level_out = Rect::from_min_max(pos2(r.right() - bar_w, r.top()), r.max);
    bar(p, level_in, v.level, DIM);
    let gain = volume_gain(volume);
    let top = volume_gain(1.0);
    bar(p, level_out, gain / top, hue(Hue::Blue));
    let mid = Rect::from_min_max(pos2(level_in.right() + gap, r.top()), pos2(level_out.left() - gap, r.bottom()));
    let w = (mid.width() - 2.0 * gap) / 3.0;
    let part =
        |i: usize| Rect::from_min_size(pos2(mid.left() + i as f32 * (w + gap), mid.top()), vec2(w, mid.height()));

    const FLOOR: f32 = -48.0;
    let a = part(0);
    let at = |x: f32, y: f32| {
        let unit = |db: f32| ((db - FLOOR) / -FLOOR).clamp(0.0, 1.0);
        pos2(a.left() + unit(x) * a.width(), a.bottom() - unit(y) * a.height())
    };
    dashed(p, &[at(FLOOR, FLOOR), at(0.0, 0.0)], 1.0, DIM);
    let pts = (0..=48).map(|i| FLOOR + i as f32).map(|x| at(x, x - reduction_db(squeeze, x) + makeup_db(squeeze)));
    line(p, pts.collect(), 2.5, hue(Hue::Green));
    let loud = 20.0 * v.level.max(1e-4).log10();
    p.circle_filled(at(loud, loud - reduction_db(squeeze, loud) + makeup_db(squeeze)), 4.0, TEXT);
    let off = Rect::from_min_size(a.min, vec2(a.width() * (v.reduction / 24.0).clamp(0.0, 1.0), 4.0));
    p.rect_filled(off, 1.0, hue(Hue::Green));

    let b = part(1);
    let size = 10f32.powf(REFERENCE_DB / 20.0);
    let wave = |x: f64| (std::f64::consts::TAU * (2.0 * x - t as f64 * 0.3)).sin() as f32 * size;
    let most = driven(drive, size).abs().max(1e-6);
    line(p, curve(b.shrink2(vec2(0.0, 4.0)), 120, |x| (wave(x) / size) as f64), 1.0, DIM);
    line(p, curve(b.shrink2(vec2(0.0, 4.0)), 160, |x| (driven(drive, wave(x)) / most) as f64), 2.5, hue(Hue::Orange));

    let c = part(2);
    dashed(p, &[c.left_center(), c.right_center()], 1.0, DIM);
    let slope = tilt_db(tone);
    let pts = (0..=40).map(|i| i as f32 / 40.0).map(|x| {
        let db = slope * (6.0 * (x - 0.5)).tanh();
        pos2(c.left() + x * c.width(), c.center().y - db / 12.0 * c.height() * 0.5)
    });
    line(p, pts.collect(), 2.5, hue(Hue::Violet));
}

/// A needle over 50 cents each way, the note under it and the pitch beside that.
fn tuner(p: &Painter, r: Rect, pitch: Option<Pitch>, v: &InputView, unit: f32) {
    let short = r.height() < 70.0;
    let size = (r.height() * if short { 0.5 } else { 0.34 }).clamp(12.0, 64.0);
    let note = Rect::from_min_max(pos2(r.left(), r.bottom() - size * 1.1), r.max);
    let dial = Rect::from_min_max(r.min, pos2(r.right(), note.top() - 4.0)).shrink2(vec2(r.width() * 0.06, 0.0));
    let x = |cents: f32| dial.center().x + cents / 50.0 * 0.5 * dial.width();
    let base = dial.bottom() - if short { 0.0 } else { small(unit) * 1.3 };
    for k in -5..=5 {
        let c = k as f32 * 10.0;
        let tall = if k == 0 { 1.0 } else { 0.5 } * (base - dial.top());
        line(p, vec![pos2(x(c), base), pos2(x(c), base - tall)], if k == 0 { 2.0 } else { 1.0 }, DIM);
    }
    let font = FontId::proportional(small(unit));
    for (c, text) in [(-50.0, "-50"), (0.0, "in tune"), (50.0, "+50")].into_iter().filter(|_| !short) {
        p.text(pos2(x(c), dial.bottom()), Align2::CENTER_BOTTOM, text, font.clone(), DIM);
    }
    let level = Rect::from_min_max(pos2(r.left(), r.top()), pos2(r.left() + 6.0, r.bottom()));
    bar(p, level, (1.0 + v.level.max(1e-4).log10() / 4.0).min(1.0) * v.on as u8 as f32, hue(Hue::Orange));
    let Some(f) = pitch else {
        let text = if v.on { "play one note" } else { "press SAMPLE" };
        return words(p, note, text, (size * 0.5).max(MIN_SIZE), DIM, Align2::CENTER_CENTER);
    };
    let cents = f.cents as f32;
    let near = cents.abs() < 2.0;
    if near {
        let zone = Rect::from_min_max(pos2(x(-2.0), dial.top()), pos2(x(2.0), base));
        p.rect_filled(zone, 2.0, hue(Hue::Green).gamma_multiply(0.4));
    }
    line(p, vec![pos2(x(cents), base), pos2(x(cents), dial.top())], 4.0, hue(Hue::Green));
    words(p, note, &note_name(f.note), size, hue(Hue::Blue), Align2::CENTER_CENTER);
    let side = Rect::from_min_max(pos2(note.center().x + size * 1.3, note.top()), note.max);
    words(p, side, &format!("{:.1} Hz", f.hz), small(unit), hue(Hue::Violet), Align2::RIGHT_CENTER);
    let side = Rect::from_min_max(pos2(note.left() + 10.0, note.top()), pos2(note.center().x - size, note.bottom()));
    words(p, side, &format!("{cents:+.1} ct"), small(unit), hue(Hue::Green), Align2::LEFT_CENTER);
}

/// The input's bands below, the wave's bands above as the formant moves them, the wave itself at
/// the left and how much of each is heard at the right.
fn vocoder(p: &Painter, r: Rect, params: &Params, v: &InputView, t: f32) {
    let [wave, formant, bands, mix] = *params;
    let (shape, rest) = split_left(r, 0.16, 16.0);
    let (bars, blend) = split_left(rest, 0.94, 12.0);
    let mid = Rect::from_center_size(shape.center(), vec2(shape.width(), shape.height() * 0.5));
    let cycle = |x: f64| (2.0 * x + t as f64 * 0.2).fract();
    let f = |x: f64| match carrier(wave) {
        0 => 2.0 * cycle(x) - 1.0,
        1 => [1.0, -1.0][(cycle(x) >= 0.5) as usize],
        2 => [1.0, -1.0][(cycle(x) >= 0.1) as usize],
        _ => ((x * 200.0).floor() * 78.233 + (t * 12.0).floor() as f64).sin() * 43_758.545 % 1.0,
    };
    line(p, curve(mid, 200, f), 2.0, hue(Hue::Blue));

    let n = band_count(bands);
    let (low, high) = (band_hz(0, n).log2(), band_hz(n - 1, n).log2());
    let step = bars.width() / (n as f32 + 1.0);
    let x = |hz: f32| bars.left() + step + (hz.log2() - low) / (high - low) * (bars.width() - 2.0 * step);
    let w = (step * 0.62).max(2.0);
    let shift = formant_semitones(formant) / 12.0;
    let gap = (bars.height() * 0.1).clamp(1.0, 6.0);
    let middle = bars.top() + bars.height() * 0.5;
    for (i, level) in v.bands.iter().enumerate().take(n) {
        let hz = band_hz(i, n);
        let idle = 0.12;
        let tall = idle + (1.0 - idle) * (1.0 + level.max(1e-3).log10() / 3.0).clamp(0.0, 1.0);
        let below = Rect::from_center_size(pos2(x(hz), 0.0), vec2(w, 0.0)).x_range();
        let half = bars.height() * 0.5 - gap;
        let foot = Rect::from_x_y_ranges(below, middle + gap..=middle + gap + half * tall);
        p.rect_filled(foot, 1.0, hue(Hue::Violet));
        let to = x(hz * 2f32.powf(shift));
        if to < bars.left() || to > bars.right() {
            continue;
        }
        let above = Rect::from_center_size(pos2(to, 0.0), vec2(w, 0.0)).x_range();
        p.rect_filled(Rect::from_x_y_ranges(above, middle - gap - half * tall..=middle - gap), 1.0, hue(Hue::Green));
        line(p, vec![pos2(x(hz), middle + gap), pos2(to, middle - gap)], 1.0, hue(Hue::Green).gamma_multiply(0.5));
    }
    bar(p, blend, mix, hue(Hue::Orange));
    let edge: Pos2 = pos2(blend.left(), blend.bottom() - blend.height() * mix);
    line(p, vec![edge - vec2(4.0, 0.0), edge + vec2(blend.width() + 4.0, 0.0)], 2.0, hue(Hue::Orange));
}
