//! The two-tone drums' screen: the two oscillators of the key picked, each wave inside the
//! envelope it falls by, the filter on both, and every key's pitch and length along the foot.

use super::layered_pictures::cross_link;
use super::oscillator_pictures::{curve, filter, wave_and_filter};
use super::paint::{DIM, KEY, MIN_SIZE, SCREEN, TEXT, hue};
use super::pictures::line;
use crate::panel::Hue;
use egui::{Align2, FontId, Painter, Rect, Stroke, StrokeKind, pos2, vec2};
use reel_dsp::layers::layer_shape;
use reel_dsp::two_tone::{Fall, MAX_CROSS, TONE_WAVES, Tone, Tones, tone_cross, tone_note, tone_wave};

/// The share of the height the oscillator being turned takes; the other is drawn small.
const LARGE: f32 = 0.7;
/// Cycles of the first oscillator drawn across its strip.
const CYCLES: f64 = 9.0;
/// Seconds across a strip, the first moments drawn widest, and the longest fall the keys' bars
/// show in full.
const LONG: f64 = 2.0;

/// A picture lower than this shows only the oscillator being turned.
const SMALL: f32 = 70.0;

/// One oscillator as drawn.
struct Strip {
    wave: usize,
    fall: Fall,
    cycles: f64,
    tag: String,
}

/// The key picked, its name and everything the encoders turn; with SHIFT the second oscillator
/// and the filter are the large, coloured ones.
pub(super) fn draw(p: &Painter, r: Rect, tones: &Tones, key: &(usize, String), shift: bool, unit: f32) {
    let r = r.shrink(6.0);
    let small = r.height() < SMALL;
    let foot = if small { r.height() * 0.25 } else { (r.height() * 0.2).clamp(16.0, 54.0) };
    let keys = Rect::from_min_max(pos2(r.left(), r.bottom() - foot), r.max);
    let (strips, response) =
        wave_and_filter(Rect::from_min_max(r.min, pos2(r.right(), keys.top() - if small { 2.0 } else { 6.0 })));
    let t = &tones[key.0.min(tones.len() - 1)];
    let (one, two) = (Fall::of(t.main[2]), Fall::of(t.shifted[2]));
    let apart = 2f64.powf((tone_note(t.shifted[0]) - tone_note(t.main[0])) / 12.0);
    let cycles = (CYCLES * apart).clamp(1.5, 60.0);
    let name = &key.1;
    let first = Strip { wave: tone_wave(t.main[1]), fall: one, cycles: CYCLES, tag: format!("{name} 1") };
    let second = Strip { wave: tone_wave(t.shifted[1]), fall: two, cycles, tag: format!("{name} 2") };
    filter(p, response, t.shifted[3], if shift { hue(Hue::Orange) } else { DIM });
    all_keys(p, keys, tones, key.0, shift);
    if small {
        let (wave, link) = strips.split_top_bottom_at_fraction(if shift { 1.0 } else { 0.75 });
        strip(p, wave, if shift { &second } else { &first }, true, unit);
        if !shift {
            cross_link(p, link, cross(t), MAX_CROSS, 0.0, true);
        }
        return;
    }
    let gap = (strips.height() * 0.12).clamp(5.0, 18.0);
    let h = (strips.height() - gap) * if shift { 1.0 - LARGE } else { LARGE };
    let top = Rect::from_min_size(strips.min, vec2(strips.width(), h));
    let low = Rect::from_min_max(pos2(strips.left(), top.bottom() + gap), strips.max);
    strip(p, top, &first, !shift, unit);
    strip(p, low, &second, shift, unit);
    cross_link(p, Rect::from_min_max(top.left_bottom(), low.right_top()), cross(t), MAX_CROSS, 0.0, !shift);
}

fn cross(t: &Tone) -> f64 {
    tone_cross(t.main[3])
}

fn strip(p: &Painter, r: Rect, s: &Strip, lit: bool, unit: f32) {
    let col = |h: Hue| if lit { hue(h) } else { DIM };
    p.rect_stroke(r, 2.0, Stroke::new(1.0, DIM.gamma_multiply(0.4)), StrokeKind::Inside);
    let r = r.shrink(2.0);
    let time = |x: f64| LONG * x * x;
    let level = |x: f64| s.fall.level(time(x));
    // The pitch drop as cycles already gone by: drawn a little less steep than it is heard.
    let turned = |x: f64| s.cycles * x * (1.0 + 0.08 * s.fall.above(time(0.7 * x)));
    let shape = |x: f64| match s.wave {
        k if k + 1 == TONE_WAVES.len() => hiss(turned(x)),
        k => layer_shape(k, turned(x).rem_euclid(1.0), 0.0),
    };
    line(p, curve(r, 700, |x| level(x) * shape(x)), if lit { 1.6 } else { 1.0 }, col(Hue::Green));
    for side in [1.0, -1.0] {
        line(p, curve(r, 120, |x| side * level(x)), if lit { 2.0 } else { 1.0 }, col(Hue::Violet));
    }
    let font = FontId::proportional((unit * 0.8).clamp(MIN_SIZE, 13.0));
    let (at, col) = (r.right_top() + vec2(-3.0, 1.0), if lit { TEXT } else { DIM });
    let plate = p.text(at, Align2::RIGHT_TOP, &s.tag, font.clone(), col).expand(1.0);
    p.rect_filled(plate, 2.0, SCREEN);
    p.text(at, Align2::RIGHT_TOP, &s.tag, font, col);
}

/// Random levels held for a sixteenth of a cycle.
fn hiss(cycles: f64) -> f64 {
    let n = (cycles * 16.0).floor();
    ((n * 12.9898).sin() * 43_758.545).rem_euclid(1.0) * 2.0 - 1.0
}

/// Every key's own pitch, as high as it sounds, with a tail as long as it lasts.
fn all_keys(p: &Painter, r: Rect, tones: &Tones, picked: usize, shift: bool) {
    let w = r.width() / tones.len() as f32;
    for (i, t) in tones.iter().enumerate() {
        let cell = Rect::from_min_size(pos2(r.left() + i as f32 * w, r.top()), vec2(w, r.height())).shrink(1.0);
        p.rect_filled(cell, 1.0, if i == picked { KEY } else { KEY.gamma_multiply(0.35) });
        let values = if shift { &t.shifted } else { &t.main };
        let up = ((tone_note(values[0]) - tone_note(0.0)) / (tone_note(1.0) - tone_note(0.0))) as f32;
        let y = cell.bottom() - 2.0 - up * (cell.height() - 5.0);
        let long = (Fall::of(values[2]).seconds / LONG).clamp(0.0, 1.0).sqrt() as f32;
        let end = cell.left() + 1.0 + (2.0 + long * (cell.width() - 4.0).max(2.0)).min(cell.width() - 2.0);
        let col = if i == picked { hue(Hue::Blue) } else { DIM };
        p.rect_filled(Rect::from_min_max(pos2(cell.left() + 1.0, y - 1.0), pos2(end, y + 1.5)), 0.0, col);
    }
}
