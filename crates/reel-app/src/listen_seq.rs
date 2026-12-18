//! Offline renders of the sequencers for listening, through the same machine the app plays
//! them with.

use crate::listen::{Listen, RATE, synth};
use reel_core::seq::{Arp, ArpOrder, ArpTrigger, Gaps, Latch, Phrase, SeqCmd, SeqKind};
use reel_core::{Command, EffectKind, Machine, Module, Render, Sound};
use reel_dsp::{Frame, Kind};
use reel_tape::live::{LiveConfig, link};

/// Plays `events` (seconds, command) on a machine with `sound` for `seconds`.
fn play(sound: &Sound, bpm: f64, events: Vec<(f32, Command)>, seconds: f32) -> Vec<Frame> {
    let (_panel, audio, _workers) = link(LiveConfig::default());
    let mut m = Machine::new(RATE as f32, audio);
    m.apply(sound.command());
    m.apply(Command::Seq(SeqCmd::Tempo { bpm, follows_tape: false, midi_clock: false, metronome: 0.0 }));
    let n = (seconds * RATE as f32) as usize;
    let mut out = vec![0.0f32; n * 2];
    let mut next = events.into_iter().map(|(t, c)| ((t * RATE as f32) as usize, c)).peekable();
    let mut at = 0;
    while at < n {
        while let Some((_, c)) = next.next_if(|e| e.0 <= at) {
            m.apply(c);
        }
        let end = next.peek().map_or(n, |e| e.0).min(at + 256).min(n).max(at + 1);
        m.render(&mut out[at * 2..end * 2], 2);
        at = end;
    }
    out.chunks(2).map(|f| [f[0], f[1]]).collect()
}

fn on(p: Phrase) -> [(f32, Command); 2] {
    [(0.0, Command::Seq(SeqCmd::Phrase(p))), (0.0, Command::Seq(SeqCmd::Arm(true)))]
}

fn keys(t: f32, ks: &[u8], down: bool) -> impl Iterator<Item = (f32, Command)> {
    ks.iter()
        .map(move |k| {
            (t, if down { Command::NoteOn { note: *k, velocity: 0.8 } } else { Command::NoteOff { note: *k } })
        })
        .collect::<Vec<_>>()
        .into_iter()
}

fn arp(a: Arp) -> Phrase {
    Phrase { kind: SeqKind::Arp, arp: a, ..Phrase::default() }
}

/// Every sequencer file, rendered in memory.
pub fn render() -> Vec<Listen> {
    let mut bright = synth(Kind::Fm);
    bright.effect = Module { on: true, ..Module::off(EffectKind::Delay) };
    let string = synth(Kind::String);
    let mut out = Vec::new();
    let mut add = |file: &str, what: &str, frames| out.push(Listen { file: file.into(), what: what.into(), frames });

    let a = Arp { order: ArpOrder::UpDown, octaves: 2, gate: 3, ..Arp::default() };
    let mut ev: Vec<_> = on(arp(a)).into();
    ev.extend(keys(0.0, &[60, 63, 67], true));
    ev.extend(keys(4.4, &[60, 63, 67], false));
    ev.extend(keys(4.4, &[58, 62, 65], true));
    ev.extend(keys(8.7, &[58, 62, 65], false));
    add(
        "seq_arp_up_and_down.wav",
        "a C minor chord then B flat, each climbing two octaves and back in even sixteenths at 110 BPM, with echoes",
        play(&bright, 110.0, ev, 10.0),
    );

    let a = Arp { trigger: ArpTrigger::NewChord, hold: true, gaps: Gaps::Rest(4), swing: 0.5, gate: 5, ..a };
    let mut ev: Vec<_> = on(arp(a)).into();
    for (t, ks) in [(0.0, [48u8, 55, 60]), (4.0, [44, 51, 56]), (8.0, [41, 48, 53])] {
        ev.extend(keys(t, &ks, true));
        ev.extend(keys(t + 0.3, &ks, false));
    }
    ev.push((12.0, Command::Seq(SeqCmd::Arm(false))));
    add(
        "seq_arp_swung_and_held.wav",
        "three chords tapped once and held, each running on by itself, swung, with a rest every fourth step; it stops at 12 s",
        play(&string, 120.0, ev, 14.0),
    );

    let latch = Phrase { kind: SeqKind::Latch, latch: Latch { split: 48, ..Latch::default() }, ..Phrase::default() };
    let lowered = Phrase { latch: Latch { transpose: -2, ..latch.latch }, ..latch };
    let mut ev: Vec<_> = on(latch).into();
    ev.extend(keys(0.0, &[60, 67, 72], true));
    ev.extend(keys(0.2, &[60, 67, 72], false));
    for (i, n) in [36u8, 43, 39, 41].into_iter().enumerate() {
        ev.extend(keys(0.5 + i as f32, &[n], true));
        ev.extend(keys(1.3 + i as f32, &[n], false));
    }
    ev.push((5.0, Command::Seq(SeqCmd::Phrase(lowered))));
    ev.push((7.5, Command::Seq(SeqCmd::Clear)));
    add(
        "seq_latch_drone.wav",
        "a chord that stays on after the keys are let go, bass notes under it; at 5 s the chord drops a tone, at 7.5 s it is cleared and fades",
        play(&synth(Kind::Phase), 120.0, ev, 10.0),
    );

    let mut p = Phrase { kind: SeqKind::NoteLoop, count: 6, value: 2, ..Phrase::default() };
    p.notes[..6].copy_from_slice(&[48, 60, 63, 67, 63, 60]);
    let mut ev: Vec<_> = on(p).into();
    ev.push((0.0, Command::Seq(SeqCmd::Start(60))));
    ev.push((4.0, Command::Seq(SeqCmd::Phrase(Phrase { value: 3, ..p }))));
    ev.push((8.0, Command::Seq(SeqCmd::Stop)));
    add(
        "seq_loop_note_values.wav",
        "one six-note loop in eighth-note triplets, then from 4 s in sixteenths: the change lands on the beat without a stumble",
        play(&bright, 100.0, ev, 10.0),
    );
    out
}
