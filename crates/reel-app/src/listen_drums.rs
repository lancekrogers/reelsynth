//! Offline renders of the two-tone drums and of what a drum slice can do, from generated hits.

use crate::listen::{Listen, RATE, play_with, with};
use reel_core::{HIT_ENV, Instrument, ModKind, Module, Sound};
use reel_dsp::sample::Sample;
use reel_dsp::sampler::{DrumSlice, FadeEnd};
use reel_dsp::two_tone::{KITS, TONE_WAVES, Tones, drop_value, fall_value, tone_pitch, wave_value};
use reel_dsp::{Frame, Kind};
use std::sync::Arc;

type Note = (f32, u8, f32);

fn kit(name: &str, tones: Tones) -> Sound {
    Sound { tones, ..Sound::new(name, Kind::TwoTone, reel_core::default_params(Kind::TwoTone), HIT_ENV) }
}

fn play(sound: &Sound, notes: &[Note], seconds: f32) -> Vec<Frame> {
    play_with(RATE, &mut Instrument::with_sound(RATE as f32, sound), notes, &[], seconds)
}

/// Every key of a kit in turn, then two bars of a beat on it.
fn keys_then_beat() -> Vec<Note> {
    let keys = (0..24u8).map(|k| (0.25 * k as f32, 60 + k, 0.2));
    let beat = (0..32usize).flat_map(|i| {
        let t = 6.5 + 0.125 * i as f32;
        let kick = matches!(i % 16, 0 | 6 | 10).then_some((t, 60, 0.1));
        let snare = matches!(i % 16, 4 | 12).then_some((t, 62, 0.1));
        let hat = i.is_multiple_of(2).then_some((t, if i % 16 == 14 { 66 } else { 65 }, 0.1));
        [kick, snare, hat].into_iter().flatten()
    });
    keys.chain(beat).collect()
}

/// Four made-up hits a quarter second long, different on the left and the right.
fn hits() -> Vec<Frame> {
    let n = RATE as usize / 4;
    (0..4 * n)
        .map(|i| {
            let (k, t) = (i / n, (i % n) as f32 / RATE as f32);
            let fall = (-t * [12.0, 22.0, 40.0, 16.0][k]).exp();
            let hz = [55.0 + 90.0 * (-t * 30.0).exp(), 190.0, 3_100.0, 440.0][k];
            let body = (std::f32::consts::TAU * hz * t).sin();
            let ring = (std::f32::consts::TAU * 1.5 * hz * t).sin();
            [0.7 * fall * body, 0.7 * fall * ring]
        })
        .collect()
}

fn sampled(slices: &[(usize, DrumSlice)], shaper: [f32; 4]) -> Instrument {
    let mut s = Sound::new("hits", Kind::Drums, shaper, HIT_ENV);
    slices.iter().for_each(|(k, sl)| s.slices[*k] = *sl);
    let mut i = Instrument::with_sound(RATE as f32, &s);
    i.install(Some(Arc::new(Sample::new(hits(), RATE as f32))));
    i
}

fn hit(k: usize) -> DrumSlice {
    DrumSlice { start: 0.25 * k as f32, end: 0.25 * (k + 1) as f32, ..DrumSlice::default() }
}

/// The same hit under each of `ways`, half a second apart, twice round.
fn ways(ways: &[DrumSlice]) -> Vec<Frame> {
    let keyed: Vec<(usize, DrumSlice)> = ways.iter().copied().enumerate().collect();
    let n = ways.len();
    let notes: Vec<Note> = (0..2 * n).map(|i| (0.5 * i as f32, 60 + (i % n) as u8, 0.4)).collect();
    play_with(RATE, &mut sampled(&keyed, reel_core::default_params(Kind::Drums)), &notes, &[], n as f32 + 0.5)
}

/// The four hits in turn, under one setting of the shaper after another.
fn shaped(settings: &[[f32; 4]]) -> Vec<Frame> {
    let keyed: Vec<(usize, DrumSlice)> = (0..4).map(|k| (k, hit(k))).collect();
    let notes: Vec<Note> = (0..8).map(|i| (0.3 * i as f32, 60 + i % 4, 0.25)).collect();
    settings.iter().flat_map(|p| play_with(RATE, &mut sampled(&keyed, *p), &notes, &[], 2.7)).collect()
}

/// One key under four settings of the envelope and four of cross modulation.
fn one_voice() -> Tones {
    let mut t = KITS[0].1();
    let silent = [tone_pitch(60.0), wave_value(0), 0.0, 1.0];
    for (k, t) in t.iter_mut().enumerate().take(5) {
        t.main = [tone_pitch(57.0), wave_value(k % TONE_WAVES.len()), fall_value(0.5), 0.0];
        t.shifted = silent;
    }
    for (k, seconds) in [0.8, 0.5, 0.3, 0.15].into_iter().enumerate() {
        t[5 + k].main = [tone_pitch(36.0), wave_value(0), drop_value(seconds), 0.0];
        t[5 + k].shifted = silent;
    }
    for (k, cross) in [0.0, 0.25, 0.5, 0.9].into_iter().enumerate() {
        t[9 + k].main = [tone_pitch(69.0), wave_value(0), fall_value(0.6), cross];
        t[9 + k].shifted = [tone_pitch(76.0), wave_value(0), fall_value(0.4), 1.0];
    }
    t
}

pub fn render() -> Vec<Listen> {
    let mut out = Vec::new();
    let mut add = |file: String, what: &str, frames: Vec<Frame>| {
        out.push(Listen { file, what: what.into(), frames });
    };
    for (name, tones) in KITS {
        let file = format!("tone_{}.wav", name.to_lowercase().replace(' ', "_"));
        add(
            file,
            "every key of the kit in turn, then a beat on it",
            play(&kit(name, tones()), &keys_then_beat(), 11.5),
        );
    }
    let voices: Vec<Note> = (0..13u8).map(|k| (0.7 * k as f32, 60 + k, 0.5)).collect();
    add(
        "tone_one_voice.wav".into(),
        "five waves, four pitch drops, then four amounts of cross modulation",
        play(&kit("voice", one_voice()), &voices, 10.0),
    );
    let random = with(&kit("moved", KITS[0].1()), |s| {
        s.modulator = Module {
            kind: ModKind::Randomiser,
            params: [0.1, 0.12, 0.125, 0.5],
            shifted: [0.1, 0.0, 0.0, 0.0],
            on: true,
        }
    });
    add(
        "tone_kit_randomised.wav".into(),
        "the first kit with each hit's pitch moved a little by chance",
        play(&random, &keys_then_beat(), 11.5),
    );
    add(
        "slice_pan_and_stack.wav".into(),
        "one hit in stereo, stacked, then stacked and panned left and right",
        ways(&[
            hit(0),
            DrumSlice { stacked: true, ..hit(0) },
            DrumSlice { stacked: true, pan: -1.0, ..hit(0) },
            DrumSlice { stacked: true, pan: 1.0, ..hit(0) },
        ]),
    );
    add(
        "slice_fade_and_direction.wav".into(),
        "one hit as recorded, faded out, faded in, backwards, and backwards faded in",
        ways(&[
            hit(3),
            DrumSlice { fade: 0.9, ..hit(3) },
            DrumSlice { fade: 0.6, fade_end: FadeEnd::Attack, ..hit(3) },
            DrumSlice { reverse: true, ..hit(3) },
            DrumSlice { reverse: true, fade: 0.8, fade_end: FadeEnd::Attack, ..hit(3) },
        ]),
    );
    add(
        "shaper.wav".into(),
        "four hits twice each way: as recorded, sharper, softer, with a long tail",
        shaped(&[[0.5, 0.5, 0.5, 0.5], [0.9, 0.25, 0.2, 0.3], [0.05, 0.6, 0.5, 0.6], [0.5, 0.3, 1.0, 0.2]]),
    );
    out
}
