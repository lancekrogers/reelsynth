//! How the oscillator engines' values are stepped, shown and explained.

use super::params::{Param, seconds};
use reel_core::Sound;
use reel_dsp::Kind;
use reel_dsp::{input_proc, layers, noisy, shaper, spectral, stack, vocoder};

const WAVES: [&str; 6] = ["1", "2", "3", "4", "5", "6"];
const OCTAVES: [&str; 5] = ["-2", "-1", "0", "+1", "+2"];
const INTERVALS: [&str; 25] = [
    "0 st", "+1 st", "+2 st", "+3 st", "+4 st", "+5 st", "+6 st", "+7 st", "+8 st", "+9 st", "+10 st", "+11 st",
    "+12 st", "+13 st", "+14 st", "+15 st", "+16 st", "+17 st", "+18 st", "+19 st", "+20 st", "+21 st", "+22 st",
    "+23 st", "+24 st",
];
const SPECTRAL_WAVES: [&str; 16] = [
    "saw 8",
    "saw 16",
    "saw 32",
    "saw 64",
    "square 8",
    "square 16",
    "square 32",
    "square 64",
    "organ 8",
    "organ 16",
    "organ 32",
    "organ 64",
    "vowel 8",
    "vowel 16",
    "vowel 32",
    "vowel 64",
];
const BANDS: [&str; 8] = ["4", "6", "8", "12", "16", "20", "24", "32"];
const ROWS: [&str; 16] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16"];
const ROW_LENGTHS: [&str; 9] =
    ["4 steps", "6 steps", "8 steps", "12 steps", "16 steps", "24 steps", "32 steps", "48 steps", "64 steps"];

/// The named states of a stepped value of these engines.
pub(super) fn steps(p: Param, s: &Sound) -> Option<&'static [&'static str]> {
    if matches!((s.engine, p), (Kind::Layers, Param::Engine(1) | Param::EngineShift(1))) {
        return Some(&layers::LAYER_WAVES);
    }
    if let Param::Tone(f, _) = p {
        return super::two_tone::steps(f);
    }
    let Param::Engine(i) = p else { return None };
    match (s.engine, i) {
        (Kind::Stack, 0) => Some(&WAVES),
        (Kind::Shaper, 1) => Some(&OCTAVES),
        (Kind::PulsePair, 2) => Some(&INTERVALS),
        (Kind::Spectral, 0) => Some(&SPECTRAL_WAVES),
        (Kind::Vocoder, 0) => Some(&vocoder::CARRIERS),
        (Kind::Vocoder, 2) => Some(&BANDS),
        (Kind::Bits, 1) => Some(&ROWS),
        (Kind::Bits, 2) => Some(&ROW_LENGTHS),
        _ => None,
    }
}

/// How many steps a value takes whose names are made as they are shown.
pub(super) fn count(p: Param, s: &Sound) -> Option<usize> {
    if let Param::Tone(f, _) = p {
        return super::two_tone::count(f);
    }
    (s.engine == Kind::Layers && p == Param::EngineShift(0)).then_some(layers::PITCHES)
}

fn contour(v: f32) -> String {
    match layers::Contour::of(v) {
        layers::Contour::Fall(s) => format!("fall {}", seconds(s as f32)),
        layers::Contour::Hold => "hold".into(),
        layers::Contour::Rise(s) => format!("rise {}", seconds(s as f32)),
    }
}

fn interval(v: f32) -> String {
    let c = layers::second_cents(v);
    if c != 0.0 && c.abs() < 100.0 { format!("{c:+.0} ct") } else { format!("{:+.0} st", c / 100.0) }
}

/// A value in the unit it is heard in, where it has one.
pub(super) fn text(p: Param, s: &Sound) -> Option<String> {
    match (s.engine, p) {
        (_, Param::Tone(f, _)) => return super::two_tone::text(f, p.get(s)),
        (Kind::Layers, Param::Engine(2) | Param::EngineShift(2)) => return Some(contour(p.get(s))),
        (Kind::Layers, Param::EngineShift(0)) => return Some(interval(p.get(s))),
        _ => {}
    }
    let Param::Engine(i) = p else { return None };
    let v = s.params[i];
    let text = match (s.engine, i) {
        (Kind::Stack, 1) => format!("{:.0} ms", stack::stack_entry(v) * 1000.0),
        (Kind::Stack, 2) => format!("{:.0} cents", stack::stack_spread(v)),
        (Kind::Stack, 3) => format!("{:.1} cents", stack::stack_wander(v)),
        (Kind::Shaper, 2) => match shaper::beside(v) {
            shaper::Beside::Detune(c) if c < 0.05 => "off".into(),
            shaper::Beside::Detune(c) => format!("{c:.1} cents"),
            shaper::Beside::Ring(r) => format!("x{r:.2}"),
        },
        (Kind::Shaper, 3) => shaper::crush_bits(v).map_or("off".into(), |b| format!("{b:.1} bits")),
        (Kind::Noisy, 2) if v <= 0.0 => "off".into(),
        (Kind::Noisy, 3) => format!("{:.1} cents", noisy::saw_cents(noisy::SAWS - 1, v) * 2.0),
        (Kind::InputProcessor, 0) if v <= 0.0 => "off".into(),
        (Kind::InputProcessor, 0) => format!("{:+.1} dB", 20.0 * input_proc::volume_gain(v).log10() + 0.0),
        (Kind::InputProcessor, 1 | 3) if v <= 0.0 => "off".into(),
        (Kind::InputProcessor, 2) => match input_proc::tilt_db(v).round() as i32 {
            0 => "flat".into(),
            t if t < 0 => format!("dark {}", -t),
            t => format!("bright {t}"),
        },
        (Kind::Vocoder, 1) => format!("{:+.1} st", vocoder::formant_semitones(v) + 0.0),
        (Kind::Spectral, 3) => spectral::chorus_cents(v).map_or("off".into(), |c| format!("{c:.1} cents")),
        _ => return None,
    };
    Some(text)
}

/// What a value of the engine's SHIFT row does.
pub(super) fn describe_shifted(kind: Kind, i: usize) -> &'static str {
    match (kind, i) {
        (Kind::Layers, 0) => "how far the second layer's pitch stands from the first: cents, then semitones",
        (Kind::Layers, 1) => "the second layer's wave",
        (Kind::Layers, 2) => "the second layer's own shape over a held note: falls away, holds, or rises",
        (Kind::Layers, _) => "opens the filter on both layers, from only the note to everything",
        _ => "",
    }
}

pub(super) fn describe(kind: Kind, i: usize) -> &'static str {
    match (kind, i) {
        (Kind::Stack, 0) => "how many waves play each note, one to six",
        (Kind::Stack, 1) => "how long each wave waits for the one before, so a note builds up",
        (Kind::Stack, 2) => "how far apart in pitch the waves stand: a thicker, beating sound",
        (Kind::Stack, _) => "how far each wave wanders in pitch on its own, like several players",
        (Kind::Shaper, 0) => "folds the wave over itself: from a sine to bright and buzzing",
        (Kind::Shaper, 1) => "plays the keys up or down by whole octaves",
        (Kind::Shaper, 2) => "up to halfway adds a detuned twin; past it a ring modulator, for bells and clangs",
        (Kind::Shaper, _) => "leaves fewer levels in the wave: gritty, then broken up",
        (Kind::PulsePair, 0) => "opens the filter, from only the note to everything",
        (Kind::PulsePair, 1) => "how loud the second pulse is",
        (Kind::PulsePair, 2) => "how many semitones the second pulse stands above the first",
        (Kind::PulsePair, _) => "how far the pulses' widths sweep: hollow to thin and back",
        (Kind::Spectral, 0) => "the wave, and how many steps draw one cycle: fewer is coarser",
        (Kind::Spectral, 1) => "which harmonics are left: from only the note to all of them",
        (Kind::Spectral, 2) => "sets a copy of the wave against itself, hollowing the sound",
        (Kind::Spectral, _) => "adds two copies a little out of tune: wide and shimmering",
        (Kind::Layers, 0) => "fades from the first layer to the second; halfway, both are as loud",
        (Kind::Layers, 1) => "the first layer's wave",
        (Kind::Layers, 2) => "the first layer's own shape over a held note: falls away, holds, or rises",
        (Kind::Layers, _) => "how far the second layer shakes the first one's pitch: rough, then clanging",
        (Kind::Noisy, 0) => "beats the saws' level at half the note's pitch: a growl an octave down",
        (Kind::Noisy, 1) => "brings up the hum and hiss of a bad ground; the hum stays at one pitch",
        (Kind::Noisy, 2) => "cuts two notches in the sound and moves them up: hollow, then thin",
        (Kind::Noisy, _) => "pulls the four saws apart in pitch",
        (Kind::InputProcessor, 0) => "how loud the input comes out",
        (Kind::InputProcessor, 1) => "evens out loud and quiet: squeezes the peaks and lifts the rest",
        (Kind::InputProcessor, 2) => "darker to the left, brighter to the right, untouched in the middle",
        (Kind::InputProcessor, _) => "pushes the input until it breaks up: warm, then fuzzy",
        (Kind::Vocoder, 0) => "the wave the keys play, which the input makes speak",
        (Kind::Vocoder, 1) => "moves the voice's colour down or up by as much as an octave: giant to mouse",
        (Kind::Vocoder, 2) => "how many bands follow the input: few are coarse, many are clear",
        (Kind::Vocoder, _) => "from the input itself, at nothing, to only the keys' wave speaking",
        (_, 0) => "opens the filter, from only the note to everything",
        (_, 1) => "which of this machine's own waves plays; another machine has others",
        (_, 2) => "how many steps of the wave repeat: few are plain, many are rough",
        _ => "swaps steps for fresh random ones as it plays, up to pure noise",
    }
}
