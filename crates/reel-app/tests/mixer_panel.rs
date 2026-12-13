//! Mixer mode on the panel: MIDI controllers, a plain launch bringing the mix back, the tape's
//! tricks on keys 1-8, and the sound path naming what is at zero.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Mode, Model, View, coach_line};
use reel_audio::MidiEvent;
use reel_core::{Command, EffectKind};

fn midi(host: &FakeHost, m: &mut Model, controller: u8, value: u8, t: f64) {
    host.midi_in(MidiEvent::ControlChange { channel: 0, controller, value });
    m.act(Action::Tick(t));
}

fn with_midi(tmp: &TempDir, host: &FakeHost) -> Model {
    let mut m = open(tmp, host).model;
    m.settings.set("midi.input", Some("fake-midi-1"));
    reel_app::panel::settings_page::apply_midi(&mut m);
    m
}

#[test]
fn midi_controllers_reach_the_envelope_effect_modulator_master_effect_and_sound_mode() {
    let tmp = TempDir::new("mix-cc");
    let host = FakeHost::with(lists());
    let mut m = with_midi(&tmp, &host);
    midi(&host, &mut m, 50, 127, 1.0);
    assert!(m.status.starts_with("attack"), "CC 50 is the attack: {}", m.status);
    let attack = reel_app::panel::Param::Attack.position(m.sound());
    assert!((attack - 1.0).abs() < 0.01, "{attack}");
    midi(&host, &mut m, 53, 127, 1.05);
    assert!(reel_app::panel::Param::Release.position(m.sound()) > 0.99, "CC 53 is the release");
    midi(&host, &mut m, 53, 0, 1.1);
    assert!(reel_app::panel::Param::Release.position(m.sound()) < 0.2, "and all the way down");
    midi(&host, &mut m, 57, 0, 1.2);
    assert!(reel_app::panel::Param::Effect(3).position(m.sound()) < 0.01, "CC 57 is the effect's fourth");
    midi(&host, &mut m, 58, 127, 1.3);
    assert!(reel_app::panel::Param::Modulator(0).position(m.sound()) > 0.99, "CC 58 is the modulator's first");
    let before = m.mixer.mix.fx.params;
    midi(&host, &mut m, 71, 0, 1.4);
    assert_ne!(m.mixer.mix.fx.params, before, "CC 71 moves the master effect");
    assert!(m.status.starts_with("Master"), "{}", m.status);
    assert!(host.0.borrow().sent.iter().any(|c| matches!(c, Command::Mix(x) if x.fx.params == m.mixer.mix.fx.params)));
    midi(&host, &mut m, 93, 100, 1.5);
    assert_eq!((m.mode, m.sound_mode), (Mode::Drum, Mode::Drum), "CC 93 high plays the drum sound");
    midi(&host, &mut m, 93, 10, 1.6);
    assert_eq!(m.sound_mode, Mode::Synth, "and low the synth sound");
    press(&mut m, Control::Mode(Mode::Mixer));
    midi(&host, &mut m, 93, 100, 1.7);
    assert_eq!((m.mode, m.sound_mode), (Mode::Mixer, Mode::Drum), "in mixer mode the screen stays");
}

#[test]
fn the_encoder_controllers_follow_the_mixer_page_with_takeover() {
    let tmp = TempDir::new("mix-knob");
    let host = FakeHost::with(lists());
    let mut m = with_midi(&tmp, &host);
    m.settings.set("takeover", Some("pickup"));
    press(&mut m, Control::Mode(Mode::Mixer));
    midi(&host, &mut m, 46, 0, 1.0);
    assert_eq!(m.mixer.mix.tracks[0].level, 80.0, "pick-up waits for the knob to reach the level");
    for (k, v) in [100u8, 102, 104, 110].into_iter().enumerate() {
        midi(&host, &mut m, 46, v, 1.1 + k as f64 * 0.1);
    }
    assert!(m.mixer.mix.tracks[0].level > 82.0, "{}", m.mixer.mix.tracks[0].level);
    press(&mut m, Control::T(3));
    midi(&host, &mut m, 48, 0, 2.0);
    midi(&host, &mut m, 48, 64, 2.1);
    assert!(m.mixer.mix.out.drive > 0.4, "CC 48 is the drive on the master out page: {}", m.mixer.mix.out.drive);
}

#[test]
fn a_plain_launch_brings_the_mix_back_and_sends_it_to_the_output() {
    let tmp = TempDir::new("mix-keep");
    let host = FakeHost::with(lists());
    let mut m = open(&tmp, &host).model;
    press(&mut m, Control::Mode(Mode::Mixer));
    m.act(Action::Turn { encoder: 2, steps: -30 });
    press(&mut m, Control::Shift);
    press(&mut m, Control::T(0));
    press(&mut m, Control::T(2));
    press(&mut m, Control::T(2));
    m.act(Action::Turn { encoder: 1, steps: 7 });
    let mix = m.mixer.mix;
    assert!(mix.tracks[0].mute && mix.tracks[2].level == 50.0 && mix.fx.on, "{mix:?}");
    m.save_now();
    drop(m);
    let host2 = FakeHost::with(lists());
    let m2 = open(&tmp, &host2).model;
    assert_eq!(m2.mixer.mix, mix, "the mix comes back exactly");
    assert_eq!((m2.mode, m2.page()), (Mode::Mixer, 2), "on the page it was left on");
    let sent = host2.0.borrow().sent.clone();
    assert!(sent.contains(&Command::Mix(mix)), "the output hears the mix from the start");
}

#[test]
fn in_mixer_mode_keys_one_to_eight_are_the_tapes_tricks() {
    let tmp = TempDir::new("mix-keys");
    let host = FakeHost::with(lists());
    let mut m = open(&tmp, &host).model;
    press(&mut m, Control::Mode(Mode::Mixer));
    let v = View::of(&m);
    assert_eq!(v.sound_keys[2], "loop", "{:?}", v.sound_keys);
    press(&mut m, Control::Sound(2));
    assert!(m.tape.live.looping || m.status.to_lowercase().contains("loop"), "{}", m.status);
    let sound = m.bank().selected();
    press(&mut m, Control::Sound(5));
    assert_eq!(m.bank().selected(), sound, "keys do not change the sound in mixer mode");
}

#[test]
fn the_sound_path_names_every_level_at_zero() {
    let tmp = TempDir::new("mix-path");
    let host = FakeHost::with(lists());
    let mut m = open(&tmp, &host).model;
    press(&mut m, Control::Mode(Mode::Mixer));
    press(&mut m, Control::T(3));
    m.act(Action::Turn { encoder: 0, steps: -99 });
    m.act(Action::Turn { encoder: 1, steps: -99 });
    press(&mut m, Control::T(0));
    m.act(Action::Turn { encoder: 1, steps: -99 });
    press(&mut m, Control::Shift);
    press(&mut m, Control::Mode(Mode::Mixer));
    assert!(m.mixer.path, "SHIFT + MIXER opens the sound path");
    let coach = coach_line(&m);
    assert!(coach.contains("track 2's level is 0"), "{coach}");
    let problems = reel_app::panel::mixer::problems(&m);
    assert!(problems.iter().any(|p| p.contains("master out is at 0 on both sides")), "{problems:?}");
    let stops: Vec<String> =
        View::of(&m).mixer.unwrap().path.unwrap().into_iter().filter(|s| s.stops).map(|s| s.short).collect();
    assert_eq!(stops, ["T2", "out"]);
    m.act(Action::Turn { encoder: 0, steps: 3 });
    assert!(m.status.contains("only shows"), "{}", m.status);
    press(&mut m, Control::Back);
    assert!(!m.mixer.path, "Esc closes it");
    let volume = m.mixer.mix.volume;
    m.mixer.mix.volume = 0.0;
    let problems = reel_app::panel::mixer::problems(&m);
    assert!(problems.iter().any(|p| p.contains("the volume is 0")), "{problems:?}");
    m.mixer.mix.volume = volume;
    press(&mut m, Control::Shift);
    press(&mut m, Control::T(2));
    assert!(m.mixer.mix.tracks[2].mute, "SHIFT + T3 on the mixer page mutes track 3: {}", m.status);
    assert!(coach_line(&m).contains("Track 3 is muted"), "{}", coach_line(&m));
}

#[test]
fn the_master_effect_chooser_changes_only_the_master() {
    let tmp = TempDir::new("mix-fx");
    let host = FakeHost::with(lists());
    let mut m = open(&tmp, &host).model;
    let sound_fx = m.sound().effect;
    press(&mut m, Control::Mode(Mode::Mixer));
    press(&mut m, Control::T(2));
    press(&mut m, Control::Shift);
    press(&mut m, Control::T(2));
    let v = View::of(&m);
    assert_eq!(v.list.as_ref().unwrap().title, "Master effect");
    m.act(Action::Row(reel_app::panel::RowAction::Move(-2)));
    press(&mut m, Control::T(2));
    assert_eq!(m.mixer.mix.fx.kind, EffectKind::Delay);
    assert!(m.mixer.mix.fx.on, "a chosen master effect is on");
    assert_eq!(m.sound().effect, sound_fx, "the sound's own effect is untouched");
}
