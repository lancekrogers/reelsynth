//! Offline renders of click sync as the output carries it, and of a nudge that lines a sequence
//! up with another player.

use crate::listen::{Listen, RATE, synth};
use reel_core::click_sync::ClickRate;
use reel_core::seq::{Phrase, SeqCmd, SeqKind};
use reel_core::{Command, MAX_BLOCK, Machine, Render};
use reel_dsp::{Frame, Kind};
use reel_tape::live::{LiveConfig, link};

/// The device's output while a loop plays at `bpm`, with each command sent at its seconds.
fn play(bpm: f64, notes: &[u8], events: &[(f32, SeqCmd)], seconds: f32) -> Vec<Frame> {
    let (_panel, audio, _workers) = link(LiveConfig::default());
    let mut m = Machine::new(RATE as f32, audio);
    m.apply(synth(Kind::String).command());
    let mut p = Phrase { kind: SeqKind::NoteLoop, count: notes.len() as u8, ..Phrase::default() };
    p.notes[..notes.len()].copy_from_slice(notes);
    let tempo = SeqCmd::Tempo { bpm, follows_tape: false, midi_clock: false, metronome: 0.0 };
    for c in [tempo, SeqCmd::Phrase(p), SeqCmd::Arm(true)] {
        m.apply(Command::Seq(c));
    }
    let mut out = vec![0.0f32; (seconds * RATE as f32) as usize * 2];
    let mut next = events.iter().peekable();
    for (k, block) in out.chunks_mut(MAX_BLOCK * 2).enumerate() {
        while let Some((_, c)) = next.next_if(|e| e.0 * RATE as f32 <= (k * MAX_BLOCK) as f32) {
            m.apply(Command::Seq(*c));
        }
        m.render(block, 2);
        m.finish(block, 2);
    }
    out.as_chunks::<2>().0.to_vec()
}

const LOOP: [u8; 8] = [57, 60, 64, 67, 69, 67, 64, 60];

pub fn render() -> Vec<Listen> {
    let start = (0.0, SeqCmd::Start(LOOP[0]));
    let split = |rate| play(118.0, &LOOP, &[(0.0, SeqCmd::Click(rate)), (0.05, start.1)], 8.0);
    let steady = play(118.0, &LOOP, &[start], 12.0);
    let mut events = vec![start, (0.2, SeqCmd::Nudge(-3))];
    events.extend([4.0, 5.0, 6.0].map(|t| (t, SeqCmd::Nudge(1))));
    let nudged = play(118.0, &LOOP, &events, 12.0);
    let pair = steady.iter().zip(&nudged).map(|(a, b)| [0.5 * (a[0] + a[1]), 0.5 * (b[0] + b[1])]).collect();
    let file = |name: &str, what: &str, frames| Listen { file: name.into(), what: what.into(), frames };
    vec![
        file(
            "tempo_click_sync_eighths.wav",
            "LOUD LEFT, not for headphones: two even pulses a beat left, the loop in mono right, a note on every pulse and one between",
            split(ClickRate::Eighths),
        ),
        file(
            "tempo_click_sync_sixteenths.wav",
            "LOUD LEFT, not for headphones: four pulses a beat left, one with every note on the right",
            split(ClickRate::Sixteenths),
        ),
        file(
            "tempo_nudge_lines_up.wav",
            "another player left, this one right: the right starts late, and a nudge at 4, 5 and 6 s brings it on to the left, with no click, skipped or doubled note",
            pair,
        ),
    ]
}
