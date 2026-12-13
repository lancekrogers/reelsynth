//! What the audio callback costs on this machine. Run with `just cost`; the numbers are
//! printed, and only a loose ceiling is asserted.

use reel_audio::NullBackend;
use reel_core::{Command, EffectKind, Machine, ModKind, Module, Sounds, Voice};
use reel_dsp::PlayMode;
use reel_tape::live::{LiveConfig, link};
use std::hint::black_box;
use std::time::Instant;

const RATE: u32 = 48_000;
const BLOCK: usize = 256;
const SECONDS: usize = 10;

fn voice() -> Voice {
    match Sounds::default().synth.slot(0).sound.command() {
        Command::Sound(mut v) => {
            v.play.mode = PlayMode::Poly;
            v
        }
        _ => unreachable!(),
    }
}

/// Seconds of one core per second of audio through the whole callback (keys, effect,
/// modulator and an idle tape), eight notes held and one changing every quarter second, after a
/// second of warming up.
fn cost(v: Voice) -> f64 {
    cost_with(v, &[])
}

fn cost_with(v: Voice, first: &[Command]) -> f64 {
    let (_panel, audio, _workers) = link(LiveConfig::default());
    let (mut tx, mut backend) = NullBackend::new(Machine::new(RATE as f32, audio), 2, RATE);
    tx.ui.send(Command::Sound(v));
    for c in first {
        tx.ui.send(*c);
    }
    for i in 0..7u8 {
        tx.ui.send(Command::NoteOn { note: 48 + 3 * i, velocity: 0.8 });
    }
    let mut out = vec![0.0f32; BLOCK * 2];
    let mut play = |backend: &mut NullBackend<Machine>, tx: &mut reel_audio::Senders<Command>, b: usize| {
        if b.is_multiple_of(47) {
            let note = 72 + (b / 47 % 12) as u8;
            tx.ui.send(Command::NoteOff { note: if note == 72 { 83 } else { note - 1 } });
            tx.ui.send(Command::NoteOn { note, velocity: 0.7 });
        }
        backend.pull_into(&mut out);
        black_box(&out);
    };
    let per_second = RATE as usize / BLOCK;
    for b in 0..per_second {
        play(&mut backend, &mut tx, b);
    }
    let t = Instant::now();
    for b in 0..SECONDS * per_second {
        play(&mut backend, &mut tx, b);
    }
    t.elapsed().as_secs_f64() / SECONDS as f64
}

#[test]
#[ignore = "timing; run with just cost"]
fn the_callback_cost_with_effects_and_modulators() {
    let base = voice();
    let dry = cost(base);
    println!("8 voices FM, no effect or modulator: {:.2}% of one core", dry * 100.0);
    let mut one = base;
    one.effect = Module { on: true, ..Module::off(EffectKind::Reverb) };
    one.modulator = Module { on: true, ..Module::off(ModKind::Tremolo) };
    one.play.mode = PlayMode::Mono;
    println!("1 voice FM, Reverb and Tremolo: {:.2}% of one core", cost(one) * 100.0);
    let mut worst = dry;
    for e in EffectKind::ALL {
        for m in ModKind::ALL {
            let mut v = base;
            v.effect = Module { on: true, ..Module::off(e) };
            v.modulator = Module { on: true, ..Module::off(m) };
            let c = cost(v);
            worst = worst.max(c);
            println!("8 voices FM, {e:?} and {m:?}, {:.2}% of one core", c * 100.0);
        }
    }
    assert!(worst < 0.5, "the callback takes {:.0}% of a core", worst * 100.0);
}

#[test]
#[ignore = "timing; run with just cost"]
fn the_callback_cost_with_a_sequencer_running() {
    use reel_core::seq::{Phrase, SeqCmd, SeqKind};
    let mut v = voice();
    v.effect = Module { on: true, ..Module::off(EffectKind::Reverb) };
    v.modulator = Module { on: true, ..Module::off(ModKind::Tremolo) };
    let mut grid = Phrase { kind: SeqKind::Steps, length: 16, swing: 0.3, hold: true, ..Phrase::default() };
    for (i, s) in grid.steps.iter_mut().enumerate() {
        *s = [48 + i as u8, 55 + i as u8, 60 + i as u8, 64 + i as u8];
    }
    let seq = [
        Command::Seq(SeqCmd::Tempo { bpm: 180.0, follows_tape: false, midi_clock: false, metronome: 0.8 }),
        Command::Seq(SeqCmd::Phrase(grid)),
        Command::Seq(SeqCmd::Arm(true)),
        Command::Seq(SeqCmd::Start(60)),
    ];
    let c = cost_with(v, &seq);
    println!(
        "16-step grid of 4-note chords at 180 BPM, swing, click, Reverb and Tremolo: {:.2}% of one core",
        c * 100.0
    );
    assert!(c < 0.5, "the callback takes {:.0}% of a core", c * 100.0);
}
