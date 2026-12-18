//! The two-layer and noisy-saw engines' screens: each encoder moves its own part of the picture,
//! with SHIFT the second row does, at the three window sizes.

#![cfg(not(feature = "release"))]

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, View, coach_line};
use reel_app::ui::Panel;
use reel_dsp::Kind;

const FIRST: [&str; 4] = ["crossfade", "waveform 1", "envelope 1", "cross mod"];
const SECOND: [&str; 4] = ["frequency 2", "waveform 2", "envelope 2", "cutoff"];
const NOISY: [&str; 4] = ["modulation", "ground noise", "phase filter", "detune"];

fn names(p: &Panel) -> [String; 4] {
    View::of(&p.model).encoders.map(|e| e.name)
}

fn check_picture(p: &mut Panel, what: &str, turns: [(i32, i32); 4]) {
    for (encoder, (_, to)) in turns.into_iter().enumerate() {
        for (e, (from, _)) in turns.into_iter().enumerate() {
            set(p, e, from);
        }
        let before = drawn_in(p, WALK_SIZE, HUES[encoder]);
        set(p, encoder, to);
        let after = drawn_in(p, WALK_SIZE, HUES[encoder]);
        assert!(!after.is_empty(), "{what}: nothing in encoder {encoder}'s colour");
        assert_ne!(before, after, "{what}: encoder {encoder} moves nothing in its colour");
    }
}

#[test]
fn the_two_layer_picture_shows_each_row_in_its_colours() {
    let tmp = TempDir::new("layers-picture");
    let host = FakeHost::default();
    let mut p = with_engine(&tmp, &host, Kind::Layers);
    check_picture(&mut p, "first row", [(20, 80), (1, 3), (20, 80), (30, 90)]);
    p.model.act(Action::Press(Control::Shift));
    check_picture(&mut p, "second row", [(20, 50), (1, 3), (20, 80), (30, 90)]);
}

#[test]
fn the_noisy_saws_picture_shows_each_value_in_its_colour() {
    let tmp = TempDir::new("noisy-picture");
    let host = FakeHost::default();
    let mut p = with_engine(&tmp, &host, Kind::Noisy);
    check_picture(&mut p, "noisy saws", [(20, 80), (20, 80), (20, 80), (30, 90)]);
}

#[test]
fn shift_turns_and_explains_the_second_layer_and_the_filter() {
    let tmp = TempDir::new("layers-shift");
    let host = FakeHost::with(lists());
    let mut p = with_engine(&tmp, &host, Kind::Layers);
    assert_eq!(names(&p), FIRST.map(String::from));
    for e in 0..4 {
        set(&mut p, e, 3);
    }
    let first = p.model.sound().params;
    p.model.played = true;
    assert!(coach_line(&p.model).contains("Hold SHIFT"), "the second row is named: {}", coach_line(&p.model));

    press(&mut p.model, Control::Shift);
    assert_eq!(names(&p), SECOND.map(String::from), "a tap latches SHIFT");
    assert!(coach_line(&p.model).contains("second row"), "{}", coach_line(&p.model));
    for (i, name) in SECOND.into_iter().enumerate() {
        press(&mut p.model, Control::Encoder(i));
        let e = &View::of(&p.model).encoders[i];
        assert_eq!(e.name, name, "the tap leaves SHIFT latched");
        assert!(p.model.status.starts_with(&format!("{name}: {}; ", e.value)), "{}", p.model.status);
        assert!(p.model.status.len() > name.len() + e.value.len() + 12, "it says what it does: {}", p.model.status);
        assert!(e.help.ends_with(&format!("without SHIFT: {}", FIRST[i])), "{}", e.help);
        let was = p.model.sound().engine_shifted;
        p.model.act(Action::Turn { encoder: i, steps: -2 });
        let now = p.model.sound().engine_shifted;
        assert!((0..4).all(|k| (was[k] != now[k]) == (k == i)), "{name} alone moved: {was:?} {now:?}");
    }
    assert_eq!(p.model.sound().params, first, "the first row stays");
    let sent = host.0.borrow().sent.iter().rev().find_map(|c| match c {
        reel_core::Command::Sound(v) => Some(*v),
        _ => None,
    });
    assert_eq!(sent.unwrap().engine_shifted, p.model.sound().engine_shifted, "the audio side has the row");

    press(&mut p.model, Control::Shift);
    assert_eq!(names(&p), FIRST.map(String::from), "a second tap ends it");
    let e = &View::of(&p.model).encoders[0];
    assert!(e.help.ends_with("; with SHIFT: frequency 2"), "{}", e.help);
}

#[test]
fn the_second_row_shows_pitch_wave_shape_and_cutoff_in_words() {
    let tmp = TempDir::new("layers-words");
    let host = FakeHost::default();
    let mut p = with_engine(&tmp, &host, Kind::Layers);
    p.model.act(Action::Press(Control::Shift));
    let shown = |p: &Panel, i: usize| View::of(&p.model).encoders[i].value.clone();
    for (steps, want) in [(0, "-24 st"), (24, "-35 ct"), (31, "+0 st"), (32, "+3 ct"), (39, "+1 st"), (62, "+24 st")] {
        set(&mut p, 0, steps);
        assert_eq!(shown(&p, 0), want, "{steps} steps up");
    }
    for (steps, want) in ["sine", "triangle", "saw", "square", "pulse"].into_iter().enumerate() {
        set(&mut p, 1, steps as i32);
        assert_eq!(shown(&p, 1), want);
    }
    for (steps, want) in [(0, "fall 40 ms"), (50, "hold"), (100, "rise 4.00 s")] {
        set(&mut p, 2, steps);
        assert_eq!(shown(&p, 2), want, "{steps} steps up");
    }
}

#[test]
fn the_layered_engine_screens_fit_at_every_size() {
    let rows = [
        (Kind::Layers, "Two-layer", FIRST, false),
        (Kind::Layers, "Two-layer", SECOND, true),
        (Kind::Noisy, "Noisy saws", NOISY, false),
    ];
    for (kind, label, want, shift) in rows {
        let tmp = TempDir::new("layered-sizes");
        let host = FakeHost::with(lists());
        let mut p = with_engine(&tmp, &host, kind);
        p.model.act(Action::Tick(0.4));
        if shift {
            press(&mut p.model, Control::Shift);
        }
        for turned in [false, true] {
            if turned {
                for (e, steps) in [[60, 45, 70, 65], [12, 4, 80, 45]][shift as usize].into_iter().enumerate() {
                    set(&mut p, e, steps);
                }
            }
            for (size_name, size) in SIZES {
                let row = if shift { "-shift" } else { "" };
                let state = if turned { "-turned" } else { "" };
                let name = format!("{}{row}{state}-{size_name}", kind.name());
                let (texts, _) = shot(&mut p, size, vec![], png_dir("layered").as_deref(), &name);
                assert_fits(&texts, &name);
                assert!(texts.iter().any(|t| t.text.contains(label)), "{name}: titled {label}: {texts:?}");
                for value in want {
                    assert!(texts.iter().any(|t| t.text.starts_with(value)), "{name}: {value} is named: {texts:?}");
                }
            }
        }
        for step in 0..=20 {
            for encoder in 0..4 {
                set(&mut p, encoder, step * 5);
            }
            let (texts, _) = shot(&mut p, SIZES[2].1, vec![], None, "");
            assert_fits(&texts, &format!("{} {shift} with every value at {}", kind.name(), step * 5));
        }
        if shift {
            press(&mut p.model, Control::Shift);
        }
        p.model.act(Action::Press(Control::Help));
        if shift {
            p.model.act(Action::Press(Control::Shift));
        }
        for (size_name, size) in SIZES {
            let name = format!("{}{}-help-{size_name}", kind.name(), if shift { "-shift" } else { "" });
            let (texts, _) = shot(&mut p, size, vec![], png_dir("layered").as_deref(), &name);
            assert_fits(&texts, &name);
            assert!(View::of(&p.model).help.is_some(), "{name}: help is open");
            assert_eq!(names(&p), want.map(String::from), "{name}");
        }
    }
}
