//! Offline renders of ten channels out, pair by pair: the main out with the mixer on it, and
//! each track as the tape plays it.

use crate::listen::{Listen, RATE, synth};
use crate::listen_tape::tracks;
use reel_core::mixer::Mix;
use reel_core::outs::{Layout, Outs};
use reel_core::{Command, EffectKind, MAX_BLOCK, Machine, Module, Render};
use reel_dsp::{Frame, Kind};
use reel_tape::live::{LiveConfig, link};
use reel_tape::{Style, Tape, TapeCmd, WriteModel};

const CHANNELS: usize = 10;
const SECONDS: f32 = 10.0;

pub fn render() -> Vec<Listen> {
    let mut tape = Tape::default();
    for (t, x) in tracks(24).iter().enumerate() {
        tape.record(t, 0.0, x, |_| 1.0, WriteModel::Resampled);
    }
    let (panel, audio, mut workers) = link(LiveConfig::default());
    panel.set_tape(tape.shared_store(), tape.snapshot(), tape.capacity, None);
    let mut m = Machine::new(RATE as f32, audio);
    let mut mix = Mix::default();
    mix.tracks[0].level = 60.0;
    mix.tracks[1].pan = -1.0;
    mix.tracks[2].mute = true;
    mix.tracks[3].level = 50.0;
    mix.fx = Module { on: true, ..Module::off(EffectKind::Reverb) };
    for c in [
        synth(Kind::String).command(),
        Command::Mix(mix),
        Command::Outs(Outs { layout: Layout::MainAndTracks, track: 0 }),
        Command::Tape(TapeCmd::Style(Style::WORN)),
        Command::Tape(TapeCmd::Play { reverse: false }),
    ] {
        m.apply(c);
    }
    let mut events = [
        (2.0, Command::NoteOn { note: 57, velocity: 0.8 }),
        (3.0, Command::NoteOff { note: 57 }),
        (4.0, Command::Tape(TapeCmd::Chop(true))),
        (6.0, Command::Tape(TapeCmd::Chop(false))),
        (8.0, Command::Tape(TapeCmd::Break(true))),
    ]
    .into_iter()
    .peekable();
    let mut pairs: [Vec<Frame>; CHANNELS / 2] = Default::default();
    let mut out = [0.0f32; MAX_BLOCK * CHANNELS];
    let blocks = (SECONDS * RATE as f32) as usize / MAX_BLOCK;
    for k in 0..blocks {
        while workers.pump() {}
        while let Some((_, c)) = events.next_if(|e| e.0 * RATE as f32 <= (k * MAX_BLOCK) as f32) {
            m.apply(c);
        }
        m.render(&mut out, CHANNELS);
        m.finish(&mut out, CHANNELS);
        for frame in out.chunks(CHANNELS) {
            for (pair, f) in pairs.iter_mut().zip(frame.as_chunks::<2>().0) {
                pair.push(*f);
            }
        }
    }
    let what = [
        "channels 1-2, the main out: hat hard left, no bass (muted), reverb, and a string note at 2 s; chopped from 4 to 6 s, braked at 8 s",
        "channels 3-4, track 1: the kick alone at full level, dry, no string note; chopped and braked with the rest",
        "channels 5-6, track 2: the hat alone, where it was recorded (a little right), not hard left",
        "channels 7-8, track 3: the bass line, heard although the mixer mutes it",
        "channels 9-10, track 4: the melody alone, dry, with the worn tape's own colour",
    ];
    pairs
        .into_iter()
        .zip(what)
        .enumerate()
        .map(|(k, (frames, what))| {
            let name = if k == 0 { "main".into() } else { format!("track_{k}") };
            Listen { file: format!("outs_{}-{}_{name}.wav", 2 * k + 1, 2 * k + 2), what: what.into(), frames }
        })
        .collect()
}
