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
    assert!(m.seq.entering, "a tap on SHIFT keeps entering");
    key(m, 2);
    assert_eq!(phrase(m).count, 1, "a new entry starts a new sequence");
    press(m, Control::Shift);
    assert!(!m.seq.entering, "a second tap ends it");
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
fn bars_are_marked_on_the_tape_when_the_tempo_follows_it() {
    let tmp = TempDir::new("seq-bars");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    press(m, Control::Mode(Mode::Tape));
    assert!(reel_app::panel::tape::picture(m).bars.is_empty(), "free tempo: no bars");
    press(m, Control::Tempo);
    m.act(Action::Turn { encoder: 2, steps: 1 });
    assert!(m.tempo.follows_tape);
    press(m, Control::Mode(Mode::Tape));
    let bars = reel_app::panel::tape::picture(m).bars;
    let span = 20.0;
    let want = (span / 2.0) as usize;
    assert!(bars.len() == want || bars.len() == want + 1, "two-second bars at 120 BPM over {span} s: {bars:?}");
    assert!((bars[1] - bars[0] - 0.1).abs() < 1e-4);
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
    m.act(Action::Turn { encoder: 1, steps: 1 });
    assert!(m.tempo.midi_clock);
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
    clock(5);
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
