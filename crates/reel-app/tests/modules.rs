mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Model, RowAction, View};
use reel_core::{Command, EffectKind, ModKind};

fn model(tmp: &TempDir, host: &FakeHost) -> Model {
    open(tmp, host).model
}

fn shown(m: &Model) -> Vec<(String, String)> {
    View::of(m).encoders.iter().map(|e| (e.name.clone(), e.value.clone())).collect()
}

fn choose(m: &mut Model, t: usize, row: usize) {
    press(m, Control::Shift);
    press(m, Control::T(t));
    m.act(Action::Row(RowAction::Tap(row)));
    m.act(Action::Row(RowAction::Tap(row)));
}

fn turn(m: &mut Model, encoder: usize, steps: i32) {
    m.act(Action::Turn { encoder, steps });
}

fn last_voice(host: &FakeHost) -> reel_core::Voice {
    host.0
        .borrow()
        .sent
        .iter()
        .rev()
        .find_map(|c| match c {
            Command::Sound(v) => Some(*v),
            _ => None,
        })
        .expect("a sound was sent")
}

#[test]
fn every_effect_and_modulator_names_its_encoders_in_plain_words() {
    let tmp = TempDir::new("module-names");
    let host = FakeHost::with(lists());
    let mut m = model(&tmp, &host);
    let names = |m: &Model| shown(m).into_iter().map(|(n, _)| n).collect::<Vec<_>>();
    for (row, want) in [
        (0, ["time", "speed", "feedback", "level"]),
        (1, ["tone", "size", "damping", "mix"]),
        (2, ["cutoff", "drive", "resonance", "output"]),
    ] {
        choose(&mut m, 2, row);
        assert_eq!(names(&m), want);
        assert!(m.sound().effect.on);
    }
    for (row, want) in [
        (0, ["speed", "amount", "target", "value"]),
        (1, ["speed", "pitch", "volume", "envelope"]),
        (2, ["amount", "volume", "target", "value"]),
    ] {
        choose(&mut m, 3, row);
        assert_eq!(names(&m), want);
    }
    choose(&mut m, 3, 1);
    press(&mut m, Control::Shift);
    assert_eq!(names(&m), ["fine speed", "clock", "restart", "shape"]);
}

#[test]
fn turning_a_module_value_reaches_the_sound_engine_and_says_what_it_is() {
    let tmp = TempDir::new("module-send");
    let host = FakeHost::with(lists());
    let mut m = model(&tmp, &host);
    choose(&mut m, 2, 0);
    let before = last_voice(&host).effect;
    assert!(before.on && before.kind == EffectKind::Delay, "choosing switches the effect on in the engine");
    turn(&mut m, 2, 5);
    let after = last_voice(&host).effect;
    assert!(after.params[2] > before.params[2]);
    assert!(m.status.starts_with("feedback"), "{}", m.status);
    press(&mut m, Control::T(2));
    assert!(!last_voice(&host).effect.on, "T3 again switches it off in the engine");
    turn(&mut m, 2, 1);
    assert!(m.status.contains("the effect is off"), "a turn not heard says why: {}", m.status);
}

#[test]
fn delay_time_follows_the_tempo_with_a_tap_and_shows_divisions() {
    let tmp = TempDir::new("delay-sync");
    let host = FakeHost::with(lists());
    let mut m = model(&tmp, &host);
    choose(&mut m, 2, 0);
    assert!(shown(&m)[0].1.ends_with("ms"), "{:?}", shown(&m)[0]);
    press(&mut m, Control::Encoder(0));
    assert!(last_voice(&host).effect.shifted[0] >= 0.5);
    let mut seen = Vec::new();
    turn(&mut m, 0, -50);
    for _ in 0..12 {
        seen.push(shown(&m)[0].1.clone());
        turn(&mut m, 0, 1);
    }
    seen.dedup();
    assert_eq!(seen.len(), 11, "one division per detent: {seen:?}");
    assert!(seen.contains(&"1/4".to_string()) && seen.contains(&"1/16".to_string()), "{seen:?}");
    press(&mut m, Control::Encoder(0));
    assert!(shown(&m)[0].1.ends_with(" s") || shown(&m)[0].1.ends_with("ms"));
}

#[test]
fn a_value_modulator_walks_its_targets_and_names_the_value_it_moves() {
    let tmp = TempDir::new("value-targets");
    let host = FakeHost::with(lists());
    let mut m = model(&tmp, &host);
    choose(&mut m, 3, 0);
    assert_eq!(m.sound().modulator.kind, ModKind::Value);
    let value = |m: &Model| shown(m)[3].1.clone();
    assert_eq!(shown(&m)[2].1, "engine");
    assert_eq!(value(&m), "FM amount");
    turn(&mut m, 2, 1);
    assert_eq!(shown(&m)[2].1, "envelope");
    turn(&mut m, 3, 2);
    assert_eq!(value(&m), "sustain");
    turn(&mut m, 2, 1);
    assert_eq!(shown(&m)[2].1, "effect");
    assert_eq!(value(&m), "feedback", "the effect's third value is the delay feedback");
    press(&mut m, Control::Shift);
    turn(&mut m, 1, 1);
    assert_eq!(shown(&m)[1].1, "tempo");
    press(&mut m, Control::Shift);
    assert!(shown(&m)[0].1.contains('/'), "speed is a division of the beat: {:?}", shown(&m)[0]);
    let v = last_voice(&host).modulator;
    assert!(v.shifted[1] >= 0.5, "the clock reached the engine");
}

#[test]
fn module_values_survive_saving_and_loading_the_sound() {
    let tmp = TempDir::new("module-save");
    let host = FakeHost::with(lists());
    let mut m = model(&tmp, &host);
    choose(&mut m, 2, 1);
    turn(&mut m, 1, 7);
    choose(&mut m, 3, 1);
    press(&mut m, Control::Shift);
    turn(&mut m, 3, 2);
    press(&mut m, Control::Shift);
    let s = m.sound().clone();
    reel_app::panel::run_cmd(&mut m, reel_app::panel::Cmd::Save);
    assert!(m.status.starts_with("Saved"), "{}", m.status);
    let presets = reel_core::Presets::open(&tmp.dirs().sounds()).unwrap();
    let (found, bad) = presets.list().unwrap();
    assert!(bad.is_empty());
    let back = found.into_iter().map(|(_, s)| s).next().expect("the saved sound is listed");
    assert_eq!(back.effect, s.effect);
    assert_eq!(back.modulator, s.modulator);
    assert!(back.modulator.shifted[0] > 0.0, "the SHIFT row was kept: {:?}", back.modulator);
}
