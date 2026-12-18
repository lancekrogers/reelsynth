//! The sequencers' encoders, rows and presses: the note loop and step grid in the guide's
//! layout with their SHIFT rows, the pattern after each edit, and everything kept in settings.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::sequencer::{choose, encoders, from_text, grid_tap, phrase, to_text};
use reel_app::panel::{Action, Control, Model};
use reel_core::Command;
use reel_core::seq::{Arp, ArpOrder, ArpTrigger, Direction, Gaps, Latch, Phrase, REST, SeqCmd, SeqKind};

fn turn(m: &mut Model, encoder: usize, steps: i32) {
    m.act(Action::Turn { encoder, steps });
}

/// A turn on the SHIFT row.
fn shifted(m: &mut Model, encoder: usize, steps: i32) {
    m.act(Action::Press(Control::Shift));
    turn(m, encoder, steps);
    m.act(Action::Release(Control::Shift));
}

fn names(m: &Model, shift: bool) -> Vec<String> {
    encoders(m, shift).unwrap().iter().map(|e| if e.dead { "-".into() } else { e.name.clone() }).collect()
}

/// First note of each step, or `-`.
fn row(m: &Model) -> String {
    phrase(m).steps.iter().map(|s| if s[0] == REST { '-' } else { 'x' }).collect()
}

#[test]
fn every_sequencer_lays_its_encoders_out_as_the_guide_does() {
    let tmp = TempDir::new("seq-layout");
    let mut p = open(&tmp, &FakeHost::with(lists()));
    let m = &mut p.model;
    let rows: [(SeqKind, [&str; 4], [&str; 4]); 4] = [
        (SeqKind::NoteLoop, ["note value", "swing", "trigger", "hold"], ["-", "-", "rotate", "direction"]),
        (SeqKind::Steps, ["cursor", "swing", "length", "hold"], ["erase", "move notes", "section", "play mode"]),
        (SeqKind::Arp, ["note value", "trigger", "pattern", "hold"], ["length", "octaves", "gaps", "swing"]),
        (SeqKind::Latch, ["split", "voices", "transpose", "hold"], ["split", "voices", "transpose", "hold"]),
    ];
    for (kind, plain, shift) in rows {
        choose(m, kind);
        assert_eq!(names(m, false), plain, "{kind:?}");
        assert_eq!(names(m, true), shift, "{kind:?} with SHIFT");
    }
}

#[test]
fn the_step_grid_shift_row_erases_moves_and_chooses_what_plays() {
    let tmp = TempDir::new("seq-grid-shift");
    let mut p = open(&tmp, &FakeHost::with(lists()));
    let m = &mut p.model;
    choose(m, SeqKind::Steps);
    for i in [0, 2, 3, 7, 9] {
        grid_tap(m, i);
    }
    turn(m, 2, -8);
    assert_eq!(phrase(m).length, 8);
    assert_eq!(row(m), "x-xx---x-x------");
    shifted(m, 1, 1);
    assert_eq!(row(m), "xx-xx----x------", "every note in the eight played steps comes one step later, step 8 to 1");
    shifted(m, 1, -2);
    assert_eq!(row(m), "-xx---xx-x------", "and two earlier; step 10, outside the section, stays");
    turn(m, 0, -16);
    turn(m, 0, 1);
    assert_eq!(m.seq.cursor, 1, "the cursor stays inside the section");
    shifted(m, 0, 2);
    assert_eq!(row(m), "------xx-x------", "erasing empties the step under the cursor and moves on");
    assert_eq!(m.seq.cursor, 3);
    shifted(m, 2, 4);
    assert_eq!((phrase(m).start, phrase(m).length), (4, 8), "steps 5 to 12 play");
    assert!((4..12).contains(&m.seq.cursor), "the cursor follows the section: {}", m.seq.cursor);
    shifted(m, 3, 1);
    assert_eq!(phrase(m).direction, Direction::Reverse);
    assert!(m.status.contains("play mode reverse"), "{}", m.status);
    grid_tap(m, 14);
    assert_eq!(phrase(m).length, 11, "a step set past the section lengthens it to reach there");
}

#[test]
fn the_note_loop_steps_by_hand_and_keeps_its_rotate_and_direction_on_shift() {
    let tmp = TempDir::new("seq-loop-hand");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    choose(m, SeqKind::NoteLoop);
    turn(m, 0, 1);
    assert_eq!(phrase(m).value, 4, "a detent finer than a sixteenth");
    m.act(Action::Press(Control::Encoder(0)));
    assert!(phrase(m).manual && m.status.starts_with("By hand"), "{}", m.status);
    assert!(host.0.borrow().sent.iter().any(|c| matches!(c, Command::Seq(SeqCmd::Phrase(p)) if p.manual)));
    m.act(Action::Press(Control::Encoder(0)));
    assert!(!phrase(m).manual);
    shifted(m, 2, 3);
    shifted(m, 3, 1);
    let p = phrase(m);
    assert_eq!((p.rotate, p.direction), (3, Direction::Reverse));
    shifted(m, 0, 5);
    assert_eq!(phrase(m).value, 4, "nothing on SHIFT and the blue encoder");
}

#[test]
fn a_key_after_a_tapped_shift_and_a_turn_plays_and_never_wipes_the_loop() {
    let tmp = TempDir::new("seq-shift-turn-key");
    let mut p = open(&tmp, &FakeHost::with(lists()));
    let m = &mut p.model;
    let key = |m: &mut Model, key: i32| {
        m.act(Action::KeyDown { key, source: reel_app::panel::Source::Mouse, position: None });
        m.act(Action::KeyUp { source: reel_app::panel::Source::Mouse });
    };
    choose(m, SeqKind::NoteLoop);
    press(m, Control::Shift);
    for k in [0, 4, 7] {
        key(m, k);
    }
    press(m, Control::Shift);
    assert_eq!(phrase(m).count, 3);
    press(m, Control::Shift);
    for _ in 0..3 {
        turn(m, 2, 1);
    }
    assert_eq!((phrase(m).rotate, phrase(m).trigger), (3, 0), "every detent of the drag is the SHIFT row's");
    key(m, 5);
    assert!(!m.seq.entering && !m.shift_latched, "the key plays the loop");
    assert_eq!(phrase(m).count, 3, "and the loop is whole");
    press(m, Control::Shift);
    key(m, 5);
    assert_eq!(phrase(m).count, 1, "a tap on SHIFT straight before a key still enters a new loop");
}

#[test]
fn a_press_on_the_orange_encoder_clears_the_latch_only_there() {
    let tmp = TempDir::new("seq-latch-clear");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    choose(m, SeqKind::Arp);
    m.act(Action::Press(Control::Encoder(3)));
    assert!(!host.0.borrow().sent.contains(&Command::Seq(SeqCmd::Clear)));
    choose(m, SeqKind::Latch);
    m.act(Action::Press(Control::Encoder(3)));
    assert!(host.0.borrow().sent.contains(&Command::Seq(SeqCmd::Clear)));
    press(m, Control::Shift);
    m.act(Action::KeyDown { key: 0, source: reel_app::panel::Source::Mouse, position: None });
    assert!(!m.seq.entering, "SHIFT and a key do not enter notes into a latch");
}

#[test]
fn every_setting_comes_back_from_saved_text_and_older_text_still_loads() {
    let mut p = Phrase { kind: SeqKind::Arp, count: 2, value: 5, manual: true, start: 9, ..Phrase::default() };
    p.notes[..2].copy_from_slice(&[60, 67]);
    (p.swing, p.hold, p.kept, p.feel_of) = (0.25, true, (0.5, true), SeqKind::Steps);
    p.arp = Arp {
        value: 2,
        trigger: ArpTrigger::KeySteps,
        order: ArpOrder::Chord,
        hold: true,
        gate: 64,
        octaves: 3,
        gaps: Gaps::Skip(4),
        swing: 0.75,
    };
    p.latch = Latch { split: 48, mono: true, transpose: -7, hold: false };
    assert_eq!(from_text(&to_text(&p)), Some(p));
    for kind in SeqKind::ALL {
        let q = p.with_kind(kind);
        assert_eq!(from_text(&to_text(&q)), Some(q), "{kind:?}");
    }
    let old = "steps 60.62 60,-,-,-,-,-,-,-,-,-,-,-,-,-,-,- 12 0.300/0.100 2 0 2 1/0";
    let q = from_text(old).expect("text from before the arpeggiator loads");
    assert_eq!((q.kind, q.length, q.swing, q.kept, q.hold), (SeqKind::Steps, 12, 0.3, (0.1, false), true));
    assert_eq!((q.feel_of, q.arp, q.latch), (SeqKind::Steps, Arp::default(), Latch::default()));
    let good = to_text(&p);
    for bad in ["1,2,3", "loop,1,0,0;1,9,0,0,3,1,0,0.0;0,0,0,0", "loop,1,0,0;1,0,0,0,3,1,0,NaN;0,0,0,0"] {
        let text = format!("{} {bad}", good.rsplit_once(' ').unwrap().0);
        assert_eq!(from_text(&text), None, "{bad:?}");
    }
}

#[test]
fn the_loop_and_grid_keep_their_own_feel_through_other_kinds() {
    let p = Phrase { swing: 0.5, hold: true, ..Phrase::default() };
    let grid = p.with_kind(SeqKind::Arp).with_kind(SeqKind::Steps);
    assert_eq!((grid.swing, grid.hold), (0.0, false), "the grid's own, though the arpeggiator came between");
    let back = grid.with_kind(SeqKind::Latch).with_kind(SeqKind::NoteLoop);
    assert_eq!((back.swing, back.hold), (0.5, true));
}
