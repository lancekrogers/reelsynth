//! The input engines' screens, the tuner and the input's own screen: each encoder moves its
//! part of the picture, the input opens only when it is confirmed, and trouble is said in words.

#![cfg(not(feature = "release"))]

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Mode, Model, Source, View, coach_line};
use reel_app::ui::Panel;
use reel_dsp::analysis::{peak_freq, rms};
use reel_dsp::{Frame, Kind};

const PROCESSOR: [&str; 4] = ["volume", "compressor", "tone", "overdrive"];
const VOCODER: [&str; 4] = ["waveform", "formant", "bands", "mix"];
const SOURCE: [&str; 4] = ["source", "channels", "heard", "gain"];
const TUNER: [&str; 4] = ["note", "cents", "frequency", "level"];

fn names(p: &Panel) -> [String; 4] {
    View::of(&p.model).encoders.map(|e| e.name)
}

fn values(p: &Panel) -> [String; 4] {
    View::of(&p.model).encoders.map(|e| e.value)
}

fn sine(freq: f64, seconds: f64) -> Vec<Frame> {
    (0..(seconds * 48_000.0) as usize)
        .map(|i| [0.3 * (std::f64::consts::TAU * freq * i as f64 / 48_000.0).sin() as f32; 2])
        .collect()
}

fn hearing(freq: f64) -> FakeHost {
    let host = FakeHost::with(lists());
    host.0.borrow_mut().input_script = sine(freq, 30.0);
    host
}

fn shifted(m: &mut Model, c: Control) {
    m.act(Action::Press(Control::Shift));
    press(m, c);
    m.act(Action::Release(Control::Shift));
}

/// Runs the device and the panel for `frames`, returning the left side.
fn run(p: &mut Panel, host: &FakeHost, frames: usize) -> Vec<f32> {
    let mut out = Vec::new();
    for _ in 0..frames.div_ceil(2_400) {
        out.extend(host.render(2_400).chunks(2).map(|f| f[0]));
        p.model.act(Action::Tick(p.model.now + 0.05));
    }
    out
}

fn listen(p: &mut Panel) {
    press(&mut p.model, Control::Sample);
    press(&mut p.model, Control::Sample);
    assert!(p.model.intake.on, "{}", p.model.status);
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
fn each_encoder_moves_its_own_part_of_the_input_engines_pictures() {
    for (kind, turns) in [
        (Kind::InputProcessor, [(20, 80), (20, 80), (20, 80), (20, 80)]),
        (Kind::Vocoder, [(0, 2), (20, 80), (0, 5), (20, 80)]),
    ] {
        let tmp = TempDir::new("input-picture");
        let mut p = with_engine(&tmp, &FakeHost::with(lists()), kind);
        check_picture(&mut p, kind.name(), turns);
    }
}

#[test]
fn the_input_opens_only_when_confirmed_and_closes_when_no_longer_used() {
    for kind in Kind::INPUT {
        let tmp = TempDir::new("input-consent");
        let host = hearing(440.0);
        let mut p = with_engine(&tmp, &host, kind);
        let open = || host.0.borrow().input_open.clone();
        press(&mut p.model, Control::T(1));
        run(&mut p, &host, 9_600);
        press(&mut p.model, Control::T(0));
        assert!(host.0.borrow().inputs_opened.is_empty(), "choosing {kind:?} opens nothing");
        assert!(coach_line(&p.model).contains("press SAMPLE"), "{}", coach_line(&p.model));

        press(&mut p.model, Control::Sample);
        p.model.act(Action::Turn { encoder: 0, steps: 1 });
        p.model.act(Action::Turn { encoder: 3, steps: 4 });
        run(&mut p, &host, 4_800);
        assert!(host.0.borrow().inputs_opened.is_empty(), "nor does looking at the inputs");
        press(&mut p.model, Control::Back);
        assert!(!p.model.intake.screen && open().is_none(), "BACK leaves it off");

        press(&mut p.model, Control::Sample);
        p.model.act(Action::Turn { encoder: 0, steps: 1 });
        press(&mut p.model, Control::Sample);
        assert_eq!(open().as_deref(), Some("fake:usb-in"), "{}", p.model.status);
        press(&mut p.model, Control::Menu);
        press(&mut p.model, Control::Sample);
        assert_eq!(p.model.sound().engine, kind, "SAMPLE over MENU does not make it a sampler");
        assert!(open().is_none(), "SAMPLE again turns it off: {}", p.model.status);

        listen(&mut p);
        assert_eq!(open().as_deref(), Some("fake:usb-in"), "the choice is kept");
        press(&mut p.model, Control::Sound(1));
        assert!(open().is_none(), "another sound closes it");
        press(&mut p.model, Control::Sound(0));
        run(&mut p, &host, 4_800);
        assert!(open().is_none(), "and coming back does not open it");
        listen(&mut p);
        press(&mut p.model, Control::Mode(Mode::Tape));
        assert!(open().is_some(), "recording it on the tape keeps it on");
        press(&mut p.model, Control::Mode(Mode::Drum));
        p.model.act(Action::Tick(p.model.now + 0.05));
        assert!(open().is_none(), "a drum sound closes it");

        drop(p);
        let host = hearing(440.0);
        let mut p = open_fresh(&tmp, &host);
        run(&mut p, &host, 9_600);
        assert!(host.0.borrow().inputs_opened.is_empty(), "a new start never opens it");
    }
}

#[test]
fn the_processor_is_heard_with_a_key_and_always_only_when_chosen() {
    let tmp = TempDir::new("input-heard");
    let host = hearing(440.0);
    let mut p = with_engine(&tmp, &host, Kind::InputProcessor);
    listen(&mut p);
    let level = |p: &mut Panel| rms(&run(p, &host, 19_200)[9_600..]);
    assert!(level(&mut p) < 1e-5, "silent with no key");
    p.model.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
    let x = run(&mut p, &host, 48_000);
    assert!(rms(&x[24_000..]) > 0.05);
    assert!((peak_freq(&x[24_000..], 400.0, 500.0, 48_000.0) - 440.0).abs() < 0.5);
    p.model.act(Action::KeyUp { source: Source::Mouse });
    assert!(level(&mut p) < 1e-4);

    shifted(&mut p.model, Control::Sample);
    assert!(p.model.intake.screen && p.model.intake.on, "SHIFT+SAMPLE opens the screen, the input staying on");
    p.model.act(Action::Turn { encoder: 2, steps: 1 });
    assert!(p.model.status.contains("headphones"), "{}", p.model.status);
    assert!(level(&mut p) > 0.05, "heard with no key");
    reel_app::panel::settings_page::apply_output(&mut p.model);
    assert!(level(&mut p) < 1e-4, "a new output goes back to keys only");
    assert!(p.model.intake.on, "with the input still on");
}

#[test]
fn the_tuner_names_the_note_and_how_far_off_it_is() {
    for (hz, note, cents, says) in [
        (440.0, "A4", "+0.0", "A4 is in tune"),
        (82.41 * 2f64.powf(-12.0 / 1200.0), "E2", "-12.0", "E2 is 12 cents flat: tune up"),
        (196.0 * 2f64.powf(20.0 / 1200.0), "G3", "+20.0", "G3 is 20 cents sharp: tune down"),
    ] {
        let tmp = TempDir::new("input-tuner");
        let host = hearing(hz);
        let mut p = with_engine(&tmp, &host, Kind::InputProcessor);
        press(&mut p.model, Control::T(1));
        assert_eq!(names(&p), TUNER.map(String::from));
        assert!(coach_line(&p.model).contains("The tuner works on a sound input"), "{}", coach_line(&p.model));
        listen(&mut p);
        run(&mut p, &host, 24_000);
        let v = values(&p);
        assert_eq!(v[0], note);
        assert!((v[1].parse::<f32>().unwrap() - cents.parse::<f32>().unwrap()).abs() < 0.11, "{v:?}");
        assert_eq!(coach_line(&p.model), says);
        host.0.borrow_mut().input_script.clear();
        run(&mut p, &host, 60_000);
        assert_eq!(values(&p)[0], "-", "silence has no note");
        press(&mut p.model, Control::T(0));
        assert_eq!(names(&p), PROCESSOR.map(String::from));
    }
    let tmp = TempDir::new("input-no-tuner");
    let mut p = with_engine(&tmp, &FakeHost::with(lists()), Kind::Vocoder);
    press(&mut p.model, Control::T(1));
    assert_eq!(names(&p)[0], "attack", "the vocoder's second page is its envelope");
}

#[test]
fn each_way_the_input_can_fail_is_said_on_screen() {
    let said = |p: &mut Panel, words: &str| {
        for (size, at) in SIZES {
            let name = format!("trouble-{}-{size}", words.replace(' ', "-"));
            let (texts, _) = shot(p, at, vec![], png_dir("input").as_deref(), &name);
            assert_fits(&texts, &format!("{words} at {size}"));
            assert!(texts.iter().any(|t| t.text.contains(words)), "{size}: {words}: {}", coach_line(&p.model));
        }
    };
    let panel = |host: &FakeHost, tag: &str| {
        let tmp = TempDir::new(tag);
        let p = with_engine(&tmp, host, Kind::Vocoder);
        (tmp, p)
    };
    let host = FakeHost::default();
    let (_tmp, mut p) = panel(&host, "input-none");
    press(&mut p.model, Control::Sample);
    said(&mut p, "No sound input was found");
    press(&mut p.model, Control::Sample);
    assert!(p.model.intake.screen && !p.model.intake.on);
    host.0.borrow_mut().lists = lists();
    press(&mut p.model, Control::Sample);
    said(&mut p, "Built-in microphone");

    let host = hearing(440.0);
    host.0.borrow_mut().input_stalled = true;
    let (_tmp, mut p) = panel(&host, "input-stalled");
    listen(&mut p);
    run(&mut p, &host, 120_000);
    said(&mut p, "allow this app to use the microphone");

    let host = FakeHost::with(lists());
    let (_tmp, mut p) = panel(&host, "input-refused");
    listen(&mut p);
    run(&mut p, &host, 72_000);
    said(&mut p, "sends only silence: allow this app");

    let host = hearing(440.0);
    let (_tmp, mut p) = panel(&host, "input-stopped");
    listen(&mut p);
    run(&mut p, &host, 9_600);
    host.0.borrow_mut().input_trouble = Some("The sound input stopped".into());
    run(&mut p, &host, 2_400);
    assert!(!p.model.intake.on && host.0.borrow().input_open.is_none());
    said(&mut p, "Built-in microphone stopped");
    host.0.borrow_mut().input_trouble = None;
    host.0.borrow_mut().lists.inputs.remove(0);
    press(&mut p.model, Control::Sample);
    press(&mut p.model, Control::Sample);
    assert!(!p.model.intake.on, "another input is never used instead");
    assert!(p.model.status.contains("no other input is used"), "{}", p.model.status);
    said(&mut p, "not connected");
}

#[test]
fn sampling_and_the_input_engines_never_share_or_lose_the_input() {
    let tmp = TempDir::new("input-sampling");
    let host = hearing(440.0);
    let mut p = with_engine(&tmp, &host, Kind::Vocoder);
    listen(&mut p);
    press(&mut p.model, Control::Sound(1));
    press(&mut p.model, Control::Sample);
    assert!(p.model.sampling.is_some() && host.0.borrow().input_open.is_some(), "sampling has the input");
    run(&mut p, &host, 4_800);
    assert!(host.0.borrow().input_open.is_some(), "and keeps it");
    press(&mut p.model, Control::Back);
    run(&mut p, &host, 4_800);
    assert!(host.0.borrow().input_open.is_none());
}

#[test]
fn the_input_screens_fit_at_every_size() {
    let pages = [
        (Kind::InputProcessor, 0, "Input processor", PROCESSOR),
        (Kind::InputProcessor, 1, "Tuner", TUNER),
        (Kind::Vocoder, 0, "Channel vocoder", VOCODER),
        (Kind::Vocoder, 9, "Sound input", SOURCE),
        (Kind::InputProcessor, 9, "Sound input", SOURCE),
    ];
    for (kind, page, title, want) in pages {
        for state in ["off", "on", "turned", "long", "help"] {
            let tmp = TempDir::new("input-sizes");
            let host = hearing(111.0);
            if state == "long" {
                host.0.borrow_mut().lists.inputs[0].label = "Extremely Long Multichannel Interface Name 18i20".into();
            }
            let mut p = with_engine(&tmp, &host, kind);
            press(&mut p.model, Control::T(page % 9));
            if state != "off" {
                listen(&mut p);
                p.model.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
                run(&mut p, &host, 14_400);
            }
            if page == 9 {
                shifted(&mut p.model, Control::Sample);
                assert!(p.model.intake.screen);
            }
            if state == "turned" {
                for (e, steps) in [1, 70, 6, 60].into_iter().enumerate() {
                    set(&mut p, e, steps);
                }
            }
            if state == "help" {
                press(&mut p.model, Control::Help);
            }
            for (size_name, size) in SIZES {
                let name = format!("{}-{page}-{state}-{size_name}", kind.name());
                let (texts, _) = shot(&mut p, size, vec![], png_dir("input").as_deref(), &name);
                assert_fits(&texts, &name);
                assert!(texts.iter().any(|t| t.text.contains(title)), "{name}: titled {title}: {texts:?}");
                for value in want {
                    assert!(texts.iter().any(|t| t.text.starts_with(value)), "{name}: {value} is named: {texts:?}");
                }
            }
        }
    }
}
