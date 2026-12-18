//! The keys that work as on the hardware, through the window's own glue: the volume knob, the
//! output key, SHIFT with help, TAPE with the arrows, SHIFT with REC and TAPE, the keyboard
//! that starts on F, and the computer keys that follow the panel's rows.

#![cfg(not(feature = "release"))]

mod common;
mod glue;

use egui::{Key, Modifiers};
use glue::*;
use reel_app::panel::{Control, Mode, Overlay, Skin, VOLUME};

fn note(g: &mut Glue) -> Vec<f32> {
    g.key_down(Key::A);
    let heard = g.listen(0.4);
    g.key_up(Key::A);
    g.seconds(1.5);
    heard
}

#[test]
fn the_volume_knob_turns_what_is_heard_by_every_gesture_and_leaves_the_mix_alone() {
    let mut g = Glue::new("hw-volume");
    assert_eq!(g.layout().skin, Skin::Device);
    let knob = g.layout().volume.center();
    let out = g.app.panel.model.mixer.mix.out;
    type Turn = Box<dyn Fn(&mut Glue)>;
    let gestures: Vec<(&str, Turn)> = vec![
        ("drag", Box::new(move |g: &mut Glue| g.drag(knob, -(12.0 * reel_app::ui::DRAG_STEP + 2.0)))),
        ("wheel", Box::new(move |g: &mut Glue| g.wheel(knob, -12))),
        ("trackpad", Box::new(move |g: &mut Glue| g.trackpad(knob, -12.0 * reel_app::ui::WHEEL_STEP))),
        (
            "keys",
            Box::new(|g: &mut Glue| {
                for _ in 0..12 {
                    g.tap_key(Key::OpenBracket);
                }
            }),
        ),
    ];
    for (name, turn) in gestures {
        let before = rms(&note(&mut g));
        turn(&mut g);
        let after = rms(&note(&mut g));
        assert!(after < before * 0.8, "volume down by {name}: {before} -> {after}; {}", g.status());
    }
    assert_eq!(g.app.panel.model.mixer.mix.out, out, "the master out is not the volume");
    for _ in 0..48 {
        g.tap_key(Key::CloseBracket);
    }
    assert!(rms(&note(&mut g)) > 0.0, "and back up");
    assert_eq!(g.view().volume, g.app.panel.model.mixer.mix.volume / 99.0);
    g.click(knob);
    assert!(g.status().starts_with("Volume"), "a tap on the knob says the volume: {}", g.status());
    assert_eq!(reel_app::ui::hit_name(&g.layout(), &g.view(), knob).as_deref(), Some("encoder 5"));
    let _ = VOLUME;
}

#[test]
fn a_mixdown_is_made_before_the_volume() {
    let mut g = Glue::new("hw-volume-mixdown");
    let full = rms(&note(&mut g));
    for _ in 0..60 {
        g.tap_key(Key::OpenBracket);
    }
    assert_eq!(g.app.panel.model.mixer.mix.volume, 20.0, "{}", g.status());
    let quiet = rms(&note(&mut g));
    assert!(quiet < full * 0.1, "quiet at the speakers: {full} -> {quiet}");
    g.press(Control::Output);
    assert!(g.app.panel.model.overlay.is_some(), "the output key opens the mixdowns: {}", g.status());
    g.press(Control::Menu);
    g.press(Control::Mode(Mode::Tape));
    g.press(Control::Rec);
    g.press(Control::Play);
    g.seconds(2.2);
    g.key_down(Key::A);
    g.seconds(0.5);
    g.key_up(Key::A);
    g.press(Control::Stop);
    g.seconds(0.3);
    g.press(Control::Shift);
    g.press(Control::Help);
    g.row("Mix down the tape and export it");
    g.row("Export here");
    g.seconds(1.0);
    let wav = g.tmp.files().into_iter().find(|f| f.contains("export") && f.ends_with(".wav")).expect("a file");
    let mut r = hound::WavReader::open(g.tmp.0.join(&wav)).unwrap();
    let peak = match r.spec().sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().map(|s| s.unwrap().abs()).fold(0.0, f32::max),
        hound::SampleFormat::Int => {
            r.samples::<i32>().map(|s| s.unwrap().abs() as f32 / 8_388_608.0).fold(0.0, f32::max)
        }
    };
    assert!(peak > 0.05, "the mixdown is at the mix's level, not the speakers': {peak}");
}

#[test]
fn shift_and_the_output_key_lead_to_the_settings_and_the_controller() {
    let mut g = Glue::new("hw-output");
    g.press(Control::Shift);
    g.press(Control::Output);
    assert!(g.shows("controller") || g.shows("control"), "{}", g.status());
    g.press(Control::T(0));
    g.app.panel.model.act(reel_app::panel::Action::Turn { encoder: 0, steps: 9 });
    common::press(&mut g.app.panel.model, Control::Encoder(3));
    g.frame(vec![]);
    assert!(g.shows("Sound output"), "{}", g.status());
    g.tap_key(Key::Escape);
    g.tap_key(Key::Escape);
    g.tap_key(Key::Escape);
    g.tap_key(Key::Backslash);
    assert!(g.app.panel.model.overlay.is_some(), "\\ is the output key: {}", g.status());
}

#[test]
fn shift_and_help_open_the_menu() {
    let mut g = Glue::new("hw-menu");
    g.press(Control::Shift);
    g.press(Control::Help);
    assert!(matches!(g.app.panel.model.overlay, Some(Overlay::Menu { .. })), "{}", g.status());
    assert!(!g.app.panel.model.help, "the help overlay stays shut");
    g.press(Control::Menu);
    assert!(g.app.panel.model.overlay.is_none());
    g.press(Control::Menu);
    assert!(matches!(g.app.panel.model.overlay, Some(Overlay::Menu { .. })), "the square key opens it too");
}

#[test]
fn shift_and_tape_open_the_tapes_and_shift_and_rec_arms() {
    let mut g = Glue::new("hw-shift-tape");
    g.press(Control::Shift);
    g.press(Control::Mode(Mode::Tape));
    assert!(g.status().contains("Tapes") || g.shows("New tape"), "{}", g.status());
    g.press(Control::Menu);
    g.press(Control::Mode(Mode::Tape));
    g.press(Control::Shift);
    g.press(Control::Rec);
    assert!(g.app.panel.model.tape.live.armed.is_some(), "SHIFT and REC arm: {}", g.status());
    g.press(Control::Play);
    g.seconds(2.4);
    assert_eq!(g.app.panel.model.tape.live.recording, Some(0), "PLAY counts in and records: {}", g.status());
    g.press(Control::Stop);
}

fn two_takes(g: &mut Glue) {
    for k in [0, 4] {
        g.press(Control::Rec);
        g.press(Control::Play);
        g.seconds(2.2);
        let at = g.key_at(k);
        g.mouse_down(at);
        g.seconds(0.4);
        g.mouse_up(at);
        g.press(Control::Stop);
        g.seconds(0.3);
    }
    assert_eq!(g.app.panel.model.tape.tape.tracks[0].takes.len(), 2, "{}", g.status());
}

fn takes(g: &Glue) -> usize {
    g.app.panel.model.tape.tape.tracks[0].takes.len()
}

#[test]
fn tape_tapped_then_the_arrows_undo_and_redo_with_one_pointer() {
    let mut g = Glue::new("hw-undo-tap");
    g.press(Control::Mode(Mode::Tape));
    two_takes(&mut g);
    g.press(Control::Mode(Mode::Tape));
    assert!(g.view().tape_combo, "TAPE is lit for undo: {}", g.status());
    g.press(Control::OctaveDown);
    assert_eq!(takes(&g), 1, "{}", g.status());
    g.press(Control::OctaveDown);
    assert_eq!(takes(&g), 0, "a second << undoes again: {}", g.status());
    g.press(Control::OctaveUp);
    assert_eq!(takes(&g), 1, ">> redoes: {}", g.status());
    g.press(Control::Stop);
    assert!(!g.view().tape_combo, "another key ends it");
    let head = g.app.panel.model.tape.live.head;
    g.press(Control::OctaveDown);
    g.seconds(0.1);
    assert_eq!(takes(&g), 1, "<< winds again");
    assert!(g.app.panel.model.tape.live.head <= head);
}

#[test]
fn tape_held_on_the_keyboard_with_the_arrows_undoes_from_any_mode() {
    let mut g = Glue::new("hw-undo-held");
    g.press(Control::Mode(Mode::Tape));
    two_takes(&mut g);
    g.press(Control::Mode(Mode::Synth));
    g.hold_mods(Modifiers::ALT);
    g.key_down(Key::Num3);
    assert_eq!(g.app.panel.model.mode, Mode::Tape, "Alt+3 is the tape key");
    g.tap_key(Key::ArrowLeft);
    g.tap_key(Key::ArrowLeft);
    assert_eq!(takes(&g), 0, "two undos while TAPE is held: {}", g.status());
    g.tap_key(Key::ArrowRight);
    assert_eq!(takes(&g), 1, "{}", g.status());
    g.key_up(Key::Num3);
    g.hold_mods(Modifiers::NONE);
    assert!(!g.view().tape_combo, "letting go of TAPE ends it");
    g.tap_key(Key::ArrowLeft);
    g.seconds(0.1);
    assert_eq!(takes(&g), 1, "<< alone winds");
}

#[test]
fn the_number_row_with_alt_follows_the_panel_row() {
    let mut g = Glue::new("hw-row-keys");
    g.hold_mods(Modifiers::ALT);
    for (k, want) in [(Key::Num2, Mode::Drum), (Key::Num4, Mode::Mixer), (Key::Num1, Mode::Synth)] {
        g.tap_key(k);
        assert_eq!(g.app.panel.model.mode, want);
    }
    g.tap_key(Key::Num6);
    assert_eq!(g.app.panel.model.page(), 1, "Alt+6 is T2");
    g.hold_mods(Modifiers::NONE);
    g.press(Control::Menu);
    let hints: Vec<String> = g.view().list.expect("MENU").rows.into_iter().map(|r| r.detail).collect();
    g.press(Control::Menu);
    assert!(hints.iter().any(|h| h.contains("Shift+Alt+5")), "{hints:?}");
    assert!(!hints.iter().any(|h| h.contains("F1,") || h.ends_with("F1") || h.contains("F5")), "{hints:?}");
    g.hold_mods(Modifiers::SHIFT | Modifiers::ALT);
    g.tap_key(Key::Num5);
    g.hold_mods(Modifiers::NONE);
    assert!(g.view().list.is_some(), "Shift+Alt+5 is SHIFT then T1: {}", g.status());
    g.press(Control::Menu);
    g.press(Control::Mode(Mode::Tape));
    g.press(Control::Rec);
    g.press(Control::Play);
    g.seconds(2.2);
    g.key_down(Key::A);
    g.seconds(0.4);
    g.key_up(Key::A);
    g.press(Control::Stop);
    g.seconds(0.3);
    g.press(Control::OctaveDown);
    g.seconds(0.1);
    g.tap_key(Key::ArrowUp);
    assert!(g.status().to_lowercase().contains("lift"), "the up arrow lifts: {}", g.status());
}

#[test]
fn the_keyboard_starts_on_f_as_on_the_hardware() {
    let mut g = Glue::new("hw-keys-f");
    let keys = g.layout().keys();
    let whites: Vec<i32> = {
        let mut w: Vec<(f32, i32)> = keys.iter().filter(|k| !k.2).map(|k| (k.1.left(), k.0)).collect();
        w.sort_by(|a, b| a.0.total_cmp(&b.0));
        w.into_iter().map(|k| k.1).collect()
    };
    assert_eq!(whites.len(), 14);
    assert_eq!(whites[0], -7, "the first white key is the F below C");
    assert_eq!(keys.iter().filter(|k| k.2).count(), 10);
    let base = g.app.panel.model.base_note();
    let at = g.key_at(-7);
    g.mouse_down(at);
    assert_eq!(g.app.panel.model.held_notes(), vec![(base - 7) as u8]);
    g.mouse_up(at);
}
