//! The arpeggiator, the note latch, and the note loop's note value and manual mode and the
//! grid's played section: every note on and off asserted on its frame at 120 BPM.

use reel_core::seq::{
    ARP_MAX, Arp, ArpOrder, ArpTrigger, Gaps, Latch, NOTE_VALUES, Phrase, SeqCmd, SeqKind, arp_notes,
};
use reel_core::{Command, Machine, Render, Sounds};
use reel_tape::live::{LiveConfig, link};
use rtrb::{Consumer, RingBuffer};

const RATE: f32 = 48_000.0;
/// Frames per sixteenth at 120 BPM and 48 kHz; a MIDI clock is a sixth of it.
const STEP: usize = 6_000;
const TICK: usize = STEP / 6;

fn machine() -> (Machine, Consumer<[u8; 3]>) {
    let (_panel, audio, _workers) = link(LiveConfig::default());
    let (tx, rx) = RingBuffer::new(8192);
    let mut m = Machine::new(RATE, audio).with_midi_out(tx);
    m.apply(Sounds::default().synth.slot(0).sound.command());
    m.apply(Command::Seq(SeqCmd::Tempo { bpm: 120.0, follows_tape: false, midi_clock: false, metronome: 0.0 }));
    (m, rx)
}

fn arp(f: impl FnOnce(&mut Arp)) -> Phrase {
    let mut p = Phrase { kind: SeqKind::Arp, ..Phrase::default() };
    f(&mut p.arp);
    p
}

fn latch(f: impl FnOnce(&mut Latch)) -> Phrase {
    let mut p = Phrase { kind: SeqKind::Latch, ..Phrase::default() };
    f(&mut p.latch);
    p
}

fn arm(m: &mut Machine, p: Phrase) {
    m.apply(Command::Seq(SeqCmd::Phrase(p)));
    m.apply(Command::Seq(SeqCmd::Arm(true)));
}

fn down(m: &mut Machine, notes: &[u8]) {
    for n in notes {
        m.apply(Command::NoteOn { note: *n, velocity: 0.8 });
    }
}

fn up(m: &mut Machine, notes: &[u8]) {
    for n in notes {
        m.apply(Command::NoteOff { note: *n });
    }
}

/// Renders `frames` frame by frame; every MIDI message with the frame it came on (frames
/// rendered before it), as (frame, note, on).
fn run(m: &mut Machine, rx: &mut Consumer<[u8; 3]>, from: usize, frames: usize) -> Vec<(usize, u8, bool)> {
    let mut out = Vec::new();
    let mut buf = [0.0f32; 2];
    let take = |rx: &mut Consumer<[u8; 3]>, at: usize, out: &mut Vec<(usize, u8, bool)>| {
        while let Ok(msg) = rx.pop() {
            out.push((at, msg[1], msg[0] == 0x90));
        }
    };
    take(rx, from, &mut out);
    for i in 0..frames {
        m.render(&mut buf, 2);
        take(rx, from + i + 1, &mut out);
    }
    out
}

fn ons(events: &[(usize, u8, bool)]) -> Vec<(usize, u8)> {
    events.iter().filter(|e| e.2).map(|e| (e.0, e.1)).collect()
}

/// `run` sees what a render plays once its frame is out, and the arpeggiator starts at the
/// start of a render: its first note after a key reads one frame later than the key.
const FIRST: usize = 1;

/// The same notes on the same frames.
fn same(got: &[(usize, u8)], want: &[(usize, u8)], what: &str) {
    assert_eq!(got, want, "{what}");
}

fn notes(events: &[(usize, u8, bool)]) -> Vec<u8> {
    events.iter().filter(|e| e.2).map(|e| e.1).collect()
}

#[test]
fn the_arpeggiator_plays_the_keys_held_up_on_sixteenths() {
    let (mut m, mut rx) = machine();
    arm(&mut m, arp(|_| {}));
    down(&mut m, &[67, 60, 64]);
    let got = run(&mut m, &mut rx, 0, 4 * STEP + 1);
    let want = [(FIRST, 60), (STEP, 64), (2 * STEP, 67), (3 * STEP, 60), (4 * STEP, 64)];
    same(&ons(&got), &want, "up from the lowest key, one each sixteenth");
    let offs: Vec<(usize, u8)> = got.iter().filter(|e| !e.2).map(|e| (e.0, e.1)).collect();
    let half = [(3 * TICK, 60), (STEP + 3 * TICK, 64), (2 * STEP + 3 * TICK, 67), (3 * STEP + 3 * TICK, 60)];
    same(&offs, &half, "three clocks long by default");
}

#[test]
fn the_note_value_sets_the_spacing() {
    for (value, frames) in [(0, 4 * STEP), (1, 2 * STEP), (2, 8_000), (3, STEP), (4, 4_000), (5, STEP / 2)] {
        let (mut m, mut rx) = machine();
        arm(&mut m, arp(|a| a.value = value));
        down(&mut m, &[60, 62]);
        let got = ons(&run(&mut m, &mut rx, 0, 2 * frames + 1));
        same(&got, &[(FIRST, 60), (frames, 62), (2 * frames, 60)], NOTE_VALUES[value as usize].0);
    }
}

#[test]
fn the_order_and_octaves_shape_the_pattern() {
    let seq = |keys: &[u8], order: ArpOrder, octaves: u8| {
        let mut out = [0u8; ARP_MAX];
        let a = Arp { order, octaves, ..Arp::default() };
        let n = arp_notes(keys, &a, &mut out);
        out[..n].to_vec()
    };
    let keys = [64, 60, 67];
    assert_eq!(seq(&keys, ArpOrder::Up, 1), [60, 64, 67]);
    assert_eq!(seq(&keys, ArpOrder::Down, 1), [67, 64, 60]);
    assert_eq!(seq(&keys, ArpOrder::UpDown, 1), [60, 64, 67, 64], "the top and bottom are not repeated");
    assert_eq!(seq(&keys, ArpOrder::AsPlayed, 1), [64, 60, 67]);
    assert_eq!(seq(&keys, ArpOrder::Up, 2), [60, 64, 67, 72, 76, 79]);
    assert_eq!(seq(&keys, ArpOrder::Down, 2), [79, 76, 72, 67, 64, 60]);
    assert_eq!(seq(&[60, 64], ArpOrder::UpDown, 2), [60, 64, 72, 76, 72, 64]);
    assert_eq!(seq(&[120, 60], ArpOrder::Up, 2), [60, 120, 72], "notes above 127 are left out");

    let (mut m, mut rx) = machine();
    arm(&mut m, arp(|a| (a.order, a.octaves) = (ArpOrder::Chord, 2)));
    down(&mut m, &[60, 64]);
    let got = ons(&run(&mut m, &mut rx, 0, 2 * STEP + 1));
    let want = [(FIRST, 60), (FIRST, 64), (STEP, 72), (STEP, 76), (2 * STEP, 60), (2 * STEP, 64)];
    same(&got, &want, "chord: every key together, an octave up each step");
    let (mut m, mut rx) = machine();
    arm(&mut m, arp(|a| a.order = ArpOrder::Random));
    down(&mut m, &[60, 62, 64, 65]);
    let random = notes(&run(&mut m, &mut rx, 0, 40 * STEP - 1));
    assert_eq!(random.len(), 40);
    assert!([60, 62, 64, 65].iter().all(|n| random.contains(n)), "random reaches every key: {random:?}");
}

#[test]
fn the_note_length_runs_from_one_clock_to_sixty_four() {
    for gate in [1u8, 6, 9, 64] {
        let (mut m, mut rx) = machine();
        arm(&mut m, arp(|a| (a.gate, a.value) = (gate, 0)));
        down(&mut m, &[60]);
        let got = run(&mut m, &mut rx, 0, 4 * STEP - 1);
        let off: Vec<(usize, u8)> = got.iter().filter(|e| !e.2).map(|e| (e.0, e.1)).collect();
        if gate == 64 {
            assert!(off.is_empty(), "64 clocks is longer than the quarter note it plays on: {got:?}");
            let more = run(&mut m, &mut rx, 4 * STEP - 1, 1);
            let want = vec![(4 * STEP, 60, false), (4 * STEP, 60, true)];
            assert_eq!(more, want, "the same note again ends the one sounding first");
        } else {
            same(&off, &[(gate as usize * TICK, 60)], &format!("{gate} clocks"));
        }
    }
}

#[test]
fn rests_and_skips_leave_out_every_nth_step() {
    let (mut m, mut rx) = machine();
    arm(&mut m, arp(|a| a.gaps = Gaps::Rest(2)));
    down(&mut m, &[60, 62, 64]);
    let got = ons(&run(&mut m, &mut rx, 0, 5 * STEP + 1));
    same(&got, &[(FIRST, 60), (2 * STEP, 62), (4 * STEP, 64)], "a rest on every second step; the notes wait");
    let (mut m, mut rx) = machine();
    arm(&mut m, arp(|a| a.gaps = Gaps::Skip(3)));
    down(&mut m, &[60, 62, 64, 65]);
    let got = ons(&run(&mut m, &mut rx, 0, 5 * STEP + 1));
    let want = [(FIRST, 60), (STEP, 62), (2 * STEP, 65), (3 * STEP, 60), (4 * STEP, 62), (5 * STEP, 65)];
    same(&got, &want, "every third step passes over a note and plays the next");
}

#[test]
fn swing_delays_every_second_note() {
    let (mut m, mut rx) = machine();
    arm(&mut m, arp(|a| (a.swing, a.value) = (0.5, 1)));
    down(&mut m, &[60, 62]);
    let got = ons(&run(&mut m, &mut rx, 0, 4 * STEP + 1));
    same(&got, &[(FIRST, 60), (2 * STEP + STEP / 2, 62), (4 * STEP, 60)], "half an eighth's half late");
}

#[test]
fn trigger_modes_decide_when_it_starts_again() {
    let play = |trigger: ArpTrigger| {
        let (mut m, mut rx) = machine();
        arm(&mut m, arp(|a| a.trigger = trigger));
        down(&mut m, &[60]);
        let mut got = run(&mut m, &mut rx, 0, STEP + 1500);
        down(&mut m, &[64]);
        got.extend(run(&mut m, &mut rx, STEP + 1500, 2 * STEP));
        up(&mut m, &[60, 64]);
        got.extend(run(&mut m, &mut rx, 3 * STEP + 1500, STEP));
        down(&mut m, &[67]);
        got.extend(run(&mut m, &mut rx, 4 * STEP + 1500, 2 * STEP - 1));
        ons(&got)
    };
    let s = STEP;
    let run_on = [(FIRST, 60), (s, 60), (2 * s, 60), (3 * s, 64), (4 * s + 1500 + FIRST, 67), (5 * s + 1500, 67)];
    same(&play(ArpTrigger::Free), &run_on, "free: a key added joins without starting again");
    same(
        &play(ArpTrigger::EachKey),
        &[
            (FIRST, 60),
            (s, 60),
            (s + 1500 + FIRST, 60),
            (2 * s + 1500, 64),
            (3 * s + 1500, 60),
            (4 * s + 1500 + FIRST, 67),
            (5 * s + 1500, 67),
        ],
        "each key: the second key starts it again from the first note at once",
    );
    same(&play(ArpTrigger::NewChord), &run_on, "new chord: a key added to the chord does not start it again");
    same(
        &play(ArpTrigger::Once),
        &[(FIRST, 60), (4 * s + 1500 + FIRST, 67)],
        "once: one pass through the chord, then silence until a new one",
    );
    same(
        &play(ArpTrigger::KeySteps),
        &[(0, 60), (s + 1500, 64), (4 * s + 1500, 67)],
        "key steps: no clock, every key plays the next note",
    );
}

#[test]
fn once_counts_keys_that_join_during_the_first_note() {
    let (mut m, mut rx) = machine();
    arm(&mut m, arp(|a| a.trigger = ArpTrigger::Once));
    down(&mut m, &[60]);
    let mut got = run(&mut m, &mut rx, 0, 500);
    down(&mut m, &[64, 67]);
    got.extend(run(&mut m, &mut rx, 500, 5 * STEP));
    same(&ons(&got), &[(FIRST, 60), (STEP, 64), (2 * STEP, 67)], "a chord rolled in plays every key once");
}

#[test]
fn hold_keeps_the_chord_until_a_new_one_is_played() {
    let (mut m, mut rx) = machine();
    arm(&mut m, arp(|a| a.hold = true));
    down(&mut m, &[60, 64]);
    up(&mut m, &[60, 64]);
    let got = ons(&run(&mut m, &mut rx, 0, 3 * STEP + 1));
    same(&got, &[(FIRST, 60), (STEP, 64), (2 * STEP, 60), (3 * STEP, 64)], "it plays on after the keys let go");
    down(&mut m, &[62]);
    let got = notes(&run(&mut m, &mut rx, 0, 3 * STEP));
    assert_eq!(got, vec![62, 62, 62], "a key after a full release is a new chord");
    m.apply(Command::Seq(SeqCmd::Phrase(arp(|a| a.hold = false))));
    up(&mut m, &[62]);
    run(&mut m, &mut rx, 0, STEP);
    assert!(!m.sequencer().playing(), "hold off and no keys: it stops");
}

#[test]
fn without_hold_it_stops_when_the_keys_are_let_go_and_leaves_nothing_sounding() {
    let (mut m, mut rx) = machine();
    arm(&mut m, arp(|a| a.gate = 64));
    down(&mut m, &[60, 64]);
    run(&mut m, &mut rx, 0, STEP);
    up(&mut m, &[60]);
    let got = notes(&run(&mut m, &mut rx, 0, 2 * STEP + 1));
    assert_eq!(got, vec![64, 64], "the key let go leaves the pattern");
    up(&mut m, &[64]);
    let mut buf = vec![0.0; 48_000 * 2];
    m.render(&mut buf, 2);
    assert!(!m.sequencer().playing());
    m.render(&mut buf, 2);
    assert_eq!(m.instrument().active_voices(), 0, "nothing left sounding");
}

#[test]
fn more_keys_than_fingers_and_hold_switched_off_leave_nothing_playing() {
    for n in [9u8, 16, 20] {
        let (mut m, mut rx) = machine();
        arm(&mut m, arp(|_| {}));
        let keys: Vec<u8> = (48..48 + n).collect();
        down(&mut m, &keys);
        run(&mut m, &mut rx, 0, 2 * STEP);
        up(&mut m, &keys);
        run(&mut m, &mut rx, 0, STEP);
        assert!(!m.sequencer().playing(), "{n} keys down and up");
        assert!(m.seq_shared().keys().is_empty(), "{n} keys");
    }
    let (mut m, mut rx) = machine();
    arm(&mut m, arp(|a| a.hold = true));
    down(&mut m, &[60, 64]);
    up(&mut m, &[64]);
    run(&mut m, &mut rx, 0, STEP);
    m.apply(Command::Seq(SeqCmd::Phrase(arp(|_| {}))));
    assert_eq!(m.seq_shared().keys(), vec![60], "hold off: only the key still down plays on");
    up(&mut m, &[60]);
    run(&mut m, &mut rx, 0, STEP);
    assert!(!m.sequencer().playing());
}

#[test]
fn on_midi_clock_it_waits_for_the_first_pulse_and_continues_where_it_stopped() {
    let (mut m, mut rx) = machine();
    m.apply(Command::Seq(SeqCmd::Tempo { bpm: 120.0, follows_tape: false, midi_clock: true, metronome: 0.0 }));
    arm(&mut m, arp(|_| {}));
    down(&mut m, &[60, 64, 67]);
    assert!(run(&mut m, &mut rx, 0, STEP).is_empty(), "no clock, no note");
    let pulses = |m: &mut Machine, rx: &mut Consumer<[u8; 3]>, n: usize| {
        let mut on = Vec::new();
        for i in 0..n {
            m.apply(Command::Seq(SeqCmd::Pulse));
            on.extend(ons(&run(m, rx, 0, 10)).into_iter().map(|e| (i, e.1)));
        }
        on
    };
    assert_eq!(pulses(&mut m, &mut rx, 7), vec![(0, 60), (6, 64)], "the first pulse, then every sixth");
    m.apply(Command::Seq(SeqCmd::ClockStop));
    assert!(pulses(&mut m, &mut rx, 12).is_empty(), "stopped");
    m.apply(Command::Seq(SeqCmd::ClockContinue));
    assert_eq!(pulses(&mut m, &mut rx, 6), vec![(5, 67)], "it goes on with the next note");
    m.apply(Command::Seq(SeqCmd::ClockStart));
    assert_eq!(pulses(&mut m, &mut rx, 1), vec![(0, 60)], "start plays from the first");
}

#[test]
fn the_arpeggiator_is_the_same_whatever_the_block_size() {
    let render = |block: usize| {
        let (mut m, _rx) = machine();
        m.apply(Command::Seq(SeqCmd::Tempo { bpm: 97.0, follows_tape: false, midi_clock: false, metronome: 0.0 }));
        arm(&mut m, arp(|a| (a.order, a.octaves, a.swing, a.value, a.gate) = (ArpOrder::UpDown, 2, 0.37, 4, 5)));
        down(&mut m, &[60, 63, 67]);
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
        let worst = one.iter().zip(&render(block)).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(worst < 1e-4, "block {block}: differs by {worst}");
    }
}

#[test]
fn the_latch_keeps_keys_on_and_plays_keys_below_the_split_as_usual() {
    let (mut m, mut rx) = machine();
    arm(&mut m, latch(|l| (l.split, l.hold) = (60, true)));
    down(&mut m, &[64, 67]);
    up(&mut m, &[64, 67]);
    down(&mut m, &[48]);
    up(&mut m, &[48]);
    let got = run(&mut m, &mut rx, 0, STEP);
    assert_eq!(got, vec![(0, 64, true), (0, 67, true), (0, 48, true), (0, 48, false)], "C3 is below the split");
    assert_eq!(m.seq_shared().keys(), vec![64, 67]);
    down(&mut m, &[64]);
    assert_eq!(run(&mut m, &mut rx, 0, 1), vec![(0, 64, false)], "a latched key pressed again lets go of it");
    m.apply(Command::Seq(SeqCmd::Phrase(latch(|l| (l.split, l.hold, l.transpose) = (60, true, 5)))));
    let got = run(&mut m, &mut rx, 0, 1);
    assert_eq!(got, vec![(0, 67, false), (0, 72, true)], "transpose moves what is held, a fourth up");
    down(&mut m, &[62]);
    assert_eq!(run(&mut m, &mut rx, 0, 1), vec![(0, 67, true)], "and what is latched next");
    m.apply(Command::Seq(SeqCmd::Clear));
    let mut cleared: Vec<(u8, bool)> = run(&mut m, &mut rx, 0, 1).into_iter().map(|e| (e.1, e.2)).collect();
    cleared.sort();
    assert_eq!(cleared, vec![(67, false), (72, false)], "clear lets go of every latched note");
    assert!(m.seq_shared().keys().is_empty() && !m.sequencer().playing());
}

#[test]
fn one_voice_keeps_the_newest_and_hold_off_lets_go_with_the_keys() {
    let (mut m, mut rx) = machine();
    arm(&mut m, latch(|l| (l.mono, l.hold) = (true, true)));
    down(&mut m, &[60]);
    up(&mut m, &[60]);
    down(&mut m, &[65]);
    let got = run(&mut m, &mut rx, 0, 1);
    assert_eq!(got, vec![(0, 60, true), (0, 60, false), (0, 65, true)], "mono: the new key takes over");
    let (mut m, mut rx) = machine();
    arm(&mut m, latch(|l| l.hold = false));
    down(&mut m, &[60, 64]);
    up(&mut m, &[60]);
    assert_eq!(run(&mut m, &mut rx, 0, 1), vec![(0, 60, true), (0, 64, true)], "kept while a key is held");
    up(&mut m, &[64]);
    let mut got: Vec<(u8, bool)> = run(&mut m, &mut rx, 0, 1).into_iter().map(|e| (e.1, e.2)).collect();
    got.sort();
    assert_eq!(got, vec![(60, false), (64, false)], "the last key let go lets go of them all");
}

#[test]
fn the_note_value_moves_the_note_loop_from_its_next_step() {
    let (mut m, mut rx) = machine();
    let mut p = Phrase { kind: SeqKind::NoteLoop, count: 2, ..Phrase::default() };
    p.notes[..2].copy_from_slice(&[60, 62]);
    arm(&mut m, p);
    m.apply(Command::Seq(SeqCmd::Start(60)));
    let mut got = ons(&run(&mut m, &mut rx, 0, STEP + 100));
    m.apply(Command::Seq(SeqCmd::Phrase(Phrase { value: 1, ..p })));
    got.extend(ons(&run(&mut m, &mut rx, STEP + 100, 5 * STEP)));
    assert_eq!(got, vec![(0, 60), (STEP, 62), (2 * STEP, 60), (4 * STEP, 62), (6 * STEP, 60)], "eighths from step 3");
}

#[test]
fn in_manual_mode_each_key_plays_the_next_note_from_that_key() {
    let (mut m, mut rx) = machine();
    let mut p = Phrase { kind: SeqKind::NoteLoop, count: 3, manual: true, ..Phrase::default() };
    p.notes[..3].copy_from_slice(&[60, 64, 67]);
    arm(&mut m, p);
    m.apply(Command::Seq(SeqCmd::Start(60)));
    assert!(run(&mut m, &mut rx, 0, 2 * STEP).is_empty(), "nothing plays on the tempo");
    down(&mut m, &[60]);
    let a = run(&mut m, &mut rx, 0, 3 * STEP);
    up(&mut m, &[60]);
    down(&mut m, &[62]);
    let b = run(&mut m, &mut rx, 0, 1);
    up(&mut m, &[62]);
    let c = run(&mut m, &mut rx, 0, 1);
    assert_eq!(a, vec![(0, 60, true)], "the note lasts while the key is held");
    assert_eq!(b, vec![(0, 60, false), (0, 66, true)], "D4 plays the second note a step up");
    assert_eq!(c, vec![(0, 66, false)]);
    run(&mut m, &mut rx, 0, 2 * STEP);
    down(&mut m, &[60]);
    assert_eq!(run(&mut m, &mut rx, 0, 1), vec![(0, 67, true)], "after a pause it goes on with the third");
    up(&mut m, &[60]);
    down(&mut m, &[60]);
    assert_eq!(run(&mut m, &mut rx, 0, 1), vec![(0, 67, false), (0, 60, true)], "then round to the first");
}

#[test]
fn the_grid_plays_the_section_from_its_start() {
    let (mut m, mut rx) = machine();
    let mut p = Phrase { kind: SeqKind::Steps, length: 3, start: 14, ..Phrase::default() };
    for (i, n) in [(14, 60), (15, 62), (0, 64), (1, 65)] {
        p.steps[i][0] = n;
    }
    arm(&mut m, p);
    m.apply(Command::Seq(SeqCmd::Start(60)));
    let got = ons(&run(&mut m, &mut rx, 0, 3 * STEP + 1));
    assert_eq!(got, vec![(0, 60), (STEP, 62), (2 * STEP, 64), (3 * STEP, 60)], "steps 15, 16 and 1");
    assert_eq!(m.seq_shared().at(), Some(14));
}

#[test]
fn turning_any_kind_off_with_notes_sounding_leaves_none() {
    let mut loop_ = Phrase { kind: SeqKind::NoteLoop, count: 1, manual: true, ..Phrase::default() };
    loop_.notes[0] = 60;
    for p in [arp(|a| (a.gate, a.hold) = (64, true)), latch(|l| l.hold = true), loop_] {
        let (mut m, _rx) = machine();
        arm(&mut m, p);
        down(&mut m, &[62, 65]);
        let mut buf = vec![0.0; 4_800 * 2];
        m.render(&mut buf, 2);
        assert!(m.instrument().active_voices() > 0, "{:?} sounds", p.kind);
        m.apply(Command::Seq(SeqCmd::Arm(false)));
        up(&mut m, &[62, 65]);
        let mut buf = vec![0.0; 48_000 * 2];
        m.render(&mut buf, 2);
        m.render(&mut buf, 2);
        assert_eq!(m.instrument().active_voices(), 0, "{:?}: nothing left sounding", p.kind);
    }
}
