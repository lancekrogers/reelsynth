//! Offline renders of the follower, the randomiser and the MIDI controllers at settings that
//! show what each is for.

use crate::listen::{Listen, RATE, phrase, play_with, synth, with};
use crate::listen_input::{played_over, voice};
use reel_core::{EffectKind, Instrument, ModKind, Module, Sound};
use reel_dsp::{Env, Frame, Kind};

/// The middle of choice `i` of `n`.
fn pick(i: usize, n: usize) -> f32 {
    (i as f32 + 0.5) / n as f32
}

const EFFECT: f32 = 0.625;
const MAIN: f32 = 0.875;

/// Bright, held chords, so that only the modulator moves them.
fn pad() -> Sound {
    with(&synth(Kind::Fm).with_engine(Kind::Noisy), |s| {
        s.env = Env { attack: 0.02, decay: 0.2, sustain: 0.9, release: 0.3 };
        s.effect.on = false;
    })
}

fn chords() -> Vec<(f32, u8, f32)> {
    [(0.0, [48u8, 55, 60, 64]), (2.0, [45, 52, 60, 64]), (4.0, [41, 53, 57, 60])]
        .iter()
        .flat_map(|(t, keys)| keys.map(|k| (*t, k, 1.9)))
        .collect()
}

fn modulated(base: &Sound, kind: ModKind, params: [f32; 4], shifted: [f32; 4]) -> Sound {
    with(base, |s| s.modulator = Module { kind, params, shifted, on: true })
}

pub fn render() -> Vec<Listen> {
    let mut out = Vec::new();
    let mut add = |file: &str, what: &str, frames: Vec<Frame>| {
        out.push(Listen { file: file.into(), what: what.into(), frames });
    };
    let pad = pad();
    let dry = with(&synth(Kind::Fm), |s| s.effect.on = false);
    let filtered = with(&pad, |s| {
        s.effect = Module { on: true, params: [0.25, 0.2, 0.4, 0.8], ..Module::off(EffectKind::LowPassDrive) }
    });
    let play = |s: &Sound, notes: &[(f32, u8, f32)], moves: &[(f32, u8, u8)], seconds: f32| {
        play_with(RATE, &mut Instrument::with_sound(RATE as f32, s), notes, moves, seconds)
    };

    let input = pick(0, 3);
    let voice = voice(6.0);
    add(
        "follow_voice_opens_filter.wav",
        "chords whose filter opens with each vowel of a voice that is not heard itself",
        played_over(
            &modulated(&filtered, ModKind::Follower, [input, 0.8, EFFECT, pick(0, 4)], [0.0; 4]),
            &voice,
            &chords(),
        ),
    );
    add(
        "follow_voice_ducks_chords.wav",
        "the same chords stepping back while the voice speaks and coming up between its vowels",
        played_over(&modulated(&pad, ModKind::Follower, [input, 0.0, MAIN, pick(0, 3)], [0.0; 4]), &voice, &chords()),
    );
    add(
        "follow_sum_bends_pitch.wav",
        "each note bent up by its own loudness, falling back as it fades",
        play(&modulated(&dry, ModKind::Follower, [pick(2, 3), 0.65, MAIN, pick(2, 3)], [0.0; 4]), &phrase(), &[], 5.0),
    );
    let random = |envelope: f32| {
        modulated(&filtered, ModKind::Randomiser, [0.65, 0.8, EFFECT, envelope], [pick(1, 5), 0.0, 0.0, 0.0])
    };
    add(
        "random_filter_glides.wav",
        "the filter wandering smoothly between random places",
        play(&random(0.0), &chords(), &[], 6.5),
    );
    add(
        "random_filter_falls.wav",
        "the filter thrown open or shut at random, falling back each time",
        play(&random(0.9), &chords(), &[], 6.5),
    );
    let four = modulated(
        &filtered,
        ModKind::MidiControllers,
        [pick(0, 4), pick(1, 3), pick(2, 3), pick(0, 3)],
        [EFFECT, MAIN, MAIN, MAIN],
    );
    let sweep = |start: f32, number: u8, from: i32, to: i32| {
        (0..=60).map(move |k| (start + k as f32 * 0.02, number, (from + (to - from) * k / 60) as u8))
    };
    let moves: Vec<_> = sweep(0.2, 1, 32, 120)
        .chain(sweep(1.6, 2, 0, 127))
        .chain(sweep(2.9, 3, 64, 85))
        .chain(sweep(4.6, 4, 127, 0))
        .collect();
    add(
        "controllers_one_after_another.wav",
        "four controllers in turn: the filter opens, the sound crosses from left to right, bends up, and fades out",
        play(&four, &chords(), &moves, 6.5),
    );
    out
}
