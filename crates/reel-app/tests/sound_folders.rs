//! Folders of saved sounds through the panel: the guide's keys, what each refuses and says, and
//! that what was saved before folders existed stays where it was.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Chooser, Cmd, Control, Mode, Model, Overlay, Skin, View, naming::NameTarget, run_cmd};
use reel_core::{Bank, Presets, Sound};
use reel_dsp::Kind;
use std::path::PathBuf;

fn saved(tmp: &TempDir, name: &str) -> PathBuf {
    let s = Sound { name: name.into(), ..Bank::synth().slot(3).sound.clone() };
    Presets::open(&tmp.dirs().sounds()).unwrap().save_new(&s).unwrap()
}

fn browse(m: &mut Model, slot: usize) {
    press(m, Control::Shift);
    press(m, Control::Sound(slot));
    assert!(m.overlay.is_some(), "{}", m.status);
}

fn rows(m: &Model) -> Vec<(String, String)> {
    View::of(m).list.expect("a list").rows.into_iter().map(|r| (r.label, r.detail)).collect()
}

/// The sounds of the place shown.
fn sounds(m: &Model) -> Vec<String> {
    rows(m)[2..].iter().map(|r| r.0.clone()).collect()
}

fn go(m: &mut Model, place: &str) {
    m.act(Action::Turn { encoder: 0, steps: -50 });
    for _ in 0..30 {
        if rows(m)[0].1.starts_with(place) {
            return;
        }
        m.act(Action::Turn { encoder: 0, steps: 1 });
    }
    panic!("no place {place}: {:?}", rows(m));
}

fn highlight(m: &mut Model, label: &str) {
    let at = sounds(m).iter().position(|r| r == label).unwrap_or_else(|| panic!("no {label} in {:?}", rows(m)));
    m.act(Action::Turn { encoder: 1, steps: -50 });
    m.act(Action::Turn { encoder: 1, steps: at as i32 });
}

fn name(m: &mut Model, new: &str) {
    assert!(m.naming.is_some(), "{}", m.status);
    while !m.naming.as_ref().unwrap().buf.is_empty() {
        m.act(Action::Type('\u{8}'));
    }
    new.chars().chain(['\n']).for_each(|c| m.act(Action::Type(c)));
    assert!(m.naming.is_none());
}

fn folder(m: &mut Model, new: &str) {
    press(m, Control::Shift);
    press(m, Control::T(0));
    assert_eq!(m.naming.as_ref().map(|n| n.target), Some(NameTarget::NewFolder), "{}", m.status);
    name(m, new);
}

/// Every sound file, with what is in it.
fn contents(tmp: &TempDir) -> Vec<(String, Vec<u8>)> {
    let all = tmp.files().into_iter().filter(|f| f.contains("data/sounds/") || f.contains("data/samples/"));
    all.map(|f| (f.clone(), std::fs::read(tmp.0.join(&f)).unwrap())).collect()
}

#[test]
fn sounds_saved_before_folders_are_listed_load_and_stay_byte_for_byte() {
    let tmp = TempDir::new("folders-old");
    let host = FakeHost::with(lists());
    let (one, two) = (saved(&tmp, "2026-12-01 10:00:00"), saved(&tmp, "old lead"));
    let text = std::fs::read_to_string(&two).unwrap();
    let kept: Vec<&str> = text.lines().filter(|l| !l.contains("-shifted")).collect();
    std::fs::write(&two, kept.join("\n") + "\n").unwrap();
    {
        let mut p = open(&tmp, &host);
        let m = &mut p.model;
        browse(m, 2);
        go(m, "Saved sounds");
        highlight(m, "old lead");
        press(m, Control::Sound(2));
        m.save_now();
    }
    let settings = std::fs::read_to_string(tmp.dirs().settings_file()).unwrap();
    assert!(settings.contains(&two.display().to_string()), "the slot names its file as before");
    let before = contents(&tmp);
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    assert_eq!(m.bank().slot(2).file.as_ref(), Some(&two));
    browse(m, 2);
    go(m, "Saved sounds");
    assert_eq!(sounds(m), ["2026-12-01 10:00:00", "old lead"]);
    folder(m, "Leads");
    go(m, "Saved sounds");
    highlight(m, "2026-12-01 10:00:00");
    press(m, Control::Sound(2));
    assert_eq!(m.bank().slot(2).file.as_ref(), Some(&one), "{}", m.status);
    m.save_now();
    assert_eq!(contents(&tmp), before, "nothing saved was moved or written again");
}

#[test]
fn shift_and_t1_make_a_folder_in_the_list_and_open_the_engines_outside_it() {
    let tmp = TempDir::new("folders-new");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    browse(m, 0);
    folder(m, "Bass / low");
    assert!(rows(m)[0].1.starts_with("Bass low"), "{:?}", rows(m));
    assert!(tmp.dirs().sounds().join("Bass low").is_dir());
    for (typed, why) in
        [("bass LOW", "already one called Bass low"), ("saved sounds", "already one"), ("...", "letter")]
    {
        folder(m, typed);
        assert!(m.status.starts_with("No folder was made") && m.status.contains(why), "{typed}: {}", m.status);
    }
    press(m, Control::Shift);
    press(m, Control::T(0));
    press(m, Control::Back);
    assert_eq!(m.status, "No folder was made");
    assert!(m.overlay.is_some(), "the list is still open");
    press(m, Control::Back);
    press(m, Control::Shift);
    press(m, Control::T(0));
    assert!(matches!(m.overlay, Some(Overlay::Choose { what: Chooser::Engine, .. })), "{}", m.status);
}

#[test]
fn lift_then_drop_copies_between_folders_and_takes_a_free_name() {
    let tmp = TempDir::new("folders-copy");
    let host = FakeHost::with(lists());
    let pad = saved(&tmp, "Pad");
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    browse(m, 0);
    folder(m, "Keys");
    press(m, Control::Drop);
    assert!(m.status.contains("Nothing is lifted"), "{}", m.status);
    go(m, "Saved sounds");
    highlight(m, "Pad");
    let before = std::fs::read(&pad).unwrap();
    press(m, Control::Lift);
    go(m, "Keys");
    press(m, Control::Drop);
    assert_eq!(m.status, "Copied Pad into Keys; key 1 loads it");
    press(m, Control::Drop);
    assert_eq!(m.status, "Keys has that name already: the copy is called Pad 2");
    assert_eq!(sounds(m), ["Pad", "Pad 2"]);
    assert_eq!(std::fs::read(&pad).unwrap(), before);
    assert_eq!(std::fs::read(tmp.dirs().sounds().join("Keys/Pad.sound")).unwrap(), before, "the whole sound");
    go(m, "String");
    press(m, Control::Drop);
    assert!(m.status.contains("Copies go into folders"), "{}", m.status);
    press(m, Control::Sound(0));
    assert!(m.overlay.is_none());
    browse(m, 0);
    go(m, "Saved sounds");
    press(m, Control::Drop);
    assert!(m.status.contains("the copy is called Pad 2"), "what was lifted outlives the list: {}", m.status);
}

#[test]
fn a_starting_sound_is_copied_but_never_renamed_or_deleted() {
    for mode in [Mode::Synth, Mode::Drum] {
        let tmp = TempDir::new("folders-starting");
        let host = FakeHost::with(lists());
        let mut p = open(&tmp, &host);
        let m = &mut p.model;
        press(m, Control::Mode(mode));
        browse(m, 0);
        go(m, "FM");
        let first = sounds(m)[0].clone();
        for t in [2, 3, 3] {
            press(m, Control::T(t));
            assert!(m.status.contains("starting sound") && m.naming.is_none(), "{}", m.status);
        }
        for t in [0, 1, 1] {
            press(m, Control::T(t));
            assert!(m.status.contains("not a folder") && m.naming.is_none(), "{}", m.status);
        }
        press(m, Control::Lift);
        folder(m, "Mine");
        press(m, Control::Drop);
        assert_eq!(sounds(m), [first]);
        go(m, "Saved sounds");
        press(m, Control::T(0));
        assert!(m.status.contains("keeps its name"), "{}", m.status);
        press(m, Control::T(1));
        press(m, Control::T(1));
        assert!(m.status.contains("cannot be deleted") && tmp.dirs().sounds().is_dir(), "{}", m.status);
    }
}

#[test]
fn renaming_keeps_the_keys_and_the_next_launch_on_the_same_files() {
    let tmp = TempDir::new("folders-rename");
    let host = FakeHost::with(lists());
    saved(&tmp, "Pad");
    saved(&tmp, "Lead");
    {
        let mut p = open(&tmp, &host);
        let m = &mut p.model;
        browse(m, 1);
        folder(m, "Keys");
        for s in ["Pad", "Lead"] {
            go(m, "Saved sounds");
            highlight(m, s);
            press(m, Control::Lift);
            go(m, "Keys");
            press(m, Control::Drop);
        }
        highlight(m, "Pad");
        press(m, Control::Sound(1));
        browse(m, 1);
        assert!(rows(m)[0].1.starts_with("Keys"), "opens on the folder the sound came from");
        assert!(View::of(m).list.unwrap().rows.iter().any(|r| r.mark && r.label == "Pad"));
        press(m, Control::T(2));
        name(m, "LEAD");
        assert!(m.status.contains("keeps its name") && m.status.contains("already one"), "{}", m.status);
        press(m, Control::T(2));
        name(m, "Soft pad");
        assert_eq!(m.status, "The sound is called Soft pad now");
        press(m, Control::T(0));
        name(m, "Saved Sounds");
        assert!(m.status.contains("already one"), "{}", m.status);
        press(m, Control::T(0));
        name(m, "Keyboards");
        assert_eq!(m.status, "The folder is called Keyboards now");
        assert_eq!(View::of(m).list.unwrap().sel, 3, "Soft pad is still highlighted");
        m.save_now();
    }
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    let file = tmp.dirs().sounds().join("Keyboards/Soft-pad.sound");
    assert_eq!(m.bank().slot(1).file.as_ref(), Some(&file));
    assert!(file.is_file());
    assert_eq!(m.sound().name, "Soft pad");
    m.act(Action::Turn { encoder: 0, steps: 4 });
    run_cmd(m, Cmd::SaveNamed);
    m.act(Action::Type('\n'));
    assert_eq!(Presets::at(file.parent().unwrap()).unwrap().load(&file).unwrap(), *m.sound(), "saved in its folder");
    let names = |d: PathBuf| std::fs::read_dir(d).unwrap().filter(|e| e.as_ref().unwrap().path().is_file()).count();
    assert_eq!((names(tmp.dirs().sounds()), names(tmp.dirs().sounds().join("Keyboards"))), (2, 2));
}

#[test]
fn deleting_asks_first_and_a_folder_with_anything_in_it_stays() {
    let tmp = TempDir::new("folders-delete");
    let host = FakeHost::with(lists());
    let pad = saved(&tmp, "Pad");
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    browse(m, 4);
    folder(m, "Keys");
    let dir = tmp.dirs().sounds().join("Keys");
    std::fs::write(dir.join("notes.txt"), "mine").unwrap();
    press(m, Control::T(1));
    assert!(m.status.contains("Keys is not deleted") && m.status.contains("notes.txt"), "{}", m.status);
    press(m, Control::T(1));
    assert_eq!(std::fs::read_to_string(dir.join("notes.txt")).unwrap(), "mine");
    std::fs::remove_file(dir.join("notes.txt")).unwrap();
    press(m, Control::T(1));
    assert!(m.status.contains("T2 again"), "{}", m.status);
    std::fs::write(dir.join("late.txt"), "mine").unwrap();
    press(m, Control::T(1));
    assert!(m.status.contains("late.txt") && dir.join("late.txt").is_file(), "looked at again: {}", m.status);
    std::fs::remove_file(dir.join("late.txt")).unwrap();
    std::fs::write(dir.join(".DS_Store"), "left by the Mac's file browser").unwrap();
    press(m, Control::T(1));
    press(m, Control::T(1));
    assert!(!dir.exists(), "{}", m.status);

    go(m, "Saved sounds");
    press(m, Control::Sound(4));
    let sound = m.sound().clone();
    browse(m, 4);
    go(m, "Saved sounds");
    press(m, Control::T(3));
    assert!(reel_app::panel::coach_line(m).contains("T4 again"), "{}", m.status);
    m.act(Action::Turn { encoder: 0, steps: 1 });
    go(m, "Saved sounds");
    press(m, Control::T(3));
    assert!(pad.is_file(), "a turn takes the question back");
    press(m, Control::T(3));
    assert!(!pad.exists());
    assert_eq!(m.status, "Deleted Pad; synth key 5 still plays it");
    assert_eq!((m.sound(), &m.bank().slot(4).file), (&sound, &None));
}

#[test]
fn what_changed_outside_the_app_is_said_and_nothing_is_made_again() {
    let tmp = TempDir::new("folders-outside");
    let host = FakeHost::with(lists());
    let pad = saved(&tmp, "Pad");
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    browse(m, 0);
    folder(m, "Keys");
    let dir = tmp.dirs().sounds().join("Keys");
    go(m, "Saved sounds");
    press(m, Control::Lift);
    go(m, "Keys");
    std::fs::remove_dir(&dir).unwrap();
    press(m, Control::Drop);
    assert!(m.status.contains("Pad is not copied: it is no longer there"), "{}", m.status);
    assert!(!dir.exists() && rows(m)[0].1.starts_with("Saved sounds"), "the list is read again: {:?}", rows(m));
    for (t, what) in [(None, "is not lifted"), (Some(2), "keeps its name"), (Some(3), "is not deleted")] {
        let text = std::fs::read(&pad).unwrap();
        press(m, Control::Back);
        browse(m, 0);
        go(m, "Saved sounds");
        std::fs::remove_file(&pad).unwrap();
        match t {
            None => press(m, Control::Lift),
            Some(2) => {
                press(m, Control::T(2));
                name(m, "New");
            }
            Some(t) => {
                press(m, Control::T(t));
                press(m, Control::T(t));
            }
        }
        assert!(m.status.contains(what) && m.status.contains("no longer there"), "{}", m.status);
        assert!(sounds(m).is_empty() && !pad.exists());
        std::fs::write(&pad, text).unwrap();
    }
}

#[test]
fn a_sound_loads_as_its_file_is_now_and_not_at_all_when_it_is_gone() {
    let tmp = TempDir::new("folders-load");
    let host = FakeHost::with(lists());
    let pad = saved(&tmp, "Pad");
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    browse(m, 0);
    folder(m, "Keys");
    go(m, "Saved sounds");
    press(m, Control::Lift);
    go(m, "Keys");
    press(m, Control::Drop);
    let dir = tmp.dirs().sounds().join("Keys");
    let file = dir.join("Pad.sound");
    let mut other = Presets::at(&dir).unwrap().load(&file).unwrap();
    other.params[0] = 0.987;
    Presets::at(&dir).unwrap().write(&file, &other).unwrap();
    press(m, Control::Sound(0));
    assert_eq!((m.sound(), &m.bank().slot(0).file), (&other, &Some(file.clone())), "{}", m.status);

    for (why, gone) in [("no longer there", false), ("no longer there", true), ("cannot be read", false)] {
        browse(m, 1);
        go(m, if why == "cannot be read" { "Saved sounds" } else { "Keys" });
        let before = m.bank().slot(1).clone();
        let was = dir.is_dir().then(|| std::fs::read(&file).unwrap());
        match (why, gone) {
            ("cannot be read", _) => std::fs::write(&pad, "half a file").unwrap(),
            (_, false) => std::fs::remove_file(&file).unwrap(),
            (_, true) => std::fs::remove_dir_all(&dir).unwrap(),
        }
        press(m, Control::Sound(1));
        assert!(m.status.contains("is not loaded") && m.status.contains(why), "{}", m.status);
        assert!(m.overlay.is_some() && m.bank().slot(1) == &before, "the key is as it was");
        assert_eq!(dir.is_dir(), !gone && why != "cannot be read");
        if let Some(was) = was.filter(|_| dir.is_dir()) {
            std::fs::write(&file, was).unwrap();
        }
        press(m, Control::Back);
    }
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_and_a_file_that_cannot_be_read_say_so() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = TempDir::new("folders-locked");
    let host = FakeHost::with(lists());
    saved(&tmp, "Pad");
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    browse(m, 0);
    folder(m, "Keys");
    let dir = tmp.dirs().sounds().join("Keys");
    std::fs::write(dir.join("odd.sound"), "unreadable").unwrap();
    go(m, "Saved sounds");
    press(m, Control::Lift);
    go(m, "Keys");
    press(m, Control::Drop);
    assert_eq!(sounds(m), ["Pad", "odd.sound"], "the file that cannot be read is named in its folder");
    let before = contents(&tmp);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    let mut said = Vec::new();
    press(m, Control::Drop);
    said.push(m.status.clone());
    press(m, Control::T(2));
    name(m, "Other");
    said.push(m.status.clone());
    press(m, Control::T(3));
    press(m, Control::T(3));
    said.push(m.status.clone());
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    for s in said {
        assert!(s.contains("does not allow changes"), "{s}");
    }
    highlight(m, "odd.sound");
    for c in [Control::Lift, Control::T(2), Control::T(3), Control::T(3), Control::Sound(0)] {
        press(m, c);
        assert!(m.status.contains("cannot be read") && m.naming.is_none(), "{c:?}: {}", m.status);
    }
    assert_eq!(contents(&tmp), before);
}

#[test]
fn a_copied_drum_kit_plays_its_recording_after_the_first_is_deleted() {
    let tmp = TempDir::new("folders-kit");
    let host = FakeHost::with(lists());
    let mut p = drum_kit(&tmp, &host);
    let m = &mut p.model;
    let take = m.sound().sample.clone().unwrap();
    run_cmd(m, Cmd::SaveNamed);
    name(m, "My kit");
    let recording = tmp.dirs().data.join("samples").join(&take);
    let bytes = std::fs::read(&recording).unwrap();
    browse(m, 0);
    folder(m, "Kits");
    go(m, "Drum sampler");
    highlight(m, "My kit");
    press(m, Control::Lift);
    go(m, "Kits");
    press(m, Control::Drop);
    go(m, "Drum sampler");
    highlight(m, "My kit");
    press(m, Control::T(3));
    press(m, Control::T(3));
    assert!(m.status.starts_with("Deleted My kit"), "{}", m.status);
    assert_eq!(std::fs::read(&recording).unwrap(), bytes, "the recording stays");
    m.save_now();

    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    browse(m, 5);
    go(m, "Kits");
    assert_eq!(rows(m)[2], ("My kit".to_string(), String::new()), "nothing is missing");
    press(m, Control::Sound(5));
    assert_eq!((m.sound().engine, m.sound().sample.as_ref()), (Kind::Drums, Some(&take)), "{}", m.status);
    let source = reel_app::panel::Source::Mouse;
    m.act(Action::KeyDown { key: 0, source, position: None });
    assert!(reel_dsp::analysis::rms(&host.render(4_800)) > 0.01, "and it is heard");
}

#[test]
fn the_list_and_the_tape_keep_what_each_lifted() {
    let tmp = TempDir::new("folders-clips");
    let host = FakeHost::with(lists());
    saved(&tmp, "Pad");
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    press(m, Control::Lift);
    assert!(m.tape.tape.lifted().is_some(), "outside the list LIFT is the tape's: {}", m.status);
    let on_tape = format!("{:?}", m.tape.tape.lifted());
    browse(m, 0);
    folder(m, "Keys");
    go(m, "Saved sounds");
    press(m, Control::Lift);
    assert_eq!(format!("{:?}", m.tape.tape.lifted()), on_tape);
    for c in [Control::Lift, Control::Drop] {
        press(m, Control::Shift);
        press(m, c);
        assert!(m.overlay.is_some());
        assert_eq!(format!("{:?}", m.tape.tape.lifted()), on_tape, "SHIFT with {c:?} is the list's as well");
    }
    press(m, Control::Back);
    press(m, Control::Sound(2));
    press(m, Control::Drop);
    assert_eq!(m.sound().name, "soft sine", "DROP outside puts the sound lifted there: {}", m.status);
    press(m, Control::Lift);
    browse(m, 2);
    go(m, "Keys");
    press(m, Control::Drop);
    assert_eq!(m.status, "Copied Pad into Keys; key 3 loads it", "the list's own lift is untouched");
    press(m, Control::Back);
    press(m, Control::Mode(Mode::Drum));
    run_cmd(m, Cmd::EngineChooser);
    let two = Kind::ALL.iter().position(|k| *k == Kind::TwoTone).unwrap() as i32;
    m.act(Action::Turn { encoder: 0, steps: two });
    press(m, Control::T(0));
    press(m, Control::Lift);
    assert!(m.tone_clip.is_some(), "{}", m.status);
    let tones = m.sound().tones;
    browse(m, 0);
    press(m, Control::Lift);
    assert!(m.tone_clip.is_some() && m.sound().tones == tones, "a key's sound stays lifted too");
}

#[test]
fn help_and_menu_know_the_list() {
    let tmp = TempDir::new("folders-help");
    saved(&tmp, "Pad");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    run_cmd(m, Cmd::SoundFolders);
    assert!(rows(m)[0].1.starts_with("Saved sounds"), "{:?}", rows(m));
    press(m, Control::Lift);
    let before = contents(&tmp);
    press(m, Control::Help);
    for c in [Control::Drop, Control::T(2), Control::T(3), Control::T(3)] {
        press(m, c);
    }
    assert!(contents(&tmp) == before && m.naming.is_none(), "help only says what a key does");
    let (what, job) = m.learn.card.clone().expect("a card");
    assert!(what == "T4" && job.contains("deletes the sound"), "{what}: {job}");
}

#[test]
fn every_screen_of_the_list_fits_in_both_looks() {
    let long = "a name as long as forty characters fills";
    for &skin in Skin::ALL {
        let tmp = TempDir::new("folders-fit");
        let host = FakeHost::with(lists());
        for s in ["Pad", "Lead", long] {
            saved(&tmp, s);
        }
        let mut p = open(&tmp, &host);
        p.model.settings.set("panel.skin", Some(skin.id()));
        let dir = png_dir(&format!("folders-{}", skin.id()));
        let mut n = 0;
        let mut check = |p: &mut reel_app::ui::Panel, name: &str| {
            for (size_name, size) in SIZES {
                let list = p.model.overlay.take();
                shot(p, size, vec![], None, "");
                p.model.overlay = list;
                let (texts, l) = shot(p, size, vec![], dir.as_deref(), &format!("{n:02}-{name}-{size_name}"));
                assert_fits(&texts, &format!("{name} {size_name} {}", skin.id()));
                let v = View::of(&p.model);
                if let Some(f) = &v.folders {
                    let on = |t: &str| texts.iter().any(|x| x.text.contains(t));
                    assert!(f.said.as_ref().is_none_or(|s| on(s)), "{name} {size_name}: {:?}", f.said);
                    assert!(!l.grid() || on("SHIFT T1") && on(&f.place), "{name} {size_name}");
                }
                let covered = l.sheet.intersects(l.transport[3]) || l.sheet.intersects(l.shift);
                assert!(p.model.naming.is_some() || l.list_keys.is_positive() == covered, "{name} {size_name}");
                if l.grid() && p.model.naming.is_none() {
                    assert!(!l.sheet.intersects(l.display), "the list is off the display");
                }
            }
            n += 1;
        };
        browse(&mut p.model, 0);
        check(&mut p, "opened");
        press(&mut p.model, Control::Shift);
        check(&mut p, "shift");
        press(&mut p.model, Control::T(0));
        check(&mut p, "naming");
        "Bass".chars().chain(['\n']).for_each(|c| p.model.act(Action::Type(c)));
        check(&mut p, "new-folder");
        go(&mut p.model, "Saved sounds");
        check(&mut p, "saved");
        highlight(&mut p.model, long);
        press(&mut p.model, Control::Lift);
        check(&mut p, "lifted-long");
        go(&mut p.model, "Bass");
        press(&mut p.model, Control::Drop);
        check(&mut p, "dropped");
        press(&mut p.model, Control::Drop);
        check(&mut p, "dropped-again");
        press(&mut p.model, Control::T(1));
        check(&mut p, "folder-not-empty");
        press(&mut p.model, Control::T(3));
        check(&mut p, "delete-asks");
        press(&mut p.model, Control::T(3));
        check(&mut p, "deleted");
        press(&mut p.model, Control::T(2));
        check(&mut p, "renaming-sound");
        press(&mut p.model, Control::Back);
        press(&mut p.model, Control::T(0));
        name(&mut p.model, long);
        check(&mut p, "long-folder");
        std::fs::write(tmp.dirs().sounds().join(long).join("from a newer version.sound"), "?").unwrap();
        press(&mut p.model, Control::Back);
        browse(&mut p.model, 0);
        go(&mut p.model, "a name as");
        highlight(&mut p.model, "from a newer version.sound");
        press(&mut p.model, Control::T(3));
        check(&mut p, "unreadable");
        go(&mut p.model, "FM");
        press(&mut p.model, Control::T(3));
        check(&mut p, "starting-stays");
        press(&mut p.model, Control::Help);
        press(&mut p.model, Control::T(1));
        check(&mut p, "help");
    }
}
