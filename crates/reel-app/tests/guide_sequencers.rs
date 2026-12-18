//! The hardware guide's sequencer pages press by press, through the window in the hardware
//! layout: choosing each sequencer, its encoders, the SHIFT row and the presses on encoders.

mod common;
mod glue;

use egui::Key;
use glue::*;
use reel_app::panel::sequencer::{phrase, view};
use reel_app::panel::{Control, Model};
use reel_core::seq::{Direction, Phrase, REST, SeqKind};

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
