mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Cmd, Control, Mode, View, run_cmd};
use reel_app::ui::Panel;

/// Taps the on-screen key labelled `label`.
fn tap(p: &mut Panel, size: [f32; 2], label: &str) {
    let (_, l) = shot(p, size, vec![], None, "");
    let caps = p.model.naming.as_ref().is_some_and(|n| n.caps);
    let k = l.type_keys(caps).into_iter().find(|k| k.label == label).unwrap_or_else(|| panic!("no key {label}"));
    shot(p, size, click(k.rect.center()), None, "");
}

fn type_word(p: &mut Panel, size: [f32; 2], word: &str) {
    for c in word.chars() {
        let caps = p.model.naming.as_ref().is_some_and(|n| n.caps);
        if c.is_ascii_alphabetic() && c.is_ascii_uppercase() != caps {
            tap(p, size, if caps { "abc" } else { "ABC" });
        }
        tap(p, size, &if c == ' ' { "Space".to_string() } else { c.to_string() });
    }
}

#[test]
fn a_sound_is_named_and_saved_by_touch_alone() {
    for (size_name, size) in SIZES {
        let tmp = TempDir::new("name-sound");
        let host = FakeHost::with(lists());
        let mut p = open(&tmp, &host);
        common::press(&mut p.model, Control::Sound(2));
        run_cmd(&mut p.model, Cmd::SaveNamed);
        assert!(View::of(&p.model).typing, "{size_name}");
        let old = p.model.sound().name.clone();
        for _ in 0..old.chars().count() {
            tap(&mut p, size, "Delete");
        }
        assert_eq!(p.model.naming.as_ref().unwrap().buf, "");
        type_word(&mut p, size, "Low Brass 2");
        let dir = png_dir("naming");
        let (texts, _) = shot(&mut p, size, vec![], dir.as_deref(), &format!("sound-{size_name}"));
        assert_fits(&texts, size_name);
        assert!(texts.iter().any(|t| t.text == "Low Brass 2_"), "{size_name}: the field shows the name");
        tap(&mut p, size, "Done");
        assert!(p.model.naming.is_none());
        assert_eq!(p.model.sound().name, "Low Brass 2");
        assert_eq!(p.model.bank().selected(), 2);
        assert!(!p.model.bank().slot(2).changed(), "saved");
        assert!(tmp.files().iter().any(|f| f.ends_with("Low-Brass-2.sound")), "{:?}", tmp.files());
        assert!(p.model.status.contains("Saved synth sound 3 as Low Brass 2"), "{}", p.model.status);
    }
}

#[test]
fn a_tape_is_renamed_by_touch_and_cancel_keeps_the_old_name() {
    let (size_name, size) = SIZES[2];
    let tmp = TempDir::new("name-tape");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    common::press(&mut p.model, Control::Mode(Mode::Tape));
    run_cmd(&mut p.model, Cmd::Tapes);
    reel_app::panel::browser::run(&mut p.model, reel_app::panel::browser::Item::Rename);
    assert!(p.model.naming.as_ref().unwrap().caps, "{size_name}: an empty name starts with a capital");
    tap(&mut p, size, "D");
    assert!(!p.model.naming.as_ref().unwrap().caps, "then small letters");
    type_word(&mut p, size, "emo 1");
    tap(&mut p, size, "Done");
    assert_eq!(p.model.tape.tape.name, "Demo 1");

    reel_app::panel::browser::run(&mut p.model, reel_app::panel::browser::Item::Rename);
    type_word(&mut p, size, "x");
    tap(&mut p, size, "Cancel");
    assert_eq!(p.model.tape.tape.name, "Demo 1");
    assert_eq!(p.model.status, "Name unchanged");
}

#[test]
fn while_a_name_is_typed_the_panel_waits_and_menu_cancels() {
    let tmp = TempDir::new("name-wait");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    run_cmd(&mut p.model, Cmd::SaveNamed);
    common::press(&mut p.model, Control::Mode(Mode::Tape));
    assert_eq!(p.model.mode, Mode::Synth, "a mode key does nothing while typing");
    assert!(p.model.status.starts_with("Finish the name first"), "{}", p.model.status);
    let (_, l) = shot(&mut p, SIZES[1].1, vec![], None, "");
    let key = l.keys()[0].1.center();
    shot(&mut p, SIZES[1].1, click(key), None, "");
    assert!(!p.model.played, "the keyboard strip is under the typing sheet");
    common::press(&mut p.model, Control::Menu);
    assert!(p.model.naming.is_none());
    assert_eq!(p.model.status, "Name unchanged");
}

#[test]
fn an_empty_name_is_refused_and_the_old_one_kept() {
    let tmp = TempDir::new("name-empty");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let old = p.model.sound().name.clone();
    run_cmd(&mut p.model, Cmd::SaveNamed);
    for _ in 0..old.chars().count() {
        tap(&mut p, SIZES[0].1, "Delete");
    }
    tap(&mut p, SIZES[0].1, "Space");
    tap(&mut p, SIZES[0].1, "Done");
    assert_eq!(p.model.sound().name, old);
    assert!(p.model.status.contains("needs at least one letter"), "{}", p.model.status);
}
