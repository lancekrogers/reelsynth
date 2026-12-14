//! Every control and gesture through the glue the window uses, judged by what comes out:
//! the sound rendered, the text drawn, the files written, the MIDI bytes sent.

mod common;
mod glue;

use egui::{Key, Modifiers};
use glue::*;
use reel_app::panel::{Control, Mode, Slot};

/// A note played on the computer keyboard, held and then let go, as heard.
fn note(g: &mut Glue) -> Vec<f32> {
    g.key_down(Key::A);
    let mut heard = g.listen(0.4);
    g.key_up(Key::A);
    heard.extend(g.listen(0.3));
    g.seconds(1.5);
    heard
}

/// Whether a note sounds different after `turn` than before it. The same note twice with
/// nothing turned renders the same samples, so any change is the turn's.
fn turn_changes_sound(g: &mut Glue, turn: impl FnOnce(&mut Glue)) -> bool {
    let before = note(g);
    turn(g);
    let after = note(g);
    before.iter().zip(&after).any(|(a, b)| (a - b).abs() > 1e-4)
}

type Gesture = Box<dyn Fn(&mut Glue)>;

/// The four ways a hand turns encoder `i` by about `steps`.
fn gestures(i: usize, steps: i32) -> Vec<(&'static str, Gesture)> {
    let pairs = [(Key::C, Key::V), (Key::B, Key::N), (Key::M, Key::Comma), (Key::Period, Key::Slash)];
    let (down, up) = pairs[i];
    let key = if steps > 0 { up } else { down };
    vec![
        ("drag", Box::new(move |g: &mut Glue| g.turn_drag(i, steps))),
        ("wheel", Box::new(move |g: &mut Glue| g.wheel(g.encoder(i), steps))),
        ("trackpad", Box::new(move |g: &mut Glue| g.trackpad(g.encoder(i), steps as f32 * reel_app::ui::WHEEL_STEP))),
        (
            "keys",
            Box::new(move |g: &mut Glue| {
                for _ in 0..steps.abs() {
                    g.tap_key(key);
                }
            }),
        ),
    ]
}

fn page(g: &mut Glue, t: usize) {
    g.press(Control::T(t));
    assert_eq!(g.app.panel.model.page(), t, "{}", g.status());
}

#[test]
fn every_encoder_on_every_sound_page_changes_the_sound_by_every_gesture() {
    let mut g = Glue::new("rw-encoders");
    assert!(!turn_changes_sound(&mut g, |_| {}), "the same note twice is the same sound");
    for t in 0..4 {
        page(&mut g, t);
        if t >= 2 {
            g.press(Control::T(t));
            assert!(g.status().contains(" on"), "page {t} turned on: {}", g.status());
        }
        for i in 0..4 {
            for k in 0..4 {
                let Slot::Param(p) = g.app.panel.model.encoder_slot(i) else {
                    panic!("encoder {i} on T{} is dead", t + 1)
                };
                let up = p.position(g.app.panel.model.sound()) < 0.5;
                let (name, turn) = gestures(i, if up { 5 } else { -5 }).swap_remove(k);
                let changed = turn_changes_sound(&mut g, |g| turn(g));
                assert!(changed, "page T{} encoder {} by {name} changes nothing heard: {}", t + 1, i + 1, g.status());
            }
        }
    }
}

#[test]
fn shift_on_the_mac_turns_with_the_wheel_too() {
    let mut g = Glue::new("rw-shift-wheel");
    page(&mut g, 1);
    let before = g.app.panel.model.sound().clone();
    g.hold_mods(Modifiers::SHIFT);
    let p = g.encoder(0);
    g.shift_wheel_mac(p, 3);
    g.hold_mods(Modifiers::NONE);
    assert_ne!(&before, g.app.panel.model.sound(), "Shift and the wheel turn the encoder: {}", g.status());
}

#[test]
fn shift_tapped_then_an_encoder_works_with_one_pointer() {
    let mut g = Glue::new("rw-shift-tap");
    g.press(Control::Shift);
    assert!(g.app.panel.model.shift(), "SHIFT latched");
    let before = g.app.panel.model.sound().clone();
    g.turn_drag(0, 3);
    assert_ne!(&before, g.app.panel.model.sound(), "{}", g.status());
    assert!(g.app.panel.model.shift(), "turning keeps the latch");
    g.press(Control::T(0));
    assert!(!g.app.panel.model.shift(), "the next control uses it up: {}", g.status());
}

/// Records `key` onto track `t` from the start of the tape for `secs`, all with the mouse.
fn record(g: &mut Glue, t: usize, key: i32, secs: f64) {
    g.press(Control::Mode(Mode::Tape));
    g.press(Control::T(t));
    g.press(Control::Rec);
    g.press(Control::Play);
    g.seconds(2.2);
    let at = g.key_at(key);
    g.mouse_down(at);
    g.seconds(secs);
    g.mouse_up(at);
    g.press(Control::Stop);
    for _ in 0..50 {
        if g.status().contains("recorded") {
            break;
        }
        g.seconds(0.1);
    }
    assert!(g.status().contains("recorded"), "{}", g.status());
    to_start(g);
}

fn to_start(g: &mut Glue) {
    g.press(Control::Stop);
    g.press(Control::OctaveDown);
    g.seconds(0.1);
    assert!(g.app.panel.model.tape.live.head < 1.0, "at the start: {}", g.app.panel.model.tape.live.head);
}

fn play_back(g: &mut Glue, secs: f64) -> Vec<f32> {
    to_start(g);
    g.press(Control::Play);
    let heard = g.listen(secs);
    g.press(Control::Stop);
    heard
}

const C4: f32 = 261.63;
const G4: f32 = 392.0;

#[test]
fn recording_over_a_take_keeps_both_layers() {
    for mut g in [Glue::new("rw-overdub"), Glue::threaded("rw-overdub-threads")] {
        overdub(&mut g);
    }
}

fn overdub(g: &mut Glue) {
    record(g, 0, 0, 1.0);
    record(g, 0, 7, 1.0);
    let heard = play_back(g, 1.0);
    let (c, gg) = (tone(&heard[12_000..], C4), tone(&heard[12_000..], G4));
    assert!(c > 0.002 && gg > 0.002, "both layers play back: C {c}, G {gg}");
}

#[test]
fn recording_in_a_loop_keeps_every_pass() {
    for mut g in [Glue::new("rw-loop-overdub"), Glue::threaded("rw-loop-overdub-threads")] {
        loop_overdub(&mut g);
    }
}

fn loop_overdub(g: &mut Glue) {
    record(g, 0, 0, 2.0);
    g.press(Control::Play);
    g.seconds(0.3);
    g.press(Control::Sound(0));
    g.seconds(1.0);
    g.press(Control::Sound(1));
    g.press(Control::Sound(2));
    assert!(g.app.panel.model.tape.live.looping, "{}", g.status());
    g.press(Control::Rec);
    let at = g.key_at(7);
    g.mouse_down(at);
    g.seconds(2.5);
    g.mouse_up(at);
    g.press(Control::Rec);
    g.seconds(0.5);
    let heard = g.listen(1.0);
    let (c, gg) = (tone(&heard, C4), tone(&heard, G4));
    g.press(Control::Stop);
    assert!(c > 0.002 && gg > 0.002, "the loop holds the first take and the overdub: C {c}, G {gg}");
}

#[test]
fn mixer_track_and_master_levels_change_what_is_heard() {
    for mut g in [Glue::new("rw-mixer"), Glue::threaded("rw-mixer-threads")] {
        mixer_levels(&mut g);
    }
}

fn mixer_levels(g: &mut Glue) {
    record(g, 0, 0, 2.5);
    let full = rms(&play_back(g, 1.0)[6000..]);
    assert!(full > 0.01, "the take plays back: {full}");
    for (name, turn) in gestures(0, -12) {
        let before = rms(&play_back(g, 1.0)[6000..]);
        g.press(Control::Mode(Mode::Mixer));
        turn(g);
        g.press(Control::Mode(Mode::Tape));
        let after = rms(&play_back(g, 1.0)[6000..]);
        assert!(after < before * 0.9, "track 1 level by {name}: {before} -> {after}; {}", g.status());
    }
    for i in [0, 1] {
        let before = rms(&play_back(g, 1.0)[6000..]);
        g.press(Control::Mode(Mode::Mixer));
        page(g, 3);
        g.turn_drag(i, -15);
        g.press(Control::Mode(Mode::Tape));
        let after = rms(&play_back(g, 1.0)[6000..]);
        assert!(after < before * 0.95, "master out encoder {}: {before} -> {after}; {}", i + 1, g.status());
    }
}
