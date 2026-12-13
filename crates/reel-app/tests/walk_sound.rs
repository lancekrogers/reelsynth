mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Control, Mode};
use reel_dsp::Kind;

#[test]
fn play_a_sound_and_change_it() {
    let mut w = Walk::new("walk-sound", FakeHost::with(lists()));
    assert!(w.p.model.audio.is_ok());

    w.step("play-a-note", "keyboard strip", Press::Key(0));
    assert!(w.p.model.played);
    assert_eq!(w.p.model.last_note.map(|n| n.1), Some(1.0), "a tap plays at full velocity");

    let before = w.p.model.sound().params;
    for (i, colour) in reel_app::panel::Hue::ALL.map(|h| h.name()).into_iter().enumerate() {
        w.step(&format!("turn-{colour}"), &format!("{colour} encoder"), Press::Encoder(i, 1));
        assert_ne!(w.p.model.sound().params[i], before[i], "the {colour} encoder changed its value");
    }

    w.step("open-envelope", "T2", Press::Control(Control::T(1)));
    assert_eq!(w.p.model.page(), 1);
    let attack = w.p.model.sound().env.attack;
    w.step("change-attack", "blue encoder", Press::Encoder(0, 5));
    let env = w.p.model.sound().env;
    assert!(env.attack > attack);

    w.step("shift", "SHIFT then T1", Press::Control(Control::Shift));
    w.step("engine-chooser", "T1 swaps the engine", Press::Control(Control::T(0)));
    w.step("highlight-string", "Tap a row twice", Press::Row("String"));
    w.step("choose-string", "Tap a row twice", Press::Row("String"));
    assert_eq!(w.p.model.sound().engine, Kind::String);
    assert_eq!(w.p.model.sound().env, env, "the engine swap keeps the envelope");
    assert!(w.p.model.overlay.is_none());
    assert!(w.coach().contains("String"), "the coach tours the new engine: {}", w.coach());
    for (i, colour) in reel_app::panel::Hue::ALL.map(|h| h.name()).into_iter().enumerate() {
        w.step(&format!("string-{colour}"), &format!("{colour} encoder"), Press::Encoder(i, 1));
    }

    w.step("pick-sound-2", "keys 1-8", Press::Control(Control::Sound(1)));
    assert_eq!(w.p.model.bank().selected(), 1);
    w.step("back-to-sound-1", "keys 1-8", Press::Control(Control::Sound(0)));
    assert_eq!(w.p.model.sound().engine, Kind::String, "edits stay with the sound until reverted");

    w.step("open-menu", "MENU", Press::Control(Control::Menu));
    let mut scrolls = 0;
    while !w.shows("Undo changes") {
        scrolls += 1;
        assert!(scrolls < 8, "scrolling the MENU never reaches the undo row");
        let at = w.layout.sheet.center();
        w.step("scroll-menu", "MENU", Press::Events(drag(at, 160.0)));
    }
    assert_eq!(scrolls, 0, "the undo row is in view at 800x480 without dragging");
    w.step("revert", "Undo changes", Press::Row("Undo changes"));
    assert_eq!(w.p.model.sound().engine, Kind::Fm);
    assert_eq!(w.p.model.sound().name, "soft sine");
    assert_eq!(w.p.model.mode, Mode::Synth);
    w.finish();
}
