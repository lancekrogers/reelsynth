mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::sequencer::{from_text, phrase, to_text};
use reel_app::panel::{Action, Control, Mode, Source};
use reel_audio::MidiEvent;
use reel_core::seq::{REST, SeqKind};

fn key(m: &mut reel_app::panel::Model, k: i32) {
    m.act(Action::KeyDown { key: k, source: Source::Mouse, position: None });
    m.act(Action::KeyUp { source: Source::Mouse });
}

fn start_loop(m: &mut reel_app::panel::Model) {
    press(m, Control::Seq);
    m.act(Action::Row(reel_app::panel::RowAction::Activate));
    assert_eq!(phrase(m).kind, SeqKind::NoteLoop);
}

#[test]
fn notes_go_in_while_shift_is_held_and_octave_keys_add_rests_and_delete() {
    let tmp = TempDir::new("seq-hold-entry");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    start_loop(m);
    m.act(Action::Press(Control::Shift));
    for k in [0, 4, 7] {
        key(m, k);
    }
    press(m, Control::OctaveUp);
    key(m, 12);
    press(m, Control::OctaveDown);
    m.act(Action::Release(Control::Shift));
    assert!(!m.seq.entering, "letting go of SHIFT ends entry");
    assert!(!m.shift_latched, "and does not latch SHIFT");
    let p = phrase(m);
    assert_eq!(&p.notes[..p.count as usize], &[60, 64, 67, REST]);
    assert_eq!(m.octave, 0, "the octave keys did not move the keyboard");

    m.act(Action::Press(Control::Shift));
    m.act(Action::Release(Control::Shift));
    assert!(m.shift_latched && !m.seq.entering, "a tap on SHIFT latches it as anywhere else");
    key(m, 2);
    assert!(m.seq.entering, "then a key starts entering, which stays on");
    key(m, 5);
    assert_eq!(phrase(m).count, 2, "a new entry starts a new sequence");
    press(m, Control::Shift);
    assert!(!m.seq.entering && !m.shift_latched, "a second tap ends it");

    m.act(Action::Press(Control::Shift));
    m.act(Action::Turn { encoder: 2, steps: 2 });
    m.act(Action::Release(Control::Shift));
    assert_eq!(phrase(m).rotate, 2, "SHIFT and an encoder reach the shifted row");
    press(m, Control::Shift);
    press(m, Control::Seq);
    assert!(m.overlay.is_some() && m.seq.on, "SHIFT then SEQ opens the chooser");
    press(m, Control::Back);
}

#[test]
fn entering_notes_ends_whenever_the_screen_goes_away() {
    let tmp = TempDir::new("seq-entry-ends");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    start_loop(m);
    press(m, Control::Shift);
    for k in [0, 4, 7] {
        key(m, k);
    }
    press(m, Control::Shift);
    let three = phrase(m).count;
    let ways: [fn(&mut reel_app::panel::Model); 4] = [
        |m| press(m, Control::Menu),
        |m| m.release_all(),
        |m| press(m, Control::Mode(Mode::Tape)),
        |m| press(m, Control::Tempo),
    ];
    for (i, end) in ways.into_iter().enumerate() {
        press(m, Control::Mode(Mode::Synth));
        if !m.seq.screen {
            press(m, Control::Seq);
        }
        m.overlay = None;
        press(m, Control::Shift);
        press(m, Control::OctaveUp);
        assert!(m.seq.entering && m.seq.entry_latched, "way {i}");
        end(m);
        assert!(!m.seq.entering, "way {i} ends entry");
        m.overlay = None;
        let n = phrase(m).count;
        assert_eq!(n as usize, three as usize + i + 1, "way {i}: the rest went in");
        press(m, Control::OctaveDown);
        assert_eq!(phrase(m).count, n, "way {i}: after it ended, OCT - no longer deletes");
    }
    press(m, Control::Mode(Mode::Tape));
    let octave = m.tape.live.head;
    press(m, Control::OctaveUp);
    assert!(m.seq.phrases[0].count == three + 4 && m.tape.live.head >= octave, "OCT keys in tape mode are the tape's");
}

#[test]
fn the_sequences_and_tempo_come_back_after_a_restart() {
    let tmp = TempDir::new("seq-persist");
    let host = FakeHost::with(lists());
    {
        let mut p = open(&tmp, &host);
        let m = &mut p.model;
        start_loop(m);
        press(m, Control::Shift);
        for k in [0, 3, 7] {
            key(m, k);
        }
        press(m, Control::Shift);
        m.act(Action::Turn { encoder: 1, steps: 10 });
        press(m, Control::Mode(Mode::Drum));
        press(m, Control::Shift);
        press(m, Control::Seq);
        m.act(Action::Row(reel_app::panel::RowAction::Move(1)));
        m.act(Action::Row(reel_app::panel::RowAction::Activate));
        m.act(Action::SeqTap(5));
        press(m, Control::Tempo);
        m.act(Action::Turn { encoder: 0, steps: -27 });
        m.act(Action::Turn { encoder: 3, steps: 6 });
        m.save_now();
    }
    let p = open(&tmp, &host);
    let m = &p.model;
    let synth = &m.seq.phrases[0];
    assert_eq!(&synth.notes[..synth.count as usize], &[60, 63, 67]);
    assert!((synth.swing - 0.4).abs() < 1e-3, "{}", synth.swing);
    let drum = &m.seq.phrases[1];
    assert_eq!(drum.kind, SeqKind::Steps);
    assert_eq!(drum.steps[5][0], 67, "a tap puts the last note entered");
    assert_eq!(m.tempo.bpm, 93.0);
    assert!((m.tempo.metronome - 0.3).abs() < 1e-6);
}

#[test]
fn saved_text_that_does_not_parse_is_ignored_not_trusted() {
    let mut p =
        reel_core::seq::Phrase { kind: SeqKind::Steps, length: 9, swing: 0.25, rotate: 3, ..Default::default() };
    p.steps[2] = [60, 64, REST, 71];
    p.notes[..2].copy_from_slice(&[60, REST]);
    p.count = 2;
    assert_eq!(from_text(&to_text(&p)), Some(p));
    for bad in [
        "",
        "loop",
        "steps 60 x 16 0 0 0 0 0",
        "loop 999 - 16 0.1 0 0 0 0",
        "loop 60 - 16 NaN 0 0 0 0",
        "x 1 2 3 4 5 6 7 8",
    ] {
        assert_eq!(from_text(bad), None, "{bad:?}");
    }
}

#[test]
fn bars_are_marked_on_the_tape_unless_a_midi_clock_sets_the_tempo() {
    let tmp = TempDir::new("seq-bars");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    press(m, Control::Mode(Mode::Tape));
    let marks = reel_app::panel::tape::picture(m).marks;
    assert!(marks.iter().all(|k| k.1), "a bar apart at first: {marks:?}");
    let bars: Vec<f32> = marks.iter().map(|k| k.0).collect();
    let span = 20.0;
    let want = (span / 2.0) as usize;
    assert!(bars.len() == want || bars.len() == want + 1, "two-second bars at 120 BPM over {span} s: {bars:?}");
    assert!((bars[1] - bars[0] - 0.1).abs() < 1e-4);
    m.tempo.sync = reel_app::panel::Sync::Beat;
    assert_eq!(reel_app::panel::tape::picture(m).marks, marks);
    m.tempo.sync = reel_app::panel::Sync::Midi;
    assert!(reel_app::panel::tape::picture(m).marks.is_empty());
}

#[test]
fn midi_clock_from_the_keyboard_drives_the_sequencer_and_stays_out_of_the_panel() {
    let tmp = TempDir::new("seq-clock");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    m.settings.set("midi.input", Some("fake-midi-1"));
    reel_app::panel::settings_page::apply_midi(m);
    start_loop(m);
    press(m, Control::Shift);
    key(m, 0);
    key(m, 2);
    press(m, Control::Shift);
    press(m, Control::Tempo);
    m.act(Action::Turn { encoder: 1, steps: 2 });
    assert!(m.tempo.midi_clock());
    assert!(reel_app::panel::coach_line(m).contains("MIDI clock"), "{}", reel_app::panel::coach_line(m));
    let clock = |n: usize| {
        for _ in 0..n {
            host.midi_in(MidiEvent::Clock);
            host.render(1_000);
        }
    };
    clock(24);
    host.midi_in(MidiEvent::NoteOn { channel: 0, note: 60, velocity: 100 });
    clock(1);
    let shared = m.seq.shared.clone().unwrap();
    assert_eq!(shared.at(), Some(0));
    clock(6);
    assert_eq!(shared.at(), Some(1), "six clocks move one sixteenth");
    let bpm = shared.bpm();
    assert!((bpm - 120.0).abs() < 0.5, "1000 frames a clock is 120 BPM: {bpm}");
    m.act(Action::Tick(1.0));
    assert!(host.0.borrow().midi_queue.iter().all(|e| !matches!(e, MidiEvent::Clock)));
    host.midi_in(MidiEvent::Stop);
    host.render(256);
    assert!(!shared.playing.load(std::sync::atomic::Ordering::Relaxed), "MIDI stop stops it");
}

#[test]
fn notes_reach_a_midi_output_only_once_one_is_chosen() {
    let tmp = TempDir::new("seq-midi-out");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    m.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
    host.render(256);
    m.act(Action::KeyUp { source: Source::Mouse });
    host.render(256);
    assert!(host.0.borrow().midi_sent.is_empty(), "off by default");
    m.settings.set("midi.output", Some("fake-midi-out-1"));
    reel_app::panel::settings_page::apply_midi_out(m);
    assert_eq!(m.midi_out, Some(Ok("Sound module".into())));
    m.act(Action::KeyDown { key: 4, source: Source::Mouse, position: None });
    host.render(256);
    m.act(Action::KeyUp { source: Source::Mouse });
    host.render(256);
    assert_eq!(host.0.borrow().midi_sent, vec![[0x90, 64, 127], [0x80, 64, 0]]);
}

#[test]
fn the_mode_s_own_sequence_and_the_tempo_reach_the_callback() {
    use reel_core::Command;
    use reel_core::seq::SeqCmd;
    let tmp = TempDir::new("seq-mode-switch");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    start_loop(m);
    press(m, Control::Shift);
    key(m, 0);
    press(m, Control::Shift);
    host.0.borrow_mut().sent.clear();
    press(m, Control::Mode(Mode::Drum));
    let sent = std::mem::take(&mut host.0.borrow_mut().sent);
    let drum = m.seq.phrases[1];
    assert!(sent.contains(&Command::Seq(SeqCmd::Phrase(drum))), "drum mode's sequence is sent");
    press(m, Control::Tempo);
    m.act(Action::Turn { encoder: 0, steps: -30 });
    let sent = std::mem::take(&mut host.0.borrow_mut().sent);
    let count_in = sent.iter().rev().find_map(|c| match c {
        Command::Tape(reel_tape::TapeCmd::CountIn { bpm, .. }) => Some(*bpm),
        _ => None,
    });
    assert_eq!(count_in, Some(90.0), "the count-in follows the tempo");
}

#[test]
fn hold_and_swing_belong_to_each_sequencer_and_old_saved_text_still_loads() {
    let p = reel_core::seq::Phrase { swing: 0.5, hold: true, ..Default::default() };
    let grid = p.with_kind(SeqKind::Steps);
    assert_eq!((grid.swing, grid.hold), (0.0, false), "the step grid starts with its own swing and hold");
    let grid = reel_core::seq::Phrase { swing: 0.25, ..grid };
    let back = grid.with_kind(SeqKind::NoteLoop);
    assert_eq!((back.kind, back.swing, back.hold), (SeqKind::NoteLoop, 0.5, true), "the note loop's come back");
    assert_eq!(back.with_kind(SeqKind::Steps).swing, 0.25);
    assert_eq!(from_text(&to_text(&back)), Some(back));
    let old = from_text("loop 60.62 -,-,-,-,-,-,-,-,-,-,-,-,-,-,-,- 16 0.300 0 0 0 1").expect("the older form loads");
    assert_eq!((old.swing, old.hold, old.kept), (0.3, true, (0.3, true)), "both kinds take its values");
}
