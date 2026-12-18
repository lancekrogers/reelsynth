//! The sequencers and the clock in the callback: notes land on their frames at the tempo,
//! swing, transposition, directions, following the tape and MIDI clock, and the click.

use reel_core::seq::{Direction, Phrase, REST, SeqCmd, SeqKind, Sequencer};
use reel_core::{Command, Machine, Render, Sounds};
use reel_tape::TapeCmd;
use reel_tape::live::{LiveConfig, link};
use rtrb::{Consumer, RingBuffer};

const RATE: f32 = 48_000.0;
/// Frames per sixteenth at 120 BPM and 48 kHz.
const STEP: usize = 6_000;

fn machine() -> (Machine, Consumer<[u8; 3]>) {
    let (_panel, audio, _workers) = link(LiveConfig::default());
    let (tx, rx) = RingBuffer::new(4096);
    let mut m = Machine::new(RATE, audio).with_midi_out(tx);
    m.apply(Sounds::default().synth.slot(0).sound.command());
    (m, rx)
}

fn tempo(bpm: f64) -> Command {
    Command::Seq(SeqCmd::Tempo { bpm, follows_tape: false, midi_clock: false, metronome: 0.0 })
}

fn note_loop(notes: &[u8]) -> Phrase {
    let mut p = Phrase { kind: SeqKind::NoteLoop, count: notes.len() as u8, ..Phrase::default() };
    p.notes[..notes.len()].copy_from_slice(notes);
    p
}

fn start(m: &mut Machine, p: Phrase, root: u8) {
    m.apply(Command::Seq(SeqCmd::Phrase(p)));
    m.apply(Command::Seq(SeqCmd::Arm(true)));
    m.apply(Command::Seq(SeqCmd::Start(root)));
}

/// Renders `frames` in blocks of `block`, returning each note on with the frames rendered when
/// it came: its frame exactly when `block` is 1. A note due on the last frame is included.
fn ons(m: &mut Machine, rx: &mut Consumer<[u8; 3]>, frames: usize, block: usize) -> Vec<(usize, u8)> {
    let mut out = Vec::new();
    let mut buf = vec![0.0; block * 2];
    let mut at = 0;
    let take = |rx: &mut Consumer<[u8; 3]>, at: usize, out: &mut Vec<(usize, u8)>| {
        while let Ok(msg) = rx.pop() {
            if msg[0] == 0x90 {
                out.push((at, msg[1]));
            }
        }
    };
    take(rx, 0, &mut out);
    while at < frames {
        let n = block.min(frames - at);
        m.render(&mut buf[..n * 2], 2);
        at += n;
        take(rx, at, &mut out);
    }
    out
}

#[test]
fn notes_land_on_their_frames_at_120_bpm() {
    let (mut m, mut rx) = machine();
    m.apply(tempo(120.0));
    start(&mut m, note_loop(&[60, 62, REST, 67]), 60);
    let got = ons(&mut m, &mut rx, 8 * STEP + 1, 1);
    let want: Vec<(usize, u8)> =
        [(0, 60), (STEP, 62), (3 * STEP, 67), (4 * STEP, 60), (5 * STEP, 62), (7 * STEP, 67), (8 * STEP, 60)].to_vec();
    assert_eq!(got, want, "a rest keeps its step");
}

#[test]
fn the_sound_is_the_same_whatever_the_block_size() {
    let render = |block: usize| {
        let (mut m, _rx) = machine();
        m.apply(tempo(97.0));
        let mut p = note_loop(&[60, 64, 67, 72, 71]);
        p.swing = 0.37;
        start(&mut m, p, 62);
        let mut all = Vec::new();
        let mut buf = vec![0.0; block * 2];
        while all.len() < 60_000 * 2 {
            m.render(&mut buf, 2);
            all.extend_from_slice(&buf);
        }
        all.truncate(60_000 * 2);
        all
    };
    let one = render(1);
    for block in [64, 333, 512] {
        let other = render(block);
        let worst = one.iter().zip(&other).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(worst < 1e-4, "block {block}: differs by {worst}");
    }
}

#[test]
fn swing_delays_every_second_sixteenth() {
    let (mut m, mut rx) = machine();
    m.apply(tempo(120.0));
    let mut p = note_loop(&[60, 62]);
    p.swing = 1.0;
    start(&mut m, p, 60);
    let got: Vec<usize> = ons(&mut m, &mut rx, 4 * STEP, 1).into_iter().map(|(f, _)| f).collect();
    assert_eq!(got, vec![0, STEP + STEP / 2, 2 * STEP, 3 * STEP + STEP / 2, 4 * STEP]);
}

#[test]
fn the_key_played_transposes_and_c4_plays_as_entered() {
    let (mut m, mut rx) = machine();
    m.apply(tempo(120.0));
    m.apply(Command::Seq(SeqCmd::Phrase(note_loop(&[60, 63, 67]))));
    m.apply(Command::Seq(SeqCmd::Arm(true)));
    m.apply(Command::NoteOn { note: 65, velocity: 1.0 });
    let first: Vec<u8> = ons(&mut m, &mut rx, 3 * STEP - 10, 256).into_iter().map(|(_, n)| n).collect();
    assert_eq!(first, vec![65, 68, 72], "F4 moves it up a fourth");
    m.apply(Command::NoteOn { note: 60, velocity: 1.0 });
    m.apply(Command::NoteOff { note: 65 });
    let next: Vec<u8> = ons(&mut m, &mut rx, 3 * STEP, 256).into_iter().map(|(_, n)| n).collect();
    assert_eq!(next, vec![60, 63, 67], "the newest key held moves it");
    m.apply(Command::NoteOff { note: 60 });
    let mut buf = vec![0.0; 64 * 2];
    m.render(&mut buf, 2);
    assert!(!m.sequencer().playing(), "let go without hold, it stops");
}

#[test]
fn hold_keeps_it_playing_after_the_key_is_let_go() {
    let (mut m, mut rx) = machine();
    let mut p = note_loop(&[60, 62]);
    p.hold = true;
    m.apply(Command::Seq(SeqCmd::Phrase(p)));
    m.apply(Command::Seq(SeqCmd::Arm(true)));
    m.apply(Command::NoteOn { note: 60, velocity: 1.0 });
    m.apply(Command::NoteOff { note: 60 });
    assert_eq!(ons(&mut m, &mut rx, 4 * STEP - 1, 512).len(), 4);
}

#[test]
fn directions_and_triggers_order_the_notes() {
    let mut s = Sequencer::new();
    let run = |s: &mut Sequencer, p: Phrase, steps: usize| {
        let mut notes = Vec::new();
        s.set_phrase(p, &mut |_| {});
        s.start_latched(60, &mut |c| {
            if let Command::NoteOn { note, .. } = c {
                notes.push(note)
            }
        });
        for _ in 1..steps {
            s.advance(1.0, &mut |c| {
                if let Command::NoteOn { note, .. } = c {
                    notes.push(note)
                }
            });
        }
        s.stop(&mut |_| {});
        notes
    };
    let mut p = note_loop(&[60, 62, 64]);
    p.direction = Direction::Reverse;
    assert_eq!(run(&mut s, p, 6), vec![64, 62, 60, 64, 62, 60]);
    let mut steps = Phrase { kind: SeqKind::Steps, length: 4, direction: Direction::Cycle, ..Phrase::default() };
    for (i, n) in [60, 62, 64, 65].into_iter().enumerate() {
        steps.steps[i][0] = n;
    }
    assert_eq!(run(&mut s, steps, 8), vec![60, 62, 64, 65, 64, 62, 60, 62]);
    steps.direction = Direction::Forward;
    steps.length = 3;
    steps.rotate = 1;
    assert_eq!(run(&mut s, steps, 4), vec![60, 62, 64, 60], "length; the note loop's rotation is not the grid's");
    let mut p = note_loop(&[60, 62, 64]);
    p.rotate = 1;
    assert_eq!(run(&mut s, p, 4), vec![62, 64, 60, 62], "rotate");
    let mut p = note_loop(&[60, 62, 64]);
    p.trigger = 1;
    assert_eq!(run(&mut s, p, 6), vec![60, 62, 64], "1 in 2 moves on every second step");
    let mut p = note_loop(&[60, 62, 64, 65]);
    p.direction = Direction::Random;
    let random = run(&mut s, p, 64);
    assert_eq!(random.len(), 64);
    for n in [60, 62, 64, 65] {
        assert!(random.contains(&n), "random reaches every note");
    }
}

#[test]
fn a_step_holds_a_chord() {
    let (mut m, mut rx) = machine();
    let mut p = Phrase { kind: SeqKind::Steps, length: 2, ..Phrase::default() };
    p.steps[0] = [60, 64, 67, REST];
    p.steps[1][0] = 72;
    start(&mut m, p, 60);
    let got = ons(&mut m, &mut rx, STEP, 1);
    assert_eq!(got, vec![(0, 60), (0, 64), (0, 67), (STEP, 72)]);
}

#[test]
fn following_the_tape_moves_the_tempo_with_its_speed() {
    let (mut m, mut rx) = machine();
    m.apply(Command::Seq(SeqCmd::Tempo { bpm: 120.0, follows_tape: true, midi_clock: false, metronome: 0.0 }));
    m.apply(Command::Tape(TapeCmd::Speed(1.5)));
    start(&mut m, note_loop(&[60]), 60);
    let got: Vec<usize> = ons(&mut m, &mut rx, 16_000, 1).into_iter().map(|(f, _)| f).collect();
    assert_eq!(got, vec![0, 4_000, 8_000, 12_000, 16_000]);
    assert!((m.instrument().tempo() - 180.0).abs() < 1e-9, "tempo-following effects hear it too");
}

#[test]
fn midi_clock_moves_the_steps_within_one_block() {
    let (mut m, mut rx) = machine();
    m.apply(Command::Seq(SeqCmd::Tempo { bpm: 90.0, follows_tape: false, midi_clock: true, metronome: 0.0 }));
    start(&mut m, note_loop(&[60, 62]), 60);
    let mut buf = vec![0.0; 1_000 * 2];
    let mut steps_at = Vec::new();
    for pulse in 0..60 {
        m.render(&mut buf, 2);
        while let Ok(msg) = rx.pop() {
            if msg[0] == 0x90 {
                steps_at.push(pulse);
            }
        }
        m.apply(Command::Seq(SeqCmd::Pulse));
        while let Ok(msg) = rx.pop() {
            if msg[0] == 0x90 {
                steps_at.push(pulse + 1);
            }
        }
    }
    assert_eq!(steps_at, vec![1, 7, 13, 19, 25, 31, 37, 43, 49, 55], "the first clock starts it; six to a sixteenth");
    m.render(&mut buf, 2);
    let bpm = m.seq_shared().bpm();
    assert!((bpm - 120.0).abs() < 0.5, "the clock's tempo is measured: {bpm}");
    let on_after = |m: &mut Machine, rx: &mut Consumer<[u8; 3]>, pulses: usize| {
        for _ in 0..pulses {
            m.apply(Command::Seq(SeqCmd::Pulse));
        }
        std::iter::from_fn(|| rx.pop().ok()).any(|x| x[0] == 0x90)
    };
    m.apply(Command::Seq(SeqCmd::Nudge(-3)));
    assert!(!on_after(&mut m, &mut rx, 3), "due on the next clock, nudged back three it waits");
    assert!(on_after(&mut m, &mut rx, 1), "and comes three clocks later");
}

#[test]
fn the_metronome_clicks_on_each_beat_and_only_when_on() {
    let beat = 4 * STEP;
    let render = |metronome: f32| {
        let (mut m, _rx) = machine();
        m.apply(Command::Seq(SeqCmd::Tempo { bpm: 120.0, follows_tape: false, midi_clock: false, metronome }));
        start(&mut m, note_loop(&[60]), 60);
        let mut out = vec![0.0; (2 * beat + 2_000) * 2];
        m.render(&mut out, 2);
        out
    };
    let (on, off) = (render(1.0), render(0.0));
    let click: Vec<f32> = on.iter().zip(&off).map(|(a, b)| a - b).collect();
    let at = |f: usize| click[f * 2..(f + 400) * 2].iter().fold(0.0f32, |a, x| a.max(x.abs()));
    assert!(at(0) > 0.1 && at(beat) > 0.1 && at(2 * beat) > 0.1, "a click on each beat");
    assert!(at(beat / 2) < 1e-6 && at(beat - 500) < 1e-6, "nothing between beats");
    assert!(click[..2 * beat * 2].iter().take(beat * 2 - 2).skip(1_440 * 2).all(|x| x.abs() < 1e-6));
}

#[test]
fn a_key_held_across_the_sequencer_turning_on_or_off_never_hangs() {
    let (mut m, mut rx) = machine();
    m.apply(Command::Seq(SeqCmd::Phrase(note_loop(&[60, 62]))));
    m.apply(Command::NoteOn { note: 64, velocity: 1.0 });
    m.apply(Command::Seq(SeqCmd::Arm(true)));
    m.apply(Command::NoteOff { note: 64 });
    let mut msgs = Vec::new();
    while let Ok(x) = rx.pop() {
        msgs.push(x);
    }
    assert_eq!(msgs, vec![[0x90, 64, 127], [0x80, 64, 0]], "the key's own note ends");
    m.apply(Command::NoteOn { note: 67, velocity: 1.0 });
    m.apply(Command::Seq(SeqCmd::Arm(false)));
    m.apply(Command::NoteOff { note: 67 });
    let mut out = vec![0.0; 48_000 * 2];
    m.render(&mut out, 2);
    m.render(&mut out, 2);
    assert_eq!(m.instrument().active_voices(), 0, "nothing left sounding");
}

#[test]
fn the_clock_tempo_is_right_when_several_clocks_share_a_block() {
    for (frames_per_clock, block, bpm) in
        [(500.0, 1024, 240.0), (1000.0, 1024, 120.0), (500.0, 2048, 240.0), (937.5, 256, 128.0)]
    {
        let (mut m, _rx) = machine();
        m.apply(Command::Seq(SeqCmd::Tempo { bpm: 90.0, follows_tape: false, midi_clock: true, metronome: 0.0 }));
        let mut buf = vec![0.0; block * 2];
        let mut due = 0.0f64;
        let mut at = 0usize;
        while at < 4 * 48_000 {
            while due < (at + block) as f64 {
                m.apply(Command::Seq(SeqCmd::Pulse));
                due += frames_per_clock;
            }
            m.render(&mut buf, 2);
            at += block;
        }
        let got = m.seq_shared().bpm();
        assert!((got - bpm).abs() < bpm * 0.03, "{bpm} BPM in blocks of {block}: shown {got}");
    }
}

#[test]
fn sliding_to_another_key_moves_the_sequence_without_restarting_it() {
    let (mut m, mut rx) = machine();
    m.apply(Command::Seq(SeqCmd::Phrase(note_loop(&[60, 62, 64, 65]))));
    m.apply(Command::Seq(SeqCmd::Arm(true)));
    m.apply(Command::NoteOn { note: 60, velocity: 1.0 });
    let first: Vec<u8> = ons(&mut m, &mut rx, 2 * STEP - 1, 1).into_iter().map(|(_, n)| n).collect();
    assert_eq!(first, vec![60, 62]);
    m.apply(Command::NoteOff { note: 60 });
    m.apply(Command::NoteOn { note: 67, velocity: 1.0 });
    let next: Vec<u8> = ons(&mut m, &mut rx, 2 * STEP, 1).into_iter().map(|(_, n)| n).collect();
    assert_eq!(next, vec![71, 72], "it goes on from the third note, a fifth up");
}

#[test]
fn midi_continue_goes_on_from_where_stop_left_it_and_start_begins_again() {
    let (mut m, mut rx) = machine();
    m.apply(Command::Seq(SeqCmd::Tempo { bpm: 120.0, follows_tape: false, midi_clock: true, metronome: 0.0 }));
    start(&mut m, note_loop(&[60, 62, 64, 65]), 60);
    let mut buf = vec![0.0; 64 * 2];
    let mut pulses = |m: &mut Machine, rx: &mut Consumer<[u8; 3]>, n: usize| {
        let mut ons = Vec::new();
        for _ in 0..n {
            m.apply(Command::Seq(SeqCmd::Pulse));
            m.render(&mut buf, 2);
            ons.extend(std::iter::from_fn(|| rx.pop().ok()).filter(|x| x[0] == 0x90).map(|x| x[1]));
        }
        ons
    };
    assert_eq!(pulses(&mut m, &mut rx, 9), vec![60, 62], "two steps in");
    m.apply(Command::Seq(SeqCmd::ClockStop));
    assert!(!m.sequencer().playing());
    assert_eq!(pulses(&mut m, &mut rx, 12), Vec::<u8>::new(), "clocks while stopped play nothing");
    m.apply(Command::Seq(SeqCmd::ClockContinue));
    assert!(m.sequencer().playing(), "continue plays again");
    assert_eq!(pulses(&mut m, &mut rx, 10), vec![64, 65], "and goes on with the third note, on the same clock grid");
    m.apply(Command::Seq(SeqCmd::ClockStart));
    assert_eq!(pulses(&mut m, &mut rx, 1), vec![60], "start begins from the first note");
    m.apply(Command::Seq(SeqCmd::Stop));
    m.apply(Command::Seq(SeqCmd::ClockContinue));
    assert!(!m.sequencer().playing(), "a stop from the panel is not resumed by a continue");
}

fn rolling_tape(metronome: f32, from: f64, reverse: bool) -> Vec<f32> {
    let (panel, audio, mut workers) = link(LiveConfig::default());
    let mut m = Machine::new(RATE, audio);
    let tracks = std::sync::Arc::new(vec![reel_tape::Track::default(); reel_tape::TRACKS]);
    panel.set_tape(std::sync::Arc::new(reel_tape::MemStore::new()), tracks, 10 * reel_tape::RATE as i64, None);
    while workers.pump() {}
    m.render(&mut [0.0; 2], 2);
    m.apply(Command::Seq(SeqCmd::Tempo { bpm: 120.0, follows_tape: false, midi_clock: false, metronome }));
    m.apply(Command::Tape(TapeCmd::Locate(from)));
    m.apply(Command::Tape(TapeCmd::Play { reverse }));
    let mut out = vec![0.0; 60_000 * 2];
    for chunk in out.chunks_mut(256 * 2) {
        workers.pump();
        m.render(chunk, 2);
    }
    out
}

fn click_onsets(on: &[f32], off: &[f32]) -> Vec<usize> {
    let d: Vec<f32> = on.iter().zip(off).step_by(2).map(|(a, b)| a - b).collect();
    let mut at = Vec::new();
    let mut quiet = 2_000;
    // A click starts at phase zero, so its first sample is silent.
    for (i, x) in d.iter().enumerate() {
        if x.abs() > 1e-6 {
            if quiet >= 2_000 {
                at.push(i - 1);
            }
            quiet = 0;
        } else {
            quiet += 1;
        }
    }
    at
}

#[test]
fn with_the_tape_rolling_the_metronome_clicks_on_the_tapes_beats() {
    let beat = 22_050.0;
    let forward = click_onsets(&rolling_tape(1.0, beat / 2.0, false), &rolling_tape(0.0, beat / 2.0, false));
    let near = |got: &[usize], want: &[usize]| {
        got.len() >= want.len() && got.iter().zip(want).all(|(g, w)| g.abs_diff(*w) <= 1)
    };
    assert!(
        near(&forward, &[12_000, 36_000]),
        "half a beat in, the first click waits for the tape's next beat: {forward:?}"
    );
    let back = click_onsets(&rolling_tape(1.0, 1.5 * beat, true), &rolling_tape(0.0, 1.5 * beat, true));
    assert!(near(&back, &[12_000, 36_000]), "backwards it clicks where the head crosses each beat: {back:?}");
    let from_bar = click_onsets(&rolling_tape(1.0, 0.0, false), &rolling_tape(0.0, 0.0, false));
    assert!(
        near(&from_bar, &[0, 24_000, 48_000]),
        "from the start of the tape the first click is at once: {from_bar:?}"
    );
}
