//! The hardware guide's sequencer pages press by press, through the window in the hardware
//! layout: choosing each sequencer, its encoders, the SHIFT row and the presses on encoders.

mod common;
mod glue;

use egui::Key;
use glue::*;
use reel_app::panel::sequencer::{phrase, view};
use reel_app::panel::{Control, Model};
use reel_core::seq::{Direction, PairMode, Phrase, REST, SeqKind};

fn model(g: &Glue) -> &Model {
    &g.app.panel.model
}

fn now(g: &Glue) -> Phrase {
    *phrase(model(g))
}

/// SHIFT and the sequencer key, the row, then the sequencer key again to use it.
fn choose(g: &mut Glue, label: &str) {
    g.press(Control::Shift);
    g.press(Control::Seq);
    g.row(label);
    if g.view().list.is_some() {
        g.press(Control::Seq);
    }
    assert!(g.view().list.is_none(), "{label}: {}", g.status());
}

fn names(g: &Glue) -> [String; 4] {
    g.view().encoders.map(|e| e.name)
}

fn turn_shifted(g: &mut Glue, i: usize, steps: i32) {
    g.press(Control::Shift);
    g.turn_drag(i, steps);
    g.press(Control::Shift);
}

/// Every encoder, turned up then down if needed, changes the value it shows.
fn each_turns(g: &mut Glue, what: &str, shift: bool) {
    for i in 0..4 {
        let value = |g: &mut Glue| {
            if shift {
                g.press(Control::Shift);
            }
            let v = g.view().encoders[i].value.clone();
            if shift {
                g.press(Control::Shift);
            }
            v
        };
        let before = value(g);
        for steps in [3, -6] {
            if shift {
                turn_shifted(g, i, steps);
            } else {
                g.turn_drag(i, steps);
            }
            if value(g) != before {
                break;
            }
        }
        assert_ne!(before, value(g), "{what}: encoder {i}");
    }
}

fn shift_names(g: &mut Glue) -> [String; 4] {
    g.press(Control::Shift);
    let n = names(g);
    g.press(Control::Shift);
    n
}

const CHORD: [Key; 3] = [Key::A, Key::D, Key::G];

#[test]
fn sequencers_the_arpeggiators_encoders_and_shift_row() {
    let mut g = Glue::new("gs-arp");
    choose(&mut g, "Arpeggiator");
    assert_eq!(names(&g), ["note value", "trigger", "pattern", "hold"]);
    each_turns(&mut g, "arpeggiator", false);
    assert_eq!(shift_names(&mut g), ["length", "octaves", "gaps", "swing"]);
    each_turns(&mut g, "arpeggiator with SHIFT", true);

    let mut g = Glue::new("gs-arp-play");
    choose(&mut g, "Arpeggiator");
    for k in CHORD {
        g.key_down(k);
    }
    assert!(rms(&g.listen(0.5)) > 0.005, "the chord plays");
    assert_eq!(view(model(&g)).unwrap().keys, vec![60, 64, 67]);
    g.turn_drag(3, 2);
    for k in CHORD {
        g.key_up(k);
    }
    assert!(rms(&g.listen(0.5)) > 0.005, "orange to hold: it plays on after the keys are let go");
    g.press(Control::Seq);
    g.seconds(1.5);
    assert!(rms(&g.listen(0.3)) < 1e-4, "the sequencer key stops it");
}

#[test]
fn sequencers_the_note_loops_encoders_manual_mode_and_shift_row() {
    let mut g = Glue::new("gs-loop");
    choose(&mut g, "Note loop");
    assert_eq!(names(&g), ["note value", "swing", "trigger", "hold"]);
    g.press(Control::Shift);
    for k in [Key::A, Key::D, Key::G] {
        g.tap_key(k);
    }
    g.press(Control::Shift);
    assert_eq!(&now(&g).notes[..3], &[60, 64, 67]);
    each_turns(&mut g, "note loop", false);
    let n = shift_names(&mut g);
    assert_eq!((n[2].as_str(), n[3].as_str()), ("rotate", "direction"));
    turn_shifted(&mut g, 2, 2);
    turn_shifted(&mut g, 3, 2);
    let p = now(&g);
    assert!(p.rotate > 0 && p.direction != Direction::Forward, "{} {:?}", p.rotate, p.direction);

    let mut g = Glue::new("gs-loop-manual");
    choose(&mut g, "Note loop");
    g.press(Control::Shift);
    g.tap_key(Key::A);
    g.tap_key(Key::K);
    g.press(Control::Shift);
    let blue = g.encoder(0);
    g.click(blue);
    assert!(now(&g).manual, "a press on blue: {}", g.status());
    g.key_down(Key::A);
    let one = g.listen(0.6);
    assert!(rms(&one) > 0.005);
    assert_eq!(g.app.panel.model.seq.shared.as_ref().unwrap().at(), Some(0), "one key, one note");
    g.key_up(Key::A);
    g.key_down(Key::A);
    g.seconds(0.1);
    assert_eq!(g.app.panel.model.seq.shared.as_ref().unwrap().at(), Some(1), "the next key plays the next note");
    g.key_up(Key::A);
    let blue = g.encoder(0);
    g.click(blue);
    assert!(!now(&g).manual, "and a press on blue again goes back to the tempo");
}

#[test]
fn sequencers_the_note_latchs_encoders_and_clear() {
    let mut g = Glue::new("gs-latch");
    choose(&mut g, "Note latch");
    assert_eq!(names(&g), ["split", "voices", "transpose", "hold"]);
    g.key_down(Key::A);
    g.seconds(0.1);
    g.key_up(Key::A);
    assert!(rms(&g.listen(0.5)) > 0.005, "it stays on after the key is let go");
    let before = g.last(0.2);
    g.turn_drag(2, 7);
    assert!(now(&g).latch.transpose > 0);
    assert!(differs(&before, &g.listen(0.2)), "transpose moves the note that is on");
    let orange = g.encoder(3);
    g.click(orange);
    g.seconds(2.0);
    assert!(rms(&g.listen(0.3)) < 1e-4, "a press on orange clears it");
    each_turns(&mut g, "note latch", false);
}

#[test]
fn sequencers_the_step_grids_encoders_and_shift_row() {
    let mut g = Glue::new("gs-grid");
    choose(&mut g, "Step grid");
    assert_eq!(names(&g), ["cursor", "swing", "length", "hold"]);
    for i in [0, 4, 8, 12] {
        let at = reel_app::ui::grid_step(&g.layout(), i).unwrap().center();
        g.click(at);
    }
    assert!([0, 4, 8, 12].iter().all(|i| now(&g).steps[*i][0] != REST), "tapped steps are set");
    g.turn_drag(0, -20);
    assert_eq!(model(&g).seq.cursor, 0);
    g.turn_drag(1, 5);
    assert!(now(&g).swing > 0.0);
    g.turn_drag(3, 2);
    assert!(now(&g).hold);
    assert_eq!(shift_names(&mut g), ["erase", "move notes", "section", "play mode"]);
    turn_shifted(&mut g, 1, 1);
    let first: Vec<usize> = (0..16).filter(|i| now(&g).steps[*i][0] != REST).collect();
    assert_eq!(first, vec![1, 5, 9, 13], "every note a step later");
    turn_shifted(&mut g, 0, 2);
    assert_eq!(now(&g).steps[1][0], REST, "erasing wiped steps 1 and 2");
    g.turn_drag(2, -8);
    turn_shifted(&mut g, 2, 5);
    assert_eq!((now(&g).start, now(&g).length), (5, 8), "steps 6 to 13 play");
    turn_shifted(&mut g, 3, 1);
    assert_eq!(now(&g).direction, Direction::Reverse);
    assert_eq!(now(&g).kind, SeqKind::Steps);
    g.press(Control::Seq);
}

#[test]
fn sequencers_the_paired_loops_encoders_and_shift_row() {
    let mut g = Glue::new("gs-pairs");
    choose(&mut g, "Paired loops");
    assert_eq!(names(&g), ["cursor", "swing", "length", "hold"]);
    each_turns(&mut g, "paired loops", false);
    let n = shift_names(&mut g);
    assert_eq!((n[0].as_str(), n[3].as_str()), ("erase", "play mode"));

    let mut g = Glue::new("gs-pairs-play");
    choose(&mut g, "Paired loops");
    g.key_down(Key::A);
    assert!(rms(&g.listen(0.5)) > 0.005, "every key starts with a loop on it");
    g.key_down(Key::D);
    g.seconds(0.1);
    assert_eq!(view(model(&g)).unwrap().keys, [60, 64], "a second key joins it");
    g.turn_drag(3, 2);
    g.key_up(Key::A);
    g.key_up(Key::D);
    assert!(rms(&g.listen(0.5)) > 0.005, "orange to hold: both play on");
    g.press(Control::Shift);
    g.tap_key(Key::W);
    g.press(Control::Shift);
    assert!(now(&g).pairs.loops[2].steps[0].contains(&61), "SHIFT and a key put a note in E4's loop");
    g.turn_drag(0, -40);
    turn_shifted(&mut g, 0, 3);
    let l = now(&g).pairs.loops[2];
    assert!(l.steps[..3].iter().flatten().all(|n| *n == REST), "SHIFT and blue erase while the cursor moves");
    turn_shifted(&mut g, 3, 1);
    assert_eq!(now(&g).pairs.mode, PairMode::Replace);
    g.press(Control::Seq);
    g.seconds(2.0);
    assert!(rms(&g.listen(0.3)) < 1e-4, "the sequencer key stops it");
}

#[test]
fn sequencers_the_drawn_lines_encoders_and_shift_row() {
    let mut g = Glue::new("gs-line");
    choose(&mut g, "Drawn line");
    assert_eq!(names(&g), ["draw x", "draw y", "move x", "move y"]);
    for (i, steps) in [(0, 6), (1, 5), (0, 4)] {
        g.turn_drag(i, steps);
    }
    let drawn = now(&g).line.columns;
    assert_eq!((drawn[0], drawn[10]), (1 << 12, 1 << 17), "along at C4, then at F4");
    g.turn_drag(2, 3);
    g.turn_drag(3, -4);
    assert_eq!(now(&g).line.columns, drawn, "gray and orange move without drawing");
    let d = &model(&g).seq.drawings[0];
    assert_eq!((d.x, d.y), (13, 13));
    g.key_down(Key::A);
    assert!(rms(&g.listen(0.5)) > 0.005, "a key plays the line");
    g.key_up(Key::A);
    assert_eq!(shift_names(&mut g), ["erase", "divider", "grid", "hold"]);
    turn_shifted(&mut g, 1, 2);
    turn_shifted(&mut g, 2, 1);
    assert_eq!((now(&g).line.speed, now(&g).line.grid), (4, true), "four times as fast, with the grid drawn");
    turn_shifted(&mut g, 3, 2);
    assert!(rms(&g.listen(0.5)) > 0.005, "SHIFT and orange to the right start it");
    turn_shifted(&mut g, 3, -2);
    g.seconds(2.0);
    assert!(rms(&g.listen(0.3)) < 1e-4, "and to the left stop it");
    turn_shifted(&mut g, 0, -4);
    assert_eq!(now(&g).line.columns[10], 0, "SHIFT and blue to the left trace it back");
    assert_eq!(now(&g).line.columns[0], 1 << 12);
}

#[test]
fn sequencers_the_bouncing_notes_encoders_and_turning_by_hand() {
    let mut g = Glue::new("gs-bounce");
    choose(&mut g, "Bouncing notes");
    assert_eq!(names(&g), ["rotation", "heaviness", "shape", "bounciness"]);
    each_turns(&mut g, "bouncing notes", false);
    assert_eq!(shift_names(&mut g)[0], "by hand");

    let mut g = Glue::new("gs-bounce-play");
    choose(&mut g, "Bouncing notes");
    for k in CHORD {
        g.tap_key(k);
        g.seconds(0.2);
    }
    assert_eq!(view(model(&g)).unwrap().balls.len(), 3, "a key drops its note in");
    assert!(rms(&g.listen(2.0)) > 0.002, "and it plays with no key held");
    turn_shifted(&mut g, 0, 1);
    assert!(now(&g).tumble.by_hand);
    g.seconds(0.2);
    let turned = view(model(&g)).unwrap().turned;
    g.seconds(0.5);
    assert_eq!(view(model(&g)).unwrap().turned, turned, "by hand it stands still");
    g.turn_drag(0, 6);
    g.seconds(0.5);
    assert!((view(model(&g)).unwrap().turned - turned).abs() > 0.1, "until blue turns it");
    let blue = g.encoder(0);
    g.click(blue);
    assert!(!now(&g).tumble.by_hand, "a press on blue gives it back to the tempo");
    g.turn_drag(2, 6);
    g.seconds(12.0);
    assert!(view(model(&g)).unwrap().balls.is_empty(), "shape to the end opens it, and the notes fall out");
}
