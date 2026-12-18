//! The kit browser: what it lists, that it only loads, and what it says about files that are
//! missing or broken.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Chooser, Control, Mode, Model, Overlay, RowAction, View};
use reel_core::{Presets, Sound};
use reel_dsp::Kind;
use reel_dsp::sampler::DrumSlice;
use reel_dsp::two_tone::{KITS, first_kit};

fn browse(m: &mut Model, slot: usize) {
    if m.mode != Mode::Drum {
        press(m, Control::Mode(Mode::Drum));
    }
    press(m, Control::Shift);
    press(m, Control::Sound(slot));
    assert!(matches!(m.overlay, Some(Overlay::Choose { what: Chooser::Kit { slot: s }, .. }) if s == slot));
}

/// Turns the engine encoder until `name` is shown.
fn engine(m: &mut Model, name: &str) {
    m.act(Action::Turn { encoder: 0, steps: -50 });
    for _ in 0..20 {
        if rows(m)[0].1.starts_with(name) {
            return;
        }
        m.act(Action::Turn { encoder: 0, steps: 1 });
    }
    panic!("no engine {name}: {:?}", rows(m));
}

/// Every row's label and detail.
fn rows(m: &Model) -> Vec<(String, String)> {
    View::of(m).list.expect("a list").rows.into_iter().map(|r| (r.label, r.detail)).collect()
}

/// Highlights the row called `label` with the second encoder.
fn highlight(m: &mut Model, label: &str) {
    let at = rows(m).iter().position(|r| r.0 == label).unwrap_or_else(|| panic!("no {label} in {:?}", rows(m)));
    m.act(Action::Turn { encoder: 1, steps: -50 });
    m.act(Action::Turn { encoder: 1, steps: at as i32 - 2 });
    assert_eq!(View::of(m).list.unwrap().sel, at);
}

fn drum_kit(name: &str, sample: &str) -> Sound {
    let mut s =
        Sound::new(name, Kind::Drums, reel_core::default_params(Kind::Drums), reel_core::Bank::drum().sound().env);
    s.sample = Some(sample.into());
    s.slices[0] = DrumSlice { end: 0.5, ..DrumSlice::default() };
    s
}

/// Every file under the folders and what is in it.
fn contents(tmp: &TempDir) -> Vec<(String, Vec<u8>)> {
    tmp.files().into_iter().map(|f| (f.clone(), std::fs::read(tmp.0.join(&f)).unwrap_or_default())).collect()
}

#[test]
fn it_lists_every_drum_engine_s_kits_and_the_sounds_keys_start_with() {
    let tmp = TempDir::new("kits-list");
    let host = FakeHost::with(lists());
    Presets::open(&tmp.dirs().sounds()).unwrap().save_new(&drum_kit("my kit", "take.wav")).unwrap();
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    browse(m, 2);
    engine(m, "Drum sampler");
    let labels = |m: &Model| rows(m).into_iter().map(|r| r.0).collect::<Vec<_>>();
    assert_eq!(labels(m), ["Engine", "Kits", "Empty kit", "my kit"]);
    engine(m, "Two-tone drums");
    assert_eq!(labels(m)[2..], KITS.map(|k| k.0.to_string()));
    let mut seen = Vec::new();
    m.act(Action::Turn { encoder: 0, steps: -50 });
    for _ in 0..20 {
        seen.extend(labels(m));
        m.act(Action::Turn { encoder: 0, steps: 1 });
    }
    for s in reel_core::Bank::drum().slots().iter().chain(reel_core::Bank::synth().slots()) {
        assert!(seen.contains(&s.sound.name), "{} can still be loaded", s.sound.name);
    }
}

#[test]
fn a_kit_loads_on_the_key_that_opened_the_list_and_reaches_the_instrument() {
    let tmp = TempDir::new("kits-load");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    browse(m, 4);
    engine(m, "Two-tone drums");
    highlight(m, "Tin kit");
    press(m, Control::Sound(4));
    assert!(m.overlay.is_none());
    assert_eq!(m.status, "Loaded Tin kit into key 5");
    assert_eq!((m.bank().selected(), m.sound().engine), (4, Kind::TwoTone));
    assert_eq!(m.sound().tones, KITS[2].1());
    let mut heard = first_kit();
    for c in &host.0.borrow().sent {
        if let reel_core::Command::Tone(i, t) = c {
            heard[*i as usize] = *t;
        }
    }
    assert_eq!(heard, KITS[2].1(), "every key's sound was sent");
    browse(m, 4);
    assert!(View::of(m).list.unwrap().rows.iter().any(|r| r.label == "Tin kit" && r.mark), "it is marked as in use");
    press(m, Control::Sound(5));
    let names = |m: &Model| m.bank().slots().iter().map(|s| s.sound.name.clone()).collect::<Vec<_>>();
    let mut want: Vec<String> = reel_core::Bank::drum().slots().iter().map(|s| s.sound.name.clone()).collect();
    want[4] = "Tin kit".into();
    assert_eq!(names(m), want, "another sound key loads nothing");
}

#[test]
fn a_key_with_unsaved_changes_asks_once_more_and_any_other_move_takes_it_back() {
    let tmp = TempDir::new("kits-unsaved");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    press(m, Control::Mode(Mode::Drum));
    m.act(Action::Turn { encoder: 0, steps: 3 });
    let mine = m.sound().clone();
    assert!(m.bank().slot(0).changed());
    browse(m, 0);
    engine(m, "Two-tone drums");
    highlight(m, "Low kit");
    press(m, Control::Sound(0));
    assert!(m.status.contains("not saved") && m.status.contains("press 1 again"), "{}", m.status);
    assert!(coach(m).contains("again to load over"), "{}", coach(m));
    m.act(Action::Turn { encoder: 1, steps: 1 });
    press(m, Control::Sound(0));
    assert!(m.overlay.is_some(), "another kit asks anew: {}", m.status);
    assert_eq!(*m.sound(), mine);
    press(m, Control::Menu);
    assert!(m.overlay.is_none());
    assert_eq!(*m.sound(), mine, "closing keeps the changes");
    browse(m, 0);
    engine(m, "Two-tone drums");
    highlight(m, "Low kit");
    m.act(Action::Row(RowAction::Activate));
    m.act(Action::Row(RowAction::Activate));
    assert_eq!(m.sound().name, "Low kit");
}

fn coach(m: &Model) -> String {
    reel_app::panel::coach_line(m)
}

#[test]
fn browsing_and_loading_leave_every_saved_file_as_it_was() {
    let tmp = TempDir::new("kits-files");
    let host = FakeHost::with(lists());
    let presets = Presets::open(&tmp.dirs().sounds()).unwrap();
    presets.save_new(&drum_kit("my kit", "take.wav")).unwrap();
    std::fs::write(tmp.dirs().sounds().join("broken.sound"), "reelsynth sound\nversion 1\nname x\n").unwrap();
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    let before = contents(&tmp);
    for kit in ["my kit", "Empty kit"] {
        browse(m, 1);
        engine(m, "Drum sampler");
        highlight(m, kit);
        press(m, Control::Sound(1));
        if m.overlay.is_some() {
            press(m, Control::Sound(1));
        }
        assert_eq!(m.sound().name, kit);
    }
    m.save_now();
    let after = contents(&tmp);
    for (file, data) in &before {
        if file.contains("sounds/") || file.contains("samples/") {
            assert!(after.contains(&(file.clone(), data.clone())), "{file} changed");
        }
    }
}

#[test]
fn a_missing_recording_is_named_before_and_after_loading_and_the_kit_keeps_its_name() {
    let tmp = TempDir::new("kits-missing");
    let host = FakeHost::with(lists());
    Presets::open(&tmp.dirs().sounds()).unwrap().save_new(&drum_kit("lost kit", "gone.wav")).unwrap();
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    browse(m, 1);
    engine(m, "Drum sampler");
    let row = rows(m).into_iter().find(|r| r.0 == "lost kit").unwrap();
    assert_eq!(row.1, "gone.wav is missing");
    highlight(m, "lost kit");
    press(m, Control::Sound(1));
    assert!(m.status.contains("lost kit") && m.status.contains("gone.wav"), "{}", m.status);
    assert!(m.status.contains("cannot be read"), "{}", m.status);
    assert_eq!(m.sound().sample.as_deref(), Some("gone.wav"), "nothing takes its place");
    assert!(host.sample().is_none(), "and nothing else plays");
}

#[test]
fn a_broken_recording_is_named_when_its_kit_loads() {
    let tmp = TempDir::new("kits-broken-take");
    let host = FakeHost::with(lists());
    Presets::open(&tmp.dirs().sounds()).unwrap().save_new(&drum_kit("bent kit", "bent.wav")).unwrap();
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    let folder = tmp.dirs().sounds().parent().unwrap().join("samples");
    m.settings.set("samples.folder", None);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("bent.wav"), b"RIFF0000WAVEjunk").unwrap();
    browse(m, 1);
    engine(m, "Drum sampler");
    highlight(m, "bent kit");
    press(m, Control::Sound(1));
    assert!(m.status.contains("bent.wav") && m.status.contains("cannot be read"), "{}", m.status);
    assert_eq!(std::fs::read(folder.join("bent.wav")).unwrap(), b"RIFF0000WAVEjunk");
}

#[test]
fn a_file_that_cannot_be_read_is_listed_by_name_and_loads_nothing() {
    let tmp = TempDir::new("kits-unreadable");
    let host = FakeHost::with(lists());
    std::fs::create_dir_all(tmp.dirs().sounds()).unwrap();
    std::fs::write(tmp.dirs().sounds().join("half a kit.sound"), "reelsynth sound\nversion 1\nname x\n").unwrap();
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    press(m, Control::Mode(Mode::Drum));
    let was = m.sound().clone();
    browse(m, 0);
    assert!(m.status.contains("cannot be read"), "{}", m.status);
    engine(m, "Files that cannot be read");
    let row = rows(m).into_iter().find(|r| r.0 == "half a kit.sound").expect("named");
    assert!(!row.1.is_empty(), "with the reason");
    highlight(m, "half a kit.sound");
    press(m, Control::Sound(0));
    assert!(m.status.contains("half a kit.sound cannot be read"), "{}", m.status);
    assert!(m.overlay.is_some());
    assert_eq!(*m.sound(), was);
    assert!(tmp.dirs().sounds().join("half a kit.sound").is_file());
}

/// Plays the first key for a fifth of a second.
fn heard(m: &mut Model, host: &FakeHost) -> f64 {
    let source = reel_app::panel::Source::Mouse;
    m.act(Action::KeyDown { key: 0, source, position: None });
    let x = host.render(9_600);
    m.act(Action::KeyUp { source });
    host.render(48_000);
    reel_dsp::analysis::rms(&x)
}

#[test]
fn a_kit_without_its_recording_is_silent_and_never_plays_the_one_before() {
    let tmp = TempDir::new("kits-swap");
    let host = FakeHost::with(lists());
    let presets = Presets::open(&tmp.dirs().sounds()).unwrap();
    for (name, sample) in [("good kit", "good.wav"), ("lost kit", "gone.wav"), ("bent kit", "bent.wav")] {
        presets.save_new(&drum_kit(name, sample)).unwrap();
    }
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    let folder = m.dirs.as_ref().unwrap().data.join("samples");
    std::fs::create_dir_all(&folder).unwrap();
    let tone: Vec<[f32; 2]> = (0..48_000).map(|i| [0.5 * (i as f32 * 0.05).sin(); 2]).collect();
    reel_dsp::wav::write_float(&folder.join("good.wav"), &tone, 48_000).unwrap();
    std::fs::write(folder.join("bent.wav"), b"RIFF0000WAVEjunk").unwrap();
    for bad in ["lost kit", "bent kit"] {
        for (slot, name) in [(1, "good kit"), (2, bad)] {
            browse(m, slot);
            engine(m, "Drum sampler");
            highlight(m, name);
            press(m, Control::Sound(slot));
            assert_eq!(m.sound().name, name, "{}", m.status);
            let level = heard(m, &host);
            assert_eq!(
                (level > 0.05, host.sample().is_some()),
                (name == "good kit", name == "good kit"),
                "{name}: {level}"
            );
        }
        assert!(m.sound().sample.is_some(), "{bad} still names its recording");
    }
}

#[test]
fn what_the_browser_says_about_bad_files_fits_at_every_size() {
    let tmp = TempDir::new("kits-fit");
    let host = FakeHost::with(lists());
    let long = "2026-12-18-10-42-07-utc.wav";
    Presets::open(&tmp.dirs().sounds()).unwrap().save_new(&drum_kit("a kit with a long name", long)).unwrap();
    for (file, text) in [
        ("half a kit.sound", "reelsynth sound\nversion 1\nname x\n"),
        ("from a newer version of it.sound", "reelsynth sound\nversion 99\nname x\nend\n"),
        ("not a sound at all.sound", "something else entirely\n"),
    ] {
        std::fs::write(tmp.dirs().sounds().join(file), text).unwrap();
    }
    let mut p = open(&tmp, &host);
    let check = |p: &mut reel_app::ui::Panel, name: &str| {
        for (size_name, size) in SIZES {
            let name = format!("{name}-{size_name}");
            let (texts, _) = shot(p, size, vec![], png_dir("kits").as_deref(), &name);
            assert_fits(&texts, &name);
        }
    };
    browse(&mut p.model, 0);
    check(&mut p, "opened");
    engine(&mut p.model, "Drum sampler");
    check(&mut p, "missing-recording");
    engine(&mut p.model, "Files that cannot be read");
    check(&mut p, "unreadable");
    for (i, file) in ["half a kit.sound", "from a newer version of it.sound"].into_iter().enumerate() {
        highlight(&mut p.model, file);
        press(&mut p.model, Control::Sound(0));
        assert!(p.model.status.contains(file), "{}", p.model.status);
        check(&mut p, &format!("unreadable-pressed-{i}"));
    }
    engine(&mut p.model, "Drum sampler");
    highlight(&mut p.model, "a kit with a long name");
    press(&mut p.model, Control::Sound(0));
    assert!(p.model.status.contains(long), "{}", p.model.status);
    check(&mut p, "loaded-without-recording");
}

#[test]
fn the_synth_bank_keeps_its_list_of_sounds() {
    let tmp = TempDir::new("kits-synth");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    press(&mut p.model, Control::Shift);
    press(&mut p.model, Control::Sound(2));
    assert!(matches!(p.model.overlay, Some(Overlay::Choose { what: Chooser::Sound { slot: 2 }, .. })));
}
