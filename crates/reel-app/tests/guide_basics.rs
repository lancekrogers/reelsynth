//! The hardware guide's first chapters (the keys, the synth, envelope, effect and modulator,
//! drum, mixer and tempo) press by press, through the window in the hardware layout.

mod common;
mod glue;

use glue::*;
use reel_app::panel::{Control, Mode};

fn names(g: &Glue) -> [String; 4] {
    g.view().encoders.map(|e| e.name)
}

fn shifted(g: &mut Glue, c: Control) {
    g.press(Control::Shift);
    g.press(c);
}

#[test]
fn basics_a_mode_key_then_the_keys_play_its_sounds() {
    for mode in [Mode::Synth, Mode::Drum] {
        let mut g = Glue::new("gb-play");
        g.press(Control::Mode(mode));
        let at = g.key_at(0);
        g.mouse_down(at);
        let heard = g.listen(0.3);
        g.mouse_up(at);
        assert!(rms(&heard) > 0.005, "{mode:?}");
    }
}

#[test]
fn basics_t1_to_t4_change_meaning_with_the_mode() {
    let mut g = Glue::new("gb-t-keys");
    let pages = ["engine", "envelope", "effect", "modulator"];
    for (t, want) in pages.iter().enumerate() {
        g.press(Control::T(t));
        assert_eq!(g.view().page, t);
        assert!(g.view().page_names[t].to_lowercase().contains(want), "{:?}", g.view().page_names);
    }
    g.press(Control::Mode(Mode::Mixer));
    for (t, want) in ["mix", "eq", "effect", "out"].iter().enumerate() {
        g.press(Control::T(t));
        assert!(g.view().page_names[t].to_lowercase().contains(want), "{:?}", g.view().page_names);
    }
}

#[test]
fn basics_each_encoder_changes_its_own_parameter() {
    let mut g = Glue::new("gb-encoders");
    for i in 0..4 {
        let before = g.view().encoders[i].value.clone();
        g.turn_drag(i, 6);
        assert_ne!(before, g.view().encoders[i].value, "encoder {i}");
    }
}

#[test]
fn basics_keys_1_to_8_load_their_sounds() {
    let mut g = Glue::new("gb-slots");
    let first = g.view().sound_name;
    g.press(Control::Sound(3));
    assert_eq!(g.view().selected_sound, Some(3));
    assert_ne!(first, g.view().sound_name);
}

#[test]
fn basics_shift_and_a_sound_key_open_the_sound_list() {
    let mut g = Glue::new("gb-presets");
    shifted(&mut g, Control::Sound(1));
    assert!(g.view().list.is_some(), "{}", g.status());
}

#[test]
fn basics_holding_a_sound_key_saves_the_sound() {
    let mut g = Glue::new("gb-save");
    g.long_press(Control::Sound(0), 2.3);
    assert!(g.status().to_lowercase().contains("saved"), "{}", g.status());
}

#[test]
fn basics_shift_and_t1_choose_the_engine_and_t1_confirms() {
    let mut g = Glue::new("gb-engine");
    let before = g.app.panel.model.sound().engine;
    let env = g.app.panel.model.sound().env;
    shifted(&mut g, Control::T(0));
    assert!(g.view().list.is_some(), "{}", g.status());
    g.turn_drag(0, 1);
    g.press(Control::T(0));
    assert!(g.view().list.is_none(), "{}", g.status());
    assert_ne!(before, g.app.panel.model.sound().engine, "{}", g.status());
    assert_eq!(env, g.app.panel.model.sound().env, "only the engine changes");
}

#[test]
fn basics_the_fm_engine_s_encoders_are_named_as_in_the_guide() {
    let g = Glue::new("gb-fm");
    assert_eq!(names(&g), ["amount", "frequency", "topology", "detune"]);
}

#[test]
fn basics_t2_is_the_envelope_and_shift_its_play_settings() {
    let mut g = Glue::new("gb-env");
    g.press(Control::T(1));
    assert_eq!(names(&g), ["attack", "decay", "sustain", "release"]);
    g.press(Control::Shift);
    g.idle(2);
    let shifted = names(&g);
    g.app.panel.model.act(reel_app::panel::Action::Release(Control::Shift));
    assert_eq!(shifted, ["play mode", "portamento", "bend range", "volume"]);
}

#[test]
fn basics_t3_and_t4_switch_the_effect_and_modulator_on_and_off() {
    let mut g = Glue::new("gb-fx");
    for t in [2, 3] {
        g.press(Control::T(t));
        let on = |g: &Glue| {
            if t == 2 { g.app.panel.model.sound().effect.on } else { g.app.panel.model.sound().modulator.on }
        };
        let a = on(&g);
        g.press(Control::T(t));
        assert_ne!(a, on(&g), "T{} again toggles: {}", t + 1, g.status());
        shifted(&mut g, Control::T(t));
        assert!(g.view().list.is_some(), "SHIFT and T{} choose: {}", t + 1, g.status());
        g.press(Control::T(t));
        assert!(g.view().list.is_none(), "T{} confirms: {}", t + 1, g.status());
    }
}

#[test]
fn basics_mixer_encoders_set_track_levels_and_shift_mutes() {
    let mut g = Glue::new("gb-mixer");
    g.press(Control::Mode(Mode::Mixer));
    g.press(Control::T(0));
    let before = g.view().encoders[1].value.clone();
    g.turn_drag(1, -6);
    assert_ne!(before, g.view().encoders[1].value);
    shifted(&mut g, Control::T(2));
    assert!(g.status().to_lowercase().contains("mute"), "{}", g.status());
}

#[test]
fn basics_the_tempo_key_and_blue_set_the_bpm() {
    let mut g = Glue::new("gb-tempo");
    g.press(Control::Tempo);
    let bpm = g.app.panel.model.tempo.bpm;
    g.turn_drag(0, 5);
    assert_ne!(bpm, g.app.panel.model.tempo.bpm, "{}", g.status());
}

#[test]
fn basics_shift_and_the_mixer_key_show_the_sound_path() {
    let mut g = Glue::new("gb-path");
    shifted(&mut g, Control::Mode(Mode::Mixer));
    assert!(g.status().to_lowercase().contains("path") || g.shows("path"), "{}", g.status());
}

/// Opens a chooser with SHIFT and T`t`, picks the row named `label` and confirms with T`t`.
fn choose(g: &mut Glue, t: usize, label: &str) {
    shifted(g, Control::T(t));
    g.row(label);
    if g.view().list.is_some() {
        g.press(Control::T(t));
    }
    assert!(g.view().list.is_none(), "{label}: {}", g.status());
}

fn each_encoder_turns(g: &mut Glue, what: &str) {
    for i in 0..4 {
        let before = g.view().encoders[i].value.clone();
        g.turn_drag(i, 8);
        if g.view().encoders[i].value == before {
            g.turn_drag(i, -16);
        }
        assert_ne!(before, g.view().encoders[i].value, "{what}: encoder {i}");
    }
}

#[test]
fn basics_each_built_engine_names_and_turns_its_encoders_as_in_the_guide() {
    let mut g = Glue::new("gb-engines");
    let want: [(&str, [&str; 4]); 3] = [
        ("Phase", ["phase shift", "distortion", "phase filter", "phase tilt"]),
        ("String", ["tension", "impulse decay", "detune", "impulse type"]),
        ("Sampler", ["start", "loop in", "loop out", "end"]),
    ];
    for (label, names_) in want {
        g.press(Control::Sound(0));
        choose(&mut g, 0, label);
        g.press(Control::T(0));
        assert_eq!(names(&g), names_.map(String::from), "{label}");
        if label != "Sampler" {
            each_encoder_turns(&mut g, label);
        } else {
            g.press(Control::Shift);
            g.idle(2);
            let shifted = names(&g);
            g.app.panel.model.act(reel_app::panel::Action::Release(Control::Shift));
            assert_eq!(shifted, ["direction", "fine tune", "loop fade", "gain"]);
        }
    }
}

#[test]
fn basics_each_built_effect_and_modulator_turns_its_encoders() {
    let mut g = Glue::new("gb-modules");
    let effects = &["Delay", "Reverb", "Low-pass drive"][..];
    let modulators = &["Value", "Tremolo", "Velocity", "Follower", "Randomiser", "MIDI controllers"][..];
    for (t, labels) in [(2, effects), (3, modulators)] {
        for &label in labels {
            choose(&mut g, t, label);
            each_encoder_turns(&mut g, label);
        }
    }
}

#[test]
fn basics_shift_and_the_mixer_encoders_pan_the_tracks() {
    let mut g = Glue::new("gb-pan");
    g.press(Control::Mode(Mode::Mixer));
    g.press(Control::T(0));
    g.press(Control::Shift);
    let before = g.view().encoders[0].value.clone();
    g.turn_drag(0, 6);
    assert!(
        g.view().encoders[0].name.to_lowercase().contains("pan") || g.status().to_lowercase().contains("pan"),
        "{}",
        g.status()
    );
    assert_ne!(before, g.view().encoders[0].value);
}

#[test]
fn basics_the_modulators_taps_and_shift_presses_step_what_the_guide_says() {
    let mut g = Glue::new("gb-mod-taps");
    let value = |g: &Glue, i: usize| g.view().encoders[i].value.clone();
    choose(&mut g, 3, "Value");
    let shape = |g: &Glue| reel_core::modulation::options(&g.app.panel.model.sound().modulator).shape;
    let before = shape(&g);
    let at = g.encoder(0);
    g.click(at);
    assert_ne!(shape(&g), before, "blue tapped: {}", g.status());
    let before = value(&g, 3);
    let at = g.encoder(3);
    g.click(at);
    assert_ne!(value(&g, 3), before, "orange tapped: {}", g.status());
    for (label, e) in [("Value", 0), ("Tremolo", 0), ("Tremolo", 3), ("Randomiser", 0)] {
        choose(&mut g, 3, label);
        g.press(Control::Shift);
        let before = value(&g, e);
        g.turn_drag(e, 3);
        assert_ne!(value(&g, e), before, "{label}: SHIFT and encoder {e}: {}", g.status());
        g.press(Control::Shift);
    }
}
