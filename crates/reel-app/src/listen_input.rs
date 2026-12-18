//! Offline renders of the engines that work on a sound input, fed a made-up voice and a plucked
//! string instead of a device.

use crate::listen::{Listen, RATE, synth};
use reel_core::intake::{Hearing, intake_link, live};
use reel_core::{Command, Instrument, Render, Sound, default_params};
use reel_dsp::{Env, Frame, Kind};
use std::f32::consts::TAU;

/// Vowels one after another, each a pair of resonances over a pulse that glides, with a breath
/// of noise between them.
pub(crate) fn voice(seconds: f32) -> Vec<Frame> {
    const VOWELS: [[f32; 2]; 5] =
        [[730.0, 1_090.0], [270.0, 2_290.0], [570.0, 840.0], [530.0, 1_840.0], [300.0, 870.0]];
    let r = RATE as f32;
    let (mut phase, mut seed) = (0.0f32, 0x2545_F491u32);
    let mut state = [[0.0f32; 2]; 3];
    let x: Vec<f32> = (0..(seconds * r) as usize)
        .map(|i| {
            let t = i as f32 / r;
            let beat = t / 0.5;
            let (k, part) = (beat as usize % VOWELS.len(), beat.fract());
            let hz = 115.0 + 18.0 * (TAU * 0.35 * t).sin();
            phase = (phase + hz / r).fract();
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            let voiced = (part / 0.06).min(1.0) * ((0.82 - part) / 0.06).clamp(0.0, 1.0);
            let breath = (1.0 - voiced) * (part > 0.84) as u8 as f32;
            let source = voiced * (1.0 - 2.0 * phase) + 0.02 * noise;
            let mut out = 0.0;
            for (s, (f, g)) in state.iter_mut().zip([(VOWELS[k][0], 1.0), (VOWELS[k][1], 0.6), (5_500.0, 0.0)]) {
                let q = (-std::f32::consts::PI * 90.0 / r).exp();
                let x = if g > 0.0 { g * source } else { 0.5 * breath * noise };
                let y = 0.05 * x + 2.0 * q * (TAU * f / r).cos() * s[0] - q * q * s[1];
                *s = [y, s[0]];
                out += y;
            }
            out
        })
        .collect();
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    x.into_iter().map(|v| [0.5 * v / peak; 2]).collect()
}

fn plucks() -> Vec<Frame> {
    let mut inst = Instrument::with_sound(RATE as f32, &synth(Kind::String));
    let mut out = Vec::new();
    for (key, velocity) in [(40u8, 0.9f32), (47, 0.3), (52, 0.9), (55, 0.3), (59, 0.9), (64, 0.5)] {
        inst.apply(Command::NoteOn { note: key, velocity });
        let mut x = vec![0.0f32; RATE as usize];
        inst.render(&mut x, 2);
        inst.apply(Command::NoteOff { note: key });
        out.extend(x.chunks(2).map(|f| [f[0], f[1]]));
    }
    out
}

/// `keys` as (start s, key, length s) over `input`, on the engine with these values.
fn through(kind: Kind, params: [f32; 4], input: &[Frame], keys: &[(f32, u8, f32)]) -> Vec<Frame> {
    let env = Env { attack: 0.01, decay: 0.2, sustain: 1.0, release: 0.1 };
    played_over(&Sound::new("listen", kind, params, env), input, keys)
}

/// `keys` played on `sound` while `input` comes in.
pub(crate) fn played_over(sound: &Sound, input: &[Frame], keys: &[(f32, u8, f32)]) -> Vec<Frame> {
    const BLOCK: usize = 256;
    let (mut link, feed) = intake_link();
    let mut inst = Instrument::with_sound(RATE as f32, sound).with_intake(feed);
    let (mut tx, frames) = live(RATE, 1.0);
    link.send(Some(frames));
    inst.apply(Command::Hearing(Hearing::default()));
    let at = |t: f32| (t * RATE as f32) as usize / BLOCK;
    let mut out = vec![0.0f32; input.len() * 2];
    for (b, (x, o)) in input.chunks(BLOCK).zip(out.chunks_mut(BLOCK * 2)).enumerate() {
        for &(start, key, length) in keys {
            if at(start) == b {
                inst.apply(Command::NoteOn { note: key, velocity: 0.7 });
            }
            if at(start + length) == b {
                inst.apply(Command::NoteOff { note: key });
            }
        }
        for f in x {
            let _ = tx.push(*f);
        }
        inst.render(o, 2);
    }
    out.chunks(2).map(|f| [f[0], f[1]]).collect()
}

pub fn render() -> Vec<Listen> {
    let mut out = Vec::new();
    let mut add = |file: &str, what: &str, frames: Vec<Frame>| {
        out.push(Listen { file: file.into(), what: what.into(), frames });
    };
    let (voice, plucks) = (voice(6.0), plucks());
    let chord: Vec<(f32, u8, f32)> = [(0.0, [48u8, 55, 60, 64]), (2.0, [45, 52, 60, 64]), (4.0, [41, 53, 57, 60])]
        .iter()
        .flat_map(|(t, keys)| keys.map(|k| (*t, k, 1.9)))
        .collect();
    let base = default_params(Kind::Vocoder);
    let held = [(0.0, 60, 6.0)];
    add("input_0_voice.wav", "a made-up voice saying five vowels: what the vocoder listens to", voice.clone());
    add(
        "vocoder_chords.wav",
        "three chords speaking the vowels: can they be told apart, and do the breaths come through?",
        through(Kind::Vocoder, base, &voice, &chord),
    );
    add(
        "vocoder_noise_whisper.wav",
        "the vowels whispered by noise",
        through(Kind::Vocoder, [1.0, 0.5, 1.0, 1.0], &voice, &held),
    );
    add(
        "vocoder_few_bands_low.wav",
        "six bands with the colour moved down: a coarse, large robot",
        through(Kind::Vocoder, [0.4, 0.25, 0.2, 1.0], &voice, &chord),
    );
    add("input_1_plucks.wav", "plucked notes, hard and soft in turn: what the processor is fed", plucks.clone());
    add(
        "processor_compressed.wav",
        "the plucks evened out: the soft ones nearly as loud as the hard, without pumping",
        through(Kind::InputProcessor, [0.7, 0.8, 0.5, 0.0], &plucks, &held),
    );
    add(
        "processor_driven_dark.wav",
        "the plucks driven until they break up, the tone turned down",
        through(Kind::InputProcessor, [0.7, 0.4, 0.3, 0.7], &plucks, &held),
    );
    out
}
