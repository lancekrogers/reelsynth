//! The modulators' screens: each encoder moves its part of the picture, a tap steps what the
//! guide says it steps, MIDI controllers arrive, and the follower opens the sound input only
//! when it is confirmed and never makes it heard.

#![cfg(not(feature = "release"))]

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Cmd, Control, Mode, Model, Skin, Source, View, coach_line};
use reel_app::ui::Panel;
use reel_audio::MidiEvent;
use reel_core::modulation::{Target, destination, follows_input, options, randomised, route};
use reel_core::{ModKind, Voice};
use reel_dsp::analysis::{peak_freq, rms, tone};
use reel_dsp::lfo::{Shape, free_hz};
use reel_dsp::{Frame, Kind};

fn names(m: &Model) -> [String; 4] {
    View::of(m).encoders.map(|e| e.name)
}

fn values(m: &Model) -> [String; 4] {
    View::of(m).encoders.map(|e| e.value)
}

fn shifted(m: &mut Model, c: Control) {
    m.act(Action::Press(Control::Shift));
    press(m, c);
    m.act(Action::Release(Control::Shift));
}

fn turn(m: &mut Model, encoder: usize, steps: i32) {
    m.act(Action::Turn { encoder, steps });
}

fn choose(m: &mut Model, kind: ModKind) {
    shifted(m, Control::T(3));
    turn(m, 0, -20);
    turn(m, 0, ModKind::ALL.iter().position(|k| *k == kind).unwrap() as i32);
    press(m, Control::T(3));
    assert_eq!(m.sound().modulator.kind, kind, "{}", m.status);
    assert!(m.sound().modulator.on && m.page() == 3);
}

fn panel(tmp: &TempDir, host: &FakeHost, kind: ModKind) -> Panel {
    let mut p = open(tmp, host);
    choose(&mut p.model, kind);
    p
}

fn hearing(freq: f64, level: f64) -> FakeHost {
    let host = FakeHost::with(lists());
    host.0.borrow_mut().input_script = (0..48_000 * 30)
        .map(|i| [(level * (std::f64::consts::TAU * freq * i as f64 / 48_000.0).sin()) as f32; 2])
        .collect::<Vec<Frame>>();
    host
}

fn run(p: &mut Panel, host: &FakeHost, frames: usize) -> Vec<f32> {
    let mut out = Vec::new();
    for _ in 0..frames.div_ceil(2_400) {
        out.extend(host.render(2_400).chunks(2).map(|f| f[0]));
        p.model.act(Action::Tick(p.model.now + 0.05));
    }
    out
}

fn last_voice(host: &FakeHost) -> Voice {
    let f = host.0.borrow();
    let voice = |c: &reel_core::Command| if let reel_core::Command::Sound(v) = c { Some(*v) } else { None };
    f.sent.iter().rev().find_map(voice).expect("a sound was sent")
}

#[test]
fn each_new_modulator_names_its_encoders_and_starts_where_it_is_heard() {
    for (kind, title, plain, shift) in [
        (ModKind::Follower, "Follower", ["source", "amount", "target", "value"], None),
        (
            ModKind::Randomiser,
            "Randomiser",
            ["speed", "amount", "target", "envelope"],
            Some(["fine speed", "clock", "restart", "value"]),
        ),
        (
            ModKind::MidiControllers,
            "MIDI controllers",
            ["CC 1", "CC 2", "CC 3", "CC 4"],
            Some(["CC 1 to", "CC 2 to", "CC 3 to", "CC 4 to"]),
        ),
    ] {
        let tmp = TempDir::new("mod-names");
        let host = FakeHost::with(lists());
        let mut p = panel(&tmp, &host, kind);
        assert_eq!(names(&p.model), plain.map(String::from));
        assert!(host.0.borrow().inputs_opened.is_empty());
        press(&mut p.model, Control::Shift);
        assert_eq!(names(&p.model), shift.unwrap_or(plain).map(String::from), "{title} with SHIFT");
        let (texts, _) = shot(&mut p, WALK_SIZE, vec![], None, "");
        assert!(texts.iter().any(|t| t.text.contains(title)), "{title}: {texts:?}");
    }
}

#[test]
fn each_encoder_moves_its_own_part_of_the_modulators_pictures() {
    for (kind, turns) in [
        (ModKind::Follower, [(0, 1), (20, 80), (0, 3), (0, 2)]),
        (ModKind::Randomiser, [(20, 80), (20, 80), (0, 3), (20, 80)]),
        (ModKind::MidiControllers, [(0, 3), (0, 2), (0, 3), (0, 1)]),
    ] {
        let tmp = TempDir::new("mod-picture");
        let mut p = panel(&tmp, &FakeHost::with(lists()), kind);
        for (encoder, (_, to)) in turns.into_iter().enumerate() {
            for (e, (from, _)) in turns.into_iter().enumerate() {
                set(&mut p, e, from);
            }
            let before = drawn_in(&mut p, WALK_SIZE, HUES[encoder]);
            set(&mut p, encoder, to);
            let after = drawn_in(&mut p, WALK_SIZE, HUES[encoder]);
            assert!(!after.is_empty(), "{kind:?}: nothing in encoder {encoder}'s colour");
            assert_ne!(before, after, "{kind:?}: encoder {encoder} moves nothing in its colour");
        }
    }
}

#[test]
fn a_tap_on_orange_picks_the_randomisers_value_and_shift_has_its_fine_speed_and_clock() {
    let tmp = TempDir::new("mod-random");
    let host = FakeHost::with(lists());
    let mut p = panel(&tmp, &host, ModKind::Randomiser);
    let m = &mut p.model;
    let mut seen = Vec::new();
    for _ in 0..6 {
        press(m, Control::Encoder(3));
        seen.push(randomised(&last_voice(&host).modulator).1);
    }
    assert_eq!(seen, [Some(0), Some(1), Some(2), Some(3), None, Some(0)], "each value, then all");
    assert!(m.status.starts_with("value: FM amount"), "{}", m.status);
    turn(m, 2, 3);
    assert_eq!(randomised(&m.sound().modulator).0, Target::Main);
    press(m, Control::Shift);
    let was = m.sound().modulator.params[0];
    turn(m, 0, 1);
    let moved = m.sound().modulator.params[0] - was;
    assert!(moved > 0.0 && moved < 0.002, "a tenth of a step: {moved}");
    turn(m, 1, 1);
    assert_eq!(values(m)[0], View::of(m).encoders[0].value);
    assert!(values(m)[0].contains('/'), "on the tempo, whole divisions: {:?}", values(m));
    turn(m, 2, 1);
    assert_eq!(values(m)[2], "free");
    let o = options(&last_voice(&host).modulator);
    assert!(o.tempo && o.free);
}

#[test]
fn the_tremolos_shift_row_is_fine_speed_and_shape() {
    let tmp = TempDir::new("mod-tremolo");
    let host = FakeHost::with(lists());
    let mut p = panel(&tmp, &host, ModKind::Tremolo);
    let m = &mut p.model;
    let speed = |host: &FakeHost| free_hz(last_voice(host).modulator.params[0]);
    let start = speed(&host);
    turn(m, 0, 1);
    let coarse = speed(&host) / start;
    press(m, Control::Shift);
    assert_eq!(names(m), ["fine speed", "clock", "restart", "shape"].map(String::from));
    let start = speed(&host);
    turn(m, 0, 1);
    let fine = speed(&host) / start;
    assert!(fine > 1.0 && (fine.ln() - 0.1 * coarse.ln()).abs() < 1e-3, "{fine} a fine step, {coarse} a whole one");
    turn(m, 3, -10);
    let mut shapes = Vec::new();
    for _ in 0..5 {
        shapes.push(options(&last_voice(&host).modulator).shape);
        assert_eq!(values(m)[3], shapes.last().unwrap().name());
        turn(m, 3, 1);
    }
    assert_eq!(shapes, [Shape::Sine, Shape::Saw, Shape::Exp, Shape::Square, Shape::Blip]);
}

#[test]
fn taps_on_the_value_modulator_change_its_shape_and_its_value() {
    let tmp = TempDir::new("mod-value");
    let host = FakeHost::with(lists());
    let mut p = panel(&tmp, &host, ModKind::Value);
    let m = &mut p.model;
    let shape = |host: &FakeHost| options(&last_voice(host).modulator).shape;
    let mut seen = vec![shape(&host)];
    for _ in 0..4 {
        press(m, Control::Encoder(0));
        seen.push(shape(&host));
        assert!(m.status.contains(shape(&host).name()), "{}", m.status);
    }
    let at = seen.iter().position(|s| *s == Shape::Square).unwrap();
    seen.truncate(4);
    seen.rotate_left(at);
    assert_eq!(seen, [Shape::Square, Shape::Ramp, Shape::Saw, Shape::Sine]);
    for want in [1, 2, 3, 0] {
        press(m, Control::Encoder(3));
        assert_eq!(destination(&last_voice(&host).modulator), (Target::Engine, want));
    }
    let before = m.sound().clone();
    for i in [1, 2] {
        press(m, Control::Encoder(i));
        assert!(m.status.starts_with(&names(m)[i]), "a tap elsewhere names the value: {}", m.status);
    }
    assert_eq!(m.sound().modulator, before.modulator, "and changes nothing");
    press(m, Control::Shift);
    assert_eq!(names(m), ["fine speed", "clock", "restart", "shape"].map(String::from));
    let was = free_hz(last_voice(&host).modulator.params[0]);
    turn(m, 0, 1);
    let ratio = free_hz(last_voice(&host).modulator.params[0]) / was;
    assert!(ratio > 1.0 && ratio < 1.02, "{ratio}");
    press(m, Control::Shift);
    press(m, Control::T(3));
    press(m, Control::Encoder(0));
    assert!(m.status.contains("off"), "a tap not heard says why: {}", m.status);
}

#[test]
fn midi_controllers_move_the_values_they_are_sent_to_and_outlive_the_output() {
    let tmp = TempDir::new("mod-cc");
    let host = FakeHost::with(lists());
    let mut p = panel(&tmp, &host, ModKind::MidiControllers);
    with_midi(&mut p);
    press(&mut p.model, Control::Shift);
    turn(&mut p.model, 1, 3);
    assert_eq!(values(&p.model)[1], "main");
    press(&mut p.model, Control::Shift);
    turn(&mut p.model, 1, -3);
    turn(&mut p.model, 1, 2);
    assert_eq!(values(&p.model)[1], "pitch");
    assert_eq!(route(&last_voice(&host).modulator, 1), (Target::Main, 2));
    p.model.act(Action::KeyDown { key: 9, source: Source::Mouse, position: None });
    let pitch = |p: &mut Panel| peak_freq(&run(p, &host, 48_000)[24_000..], 200.0, 1_000.0, 48_000.0);
    let plain = pitch(&mut p);
    host.midi_in(MidiEvent::ControlChange { channel: 0, controller: 2, value: 127 });
    assert!((pitch(&mut p) / plain - 2.0).abs() < 0.01, "an octave up at the top");
    assert_eq!(p.model.controllers[1], Some(127));
    assert!(p.model.status.contains("CC 2"), "{}", p.model.status);
    reel_app::panel::settings_page::apply_output(&mut p.model);
    p.model.act(Action::KeyUp { source: Source::Mouse });
    p.model.act(Action::KeyDown { key: 9, source: Source::Mouse, position: None });
    assert!((pitch(&mut p) / plain - 2.0).abs() < 0.01, "a new output knows where the controllers stand");
    host.0.borrow_mut().midi_channel = Some(3);
    host.midi_in(MidiEvent::ControlChange { channel: 0, controller: 2, value: 64 });
    assert!((pitch(&mut p) / plain - 2.0).abs() < 0.01, "another channel is not heard");
    host.midi_in(MidiEvent::ControlChange { channel: 3, controller: 2, value: 64 });
    assert!((pitch(&mut p) / plain - 1.0).abs() < 0.01);
}

fn with_midi(p: &mut Panel) {
    p.model.settings.set("midi.input", Some("fake-midi-1"));
    reel_app::panel::settings_page::apply_midi(&mut p.model);
}

#[test]
fn a_tap_on_orange_steps_the_value_the_follower_and_velocity_move() {
    for (kind, target) in [(ModKind::Follower, Target::Main), (ModKind::Velocity, Target::Effect)] {
        let tmp = TempDir::new("mod-tap");
        let host = FakeHost::with(lists());
        let mut p = panel(&tmp, &host, kind);
        turn(&mut p.model, 2, 3);
        for want in (1..target.values()).chain([0]) {
            press(&mut p.model, Control::Encoder(3));
            assert_eq!(destination(&last_voice(&host).modulator), (target, want), "{kind:?}");
        }
    }
}

#[test]
fn a_tap_on_a_screen_over_the_modulators_changes_nothing() {
    type Cover = (&'static str, fn(&mut Model), fn(&Model) -> bool);
    let covers: [Cover; 3] = [
        ("TEMPO", |m| press(m, Control::Tempo), |m| m.tempo.screen),
        ("the sequencer", |m| (0..2).for_each(|_| press(m, Control::Seq)), |m| m.seq.screen),
        ("the sound input", |m| shifted(m, Control::Sample), |m| m.intake.screen),
    ];
    for kind in [ModKind::Value, ModKind::Velocity, ModKind::Follower, ModKind::Randomiser] {
        for (what, cover, shown) in covers {
            let tmp = TempDir::new("mod-covered");
            let host = FakeHost::with(lists());
            let mut p = with_engine(&tmp, &host, Kind::Vocoder);
            choose(&mut p.model, kind);
            let was = p.model.sound().modulator;
            cover(&mut p.model);
            assert!(shown(&p.model), "{what}: {}", p.model.status);
            for i in 0..4 {
                press(&mut p.model, Control::Encoder(i));
            }
            assert_eq!(p.model.sound().modulator, was, "{kind:?} under {what}");
        }
    }
}

/// A panel whose follower's source is the input, with the input still off.
fn following(tmp: &TempDir, host: &FakeHost) -> Panel {
    let mut p = panel(tmp, host, ModKind::Follower);
    turn(&mut p.model, 0, -1);
    assert!(follows_input(&p.model.sound().modulator));
    p
}

fn listen(p: &mut Panel) {
    press(&mut p.model, Control::Sample);
    assert!(p.model.intake.screen && !p.model.intake.on, "the first press only shows the inputs: {}", p.model.status);
    press(&mut p.model, Control::Sample);
    assert!(p.model.intake.on, "{}", p.model.status);
}

#[test]
fn a_follower_opens_the_input_only_on_a_second_press() {
    let tmp = TempDir::new("mod-consent");
    let host = hearing(440.0, 0.3);
    let mut p = following(&tmp, &host);
    let none = |what: &str| assert!(host.0.borrow().inputs_opened.is_empty(), "{what} opens nothing");
    run(&mut p, &host, 9_600);
    none("choosing the follower and its source");
    assert!(coach_line(&p.model).contains("press SAMPLE"), "{}", coach_line(&p.model));
    p.model.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
    run(&mut p, &host, 4_800);
    p.model.act(Action::KeyUp { source: Source::Mouse });
    none("playing");
    press(&mut p.model, Control::Sample);
    turn(&mut p.model, 0, 1);
    turn(&mut p.model, 3, 4);
    run(&mut p, &host, 4_800);
    none("looking at the inputs");
    press(&mut p.model, Control::Back);
    assert!(!p.model.intake.screen);
    none("BACK");
    press(&mut p.model, Control::Sound(1));
    press(&mut p.model, Control::Sound(0));
    run(&mut p, &host, 4_800);
    none("loading a sound that follows the input");
    reel_app::panel::mixdown::quit(&mut p.model);
    drop(p);
    let host = hearing(440.0, 0.3);
    let mut p = open_fresh(&tmp, &host);
    assert!(follows_input(&p.model.sound().modulator), "the sound is as it was left");
    run(&mut p, &host, 9_600);
    assert!(host.0.borrow().inputs_opened.is_empty(), "a new start never opens it");
}

#[test]
fn the_followers_input_closes_as_soon_as_nothing_uses_it() {
    type Away = (&'static str, fn(&mut Model));
    let ways: [Away; 6] = [
        ("another source", |m| turn(m, 0, 1)),
        ("the modulator off", |m| press(m, Control::T(3))),
        ("another modulator", |m| choose(m, ModKind::Value)),
        ("another sound", |m| press(m, Control::Sound(1))),
        ("SAMPLE on its screen", |m| press(m, Control::Sample)),
        ("the drum sounds", |m| press(m, Control::Mode(Mode::Drum))),
    ];
    for (what, away) in ways {
        let tmp = TempDir::new("mod-close");
        let host = hearing(440.0, 0.3);
        let mut p = following(&tmp, &host);
        listen(&mut p);
        assert_eq!(host.0.borrow().input_open.as_deref(), Some("fake:mic"));
        run(&mut p, &host, 4_800);
        assert!(host.0.borrow().input_open.is_some(), "it stays on while it is followed");
        away(&mut p.model);
        p.model.act(Action::Tick(p.model.now + 0.05));
        assert!(host.0.borrow().input_open.is_none(), "{what} closes it");
        run(&mut p, &host, 4_800);
        assert_eq!(host.0.borrow().inputs_opened.len(), 1, "{what}: and nothing opens it again");
    }
}

#[test]
fn following_the_input_moves_the_value_and_is_never_heard() {
    let tmp = TempDir::new("mod-follow");
    let host = hearing(1_234.0, 0.9);
    let mut p = following(&tmp, &host);
    turn(&mut p.model, 2, 3);
    set(&mut p, 1, 100);
    set(&mut p, 3, 2);
    assert_eq!(destination(&p.model.sound().modulator), (Target::Main, 2));
    p.model.act(Action::KeyDown { key: 9, source: Source::Mouse, position: None });
    let heard = |p: &mut Panel| run(p, &host, 48_000)[24_000..].to_vec();
    let plain = peak_freq(&heard(&mut p), 200.0, 1_000.0, 48_000.0);
    listen(&mut p);
    assert!(p.model.status.contains("not heard"), "{}", p.model.status);
    let x = heard(&mut p);
    let bent = peak_freq(&x, 200.0, 1_000.0, 48_000.0) / plain;
    assert!((bent - 2f64.powf(0.98)).abs() < 0.03, "0.9 of full scale bends it nearly an octave: {bent}");
    p.model.act(Action::KeyUp { source: Source::Mouse });
    run(&mut p, &host, 96_000);
    for always in [0, 1] {
        shifted(&mut p.model, Control::Sample);
        assert!(p.model.intake.screen && p.model.intake.on);
        assert_eq!(values(&p.model)[2], "never", "the screen says it is not heard");
        turn(&mut p.model, 2, always);
        press(&mut p.model, Control::Back);
        let x = run(&mut p, &host, 24_000);
        assert!(rms(&x) < 1e-4 && tone(&x, 1_234.0, 48_000.0) < 1e-5, "no key, no sound: {}", rms(&x));
    }
}

#[test]
fn sampling_still_works_away_from_the_followers_screen() {
    let tmp = TempDir::new("mod-sampling");
    let host = hearing(440.0, 0.3);
    let mut p = following(&tmp, &host);
    press(&mut p.model, Control::T(0));
    press(&mut p.model, Control::Sample);
    assert!(p.model.sampling.is_some(), "SAMPLE on the engine's screen samples: {}", p.model.status);
    press(&mut p.model, Control::Back);
    run(&mut p, &host, 4_800);
    assert!(host.0.borrow().input_open.is_none());
    press(&mut p.model, Control::T(0));
    shifted(&mut p.model, Control::Sample);
    assert!(p.model.intake.screen, "SHIFT and SAMPLE opens the input's screen from any of its pages");
    assert!(p.model.sound().engine != Kind::Sampler);
}

#[test]
fn the_modulator_screens_fit_at_every_size_in_both_looks() {
    let dir = png_dir("modulators");
    let draw = |p: &mut Panel, name: &str, want: &[&str]| {
        for (skin, (size_name, size)) in [Skin::Studio, Skin::Device].iter().flat_map(|k| SIZES.map(|s| (k, s))) {
            p.model.settings.set("panel.skin", Some(skin.id()));
            let name = format!("{name}-{}-{size_name}", skin.id());
            let (texts, _) = shot(p, size, vec![], dir.as_deref(), &name);
            assert_fits(&texts, &name);
            for value in want {
                assert!(texts.iter().any(|t| t.text.starts_with(value)), "{name}: {value} is named: {texts:?}");
            }
        }
    };
    for kind in ModKind::ALL {
        let tmp = TempDir::new("mod-sizes");
        let host = hearing(220.0, 0.4);
        let mut p = panel(&tmp, &host, kind);
        let id = kind.id();
        let want = names(&p.model);
        let want: Vec<&str> = want.iter().map(String::as_str).collect();
        draw(&mut p, &format!("{id}-start"), &want);
        with_midi(&mut p);
        p.model.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
        for (controller, value) in [(1, 100), (2, 30), (3, 64)] {
            host.midi_in(MidiEvent::ControlChange { channel: 0, controller, value });
        }
        run(&mut p, &host, 9_600);
        draw(&mut p, &format!("{id}-played"), &want);
        for t in 0..4 {
            set(&mut p, 2, t);
            for v in 0..4 {
                set(&mut p, 3, v);
                draw(&mut p, &format!("{id}-target{t}-value{v}"), &want);
            }
        }
        press(&mut p.model, Control::Shift);
        draw(&mut p, &format!("{id}-shift"), &[]);
        for e in 0..4 {
            set(&mut p, e, 3);
        }
        draw(&mut p, &format!("{id}-shift-turned"), &[]);
        press(&mut p.model, Control::Shift);
        press(&mut p.model, Control::Help);
        draw(&mut p, &format!("{id}-help"), &[]);
        press(&mut p.model, Control::Help);
        press(&mut p.model, Control::T(3));
        draw(&mut p, &format!("{id}-off"), &want);
        if kind == ModKind::Follower {
            press(&mut p.model, Control::T(3));
            set(&mut p, 0, 2);
            draw(&mut p, "follower-sum", &want);
            set(&mut p, 0, 0);
            draw(&mut p, "follower-input-off", &want);
            press(&mut p.model, Control::Sample);
            draw(&mut p, "follower-input-screen", &["source", "channels", "heard", "gain"]);
            press(&mut p.model, Control::Sample);
            run(&mut p, &host, 9_600);
            draw(&mut p, "follower-input-on", &want);
        }
    }
    let tmp = TempDir::new("mod-chooser");
    let mut p = open(&tmp, &FakeHost::with(lists()));
    reel_app::panel::run_cmd(&mut p.model, Cmd::ModulatorChooser);
    draw(&mut p, "chooser", &["Value"]);
}
