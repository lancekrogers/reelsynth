//! The MENU's tasks, held and timed gestures, modifier keys and MIDI, through the window's glue.

mod common;
mod glue;

use egui::{Key, Modifiers};
use glue::*;
use reel_app::panel::{Action, Cmd, Control, Mode, View, menu_entries};

/// What a hand can see or hear changed, leaving out the status and coach lines and the clock.
fn observable(g: &Glue) -> String {
    let mut v = View::of(&g.app.panel.model);
    v.status.clear();
    v.coach.clear();
    v.time = 0.0;
    v.level = 0.0;
    let sent = g.host.0.borrow().sent.len();
    format!("{v:?}|{}|{sent}", g.tmp.files().len())
}

/// Commands whose whole effect is advice on the status line.
fn advice_only(c: Cmd, m: &reel_app::panel::Model) -> bool {
    let stopped = !m.tape.live.rolling() && m.tape.live.armed.is_none();
    matches!(c, Cmd::Slide)
        || c == Cmd::RenameExport && m.last_export.len() != 1
        || matches!(c, Cmd::Page(i) if m.page() == i)
        || matches!(c, Cmd::Mode(x) if x == m.mode)
        || matches!(c, Cmd::Sound(i) if m.mode.has_sounds() && m.bank().selected() == i)
        || c == Cmd::Tape(Control::Stop) && stopped
        || matches!(c, Cmd::Tape(Control::Sound(2)) | Cmd::MoveLoop) && !m.tape.live.looping
        || c == Cmd::TapeErase
        || c == Cmd::Tape(Control::Redo) && m.tape.redo_name().is_none()
        || c == Cmd::Tape(Control::ToStart) && m.tape.live.head < 1.0
}

/// Back to `mode` with nothing open and the tape stopped.
fn reset(g: &mut Glue, mode: Mode) {
    close(g);
    if g.app.panel.model.sampling.is_some() {
        g.press(Control::Sample);
    }
    let t = &g.app.panel.model.tape.live;
    if t.rolling() || t.armed.is_some() || mode == Mode::Tape {
        g.press(Control::Stop);
    }
    if g.app.panel.model.help {
        g.press(Control::Help);
    }
    g.press(Control::Mode(mode));
    if mode == Mode::Tape {
        if g.app.panel.model.page() != 0 {
            g.press(Control::T(0));
        }
        let t = &g.app.panel.model.tape;
        if t.tape.tracks[0].takes.is_empty() && t.redo_name().is_none() {
            g.press(Control::Stop);
            g.press(Control::OctaveDown);
            record_a_take(g);
        }
        g.press(Control::Stop);
        g.press(Control::OctaveDown);
        g.seconds(0.1);
        let lanes = g.view().tape.expect("the tape picture").lanes;
        if let Some((a, b, _)) = lanes[0].first() {
            let r = g.layout().lanes();
            let at = egui::pos2(r.left() + r.width() * (a + b) / 2.0, r.top() + r.height() / 8.0);
            g.click(at);
            g.seconds(0.1);
        }
    }
    g.idle(2);
}

/// Closes whatever list is open with the pointer, as a mouse user can.
fn close(g: &mut Glue) {
    for _ in 0..3 {
        if let Some(n) = &g.app.panel.model.naming {
            let keys = g.layout().type_keys(n.caps);
            let cancel = keys.iter().find(|k| k.label == "Cancel").expect("a Cancel key").rect.center();
            g.click(cancel);
            continue;
        }
        if g.app.panel.model.overlay.is_none() {
            return;
        }
        g.press(Control::Menu);
    }
    panic!("the list does not close: {}", g.status());
}

fn open_menu(g: &mut Glue) {
    close(g);
    g.press(Control::Menu);
    assert!(g.view().list.is_some(), "MENU opens its list: {}", g.status());
}

#[test]
fn every_menu_row_in_every_mode_does_something_you_can_see() {
    let mut done: Vec<Cmd> = Vec::new();
    for mode in Mode::ALL {
        let mut g = Glue::new(&format!("rw-menu-{}", mode.name()));
        if mode == Mode::Tape {
            record_a_take(&mut g);
        }
        g.press(Control::Mode(mode));
        let rows = |g: &Glue| menu_entries(&g.app.panel.model).into_iter().filter(|(_, r)| !r.heading);
        let mut cmds: Vec<Cmd> = rows(&g).map(|(c, _)| c).collect();
        cmds.dedup();
        for cmd in cmds {
            reset(&mut g, mode);
            let before = observable(&g);
            g.idle(4);
            assert_eq!(before, observable(&g), "{} mode: something moves by itself before {cmd:?}", mode.name());
            let advice = advice_only(cmd, &g.app.panel.model);
            open_menu(&mut g);
            let open_status = g.status();
            let entries = menu_entries(&g.app.panel.model);
            let Some(i) = entries.iter().position(|(c, r)| *c == cmd && !r.heading) else { continue };
            assert!(!entries[i].1.dim, "{cmd:?} is dimmed");
            g.row_index(i);
            g.idle(2);
            if advice {
                assert_ne!(open_status, g.status(), "{} mode: {cmd:?} says nothing", mode.name());
            } else {
                assert_ne!(before, observable(&g), "{} mode: MENU row for {cmd:?} changes nothing", mode.name());
            }
            if !done.contains(&cmd) {
                done.push(cmd);
            }
            close(&mut g);
        }
    }
    let mut g = Glue::new("rw-menu-vocoder");
    let m = &mut g.app.panel.model;
    m.act(Action::Press(Control::Shift));
    m.act(Action::Press(Control::T(0)));
    m.act(Action::Release(Control::Shift));
    m.act(Action::Turn { encoder: 0, steps: -100 });
    let vocoder = reel_dsp::Kind::ALL.iter().position(|k| *k == reel_dsp::Kind::Vocoder).unwrap();
    m.act(Action::Turn { encoder: 0, steps: vocoder as i32 });
    m.act(Action::Press(Control::T(0)));
    assert!(m.sound().engine.takes_input(), "{}", m.status);
    let before = observable(&g);
    open_menu(&mut g);
    let i = menu_entries(&g.app.panel.model).iter().position(|(c, _)| *c == Cmd::Input).expect("the input's row");
    g.row_index(i);
    g.idle(2);
    assert_ne!(before, observable(&g), "the sound input's row changes nothing");
    assert!(g.app.panel.model.intake.screen);
    done.push(Cmd::Input);

    let missed: Vec<Cmd> = Cmd::all().into_iter().filter(|c| !done.contains(c)).collect();
    assert!(missed.is_empty(), "MENU commands never reached: {missed:?}");
}

#[test]
fn holding_a_sound_key_two_seconds_saves_it_with_the_window_clock() {
    let mut g = Glue::new("rw-save-hold");
    g.turn_drag(0, 4);
    g.long_press(Control::Sound(0), reel_app::panel::SAVE_HOLD + 0.3);
    assert!(g.status().to_lowercase().contains("saved"), "{}", g.status());
    g.long_press(Control::Sound(1), 0.3);
    assert!(!g.status().to_lowercase().contains("saved"), "a short press only picks: {}", g.status());
}

#[test]
fn help_held_shows_until_let_go_and_tapped_stays() {
    let mut g = Glue::new("rw-help");
    let at = g.control(Control::Help);
    g.mouse_down(at);
    g.seconds(0.8);
    assert!(g.app.panel.model.help, "help shows while held");
    g.mouse_up(at);
    g.idle(1);
    assert!(!g.app.panel.model.help, "and goes when let go after a hold");
    g.press(Control::Help);
    assert!(g.app.panel.model.help, "a tap keeps it up");
    g.press(Control::Help);
    assert!(!g.app.panel.model.help, "a second tap takes it down");
}

#[test]
fn winding_held_stops_when_let_go_and_a_tap_keeps_winding() {
    let mut g = Glue::new("rw-wind");
    g.press(Control::Mode(Mode::Tape));
    g.long_press(Control::OctaveUp, 0.6);
    let held = g.app.panel.model.tape.live.head;
    assert!(held > 0.0, "winding moved the head");
    g.seconds(0.5);
    assert!((g.app.panel.model.tape.live.head - held).abs() < 1.0, "it stopped when let go");
    g.press(Control::OctaveUp);
    let a = g.app.panel.model.tape.live.head;
    g.seconds(0.5);
    assert!(g.app.panel.model.tape.live.head > a + 100.0, "a tap keeps it winding: {}", g.status());
    g.press(Control::Stop);
}

#[test]
fn break_held_ends_on_let_go_and_tapped_stays() {
    let mut g = Glue::new("rw-break");
    g.press(Control::Mode(Mode::Tape));
    g.press(Control::Play);
    g.long_press(Control::Sound(3), 0.6);
    assert!(g.status().starts_with("Break off"), "{}", g.status());
    g.press(Control::Sound(3));
    assert!(g.status().contains("stays on"), "{}", g.status());
    g.press(Control::Sound(3));
    assert!(g.status().starts_with("Break off"), "{}", g.status());
    g.press(Control::Stop);
}

fn record_a_take(g: &mut Glue) {
    g.press(Control::Mode(Mode::Tape));
    g.press(Control::Rec);
    g.press(Control::Play);
    g.seconds(2.2);
    g.key_down(Key::A);
    g.seconds(0.5);
    g.key_up(Key::A);
    g.press(Control::Stop);
    g.seconds(0.3);
    assert_eq!(g.app.panel.model.tape.tape.tracks[0].takes.len(), 1, "{}", g.status());
}

#[test]
fn ctrl_or_cmd_z_undoes_as_the_window_reports_the_modifier() {
    for held in [Modifiers::CTRL | Modifiers::COMMAND, Modifiers::MAC_CMD | Modifiers::COMMAND] {
        let mut g = Glue::new("rw-undo");
        record_a_take(&mut g);
        g.hold_mods(held);
        g.tap_key(Key::Z);
        g.hold_mods(Modifiers::NONE);
        g.seconds(0.2);
        assert!(g.app.panel.model.tape.tape.tracks[0].takes.is_empty(), "{held:?}+Z undoes: {}", g.status());
    }
}

#[test]
fn shift_held_on_the_keyboard_reaches_shift_functions() {
    let mut g = Glue::new("rw-shift-key");
    g.hold_mods(Modifiers::SHIFT);
    g.press(Control::T(0));
    g.hold_mods(Modifiers::NONE);
    assert!(g.view().list.is_some(), "Shift held and T1 opens the engine chooser: {}", g.status());
    assert!(!g.app.panel.model.shift(), "a used Shift does not latch");
}

#[test]
fn notes_go_out_to_the_chosen_midi_output() {
    let mut g = Glue::new("rw-midi-out");
    open_menu(&mut g);
    g.row("Settings");
    g.row("Sound module");
    g.row("Sound module");
    assert!(g.app.panel.model.midi_out.as_ref().is_some_and(|r| r.is_ok()), "{}", g.status());
    close(&mut g);
    let at = g.key_at(4);
    g.click(at);
    g.idle(2);
    let sent = g.host.0.borrow().midi_sent.clone();
    assert!(sent.iter().any(|m| m[0] & 0xf0 == 0x90 && m[1] == 64), "a note on for E4 went out: {sent:?}");
    assert!(sent.iter().any(|m| m[0] & 0xf0 == 0x80 && m[1] == 64), "and its note off: {sent:?}");
}

#[test]
fn mixing_down_from_the_menu_writes_a_file_with_the_sound_in_it() {
    let mut g = Glue::new("rw-export");
    record_a_take(&mut g);
    open_menu(&mut g);
    g.row("Mix down the tape and export it");
    g.row("Export here");
    g.seconds(1.0);
    let wavs: Vec<String> = g.tmp.files().into_iter().filter(|f| f.contains("export") && f.ends_with(".wav")).collect();
    assert_eq!(wavs.len(), 1, "{wavs:?}; {}", g.status());
    let mut r = hound::WavReader::open(g.tmp.0.join(&wavs[0])).unwrap();
    let peak = match r.spec().sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().map(|s| s.unwrap().abs()).fold(0.0, f32::max),
        hound::SampleFormat::Int => {
            r.samples::<i32>().map(|s| s.unwrap().abs() as f32 / 8_388_608.0).fold(0.0, f32::max)
        }
    };
    assert!(peak > 0.01, "the mixdown holds the take: {peak}");
}

#[test]
fn a_minimised_window_still_takes_midi_controllers() {
    let mut g = Glue::new("rw-hidden");
    open_menu(&mut g);
    g.row("Settings");
    g.row("Keys 25");
    g.row("Keys 25");
    close(&mut g);
    assert!(g.app.panel.model.midi.as_ref().is_some_and(|r| r.is_ok()), "{}", g.status());
    let before = g.app.panel.model.sound().params;
    for value in [30, 60, 90, 120] {
        g.host.midi_in(reel_audio::MidiEvent::ControlChange { channel: 0, controller: 46, value });
        g.hidden_frame();
    }
    for _ in 0..90 {
        g.hidden_frame();
    }
    assert_ne!(before, g.app.panel.model.sound().params, "CC 46 moved the blue encoder: {}", g.status());
}
