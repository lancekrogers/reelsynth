//! The user's folders of sounds: names, copies, renames and deletes, and that nothing is ever
//! written over or removed with something in it.

use reel_core::preset::to_text;
use reel_core::{Bank, Library, NAME_LIMIT, PresetError, Presets, Sound, Stamp, held_in};
use std::fs;
use std::path::{Path, PathBuf};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> TempDir {
        let p = std::env::temp_dir().join(format!("reelsynth-folders-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn named(name: &str, first: f32) -> Sound {
    let mut s = Bank::synth().sound().clone();
    s.name = name.into();
    s.params[0] = first;
    s
}

fn files(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> =
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

#[test]
fn folder_names_are_made_safe_and_never_collide_whatever_their_capitals() {
    let t = TempDir::new("names");
    let lib = Library::open(&t.0).unwrap();
    let made: Vec<String> = ["Bass", "../up", "a/b:c", "  two   words ", ".hidden", "ends.."]
        .into_iter()
        .map(|n| lib.create(n).unwrap().name)
        .collect();
    assert_eq!(made, ["Bass", "up", "a b c", "two words", "hidden", "ends"]);
    assert_eq!(files(&t.0).len(), 6, "all inside the folder: {:?}", files(&t.0));
    for taken in ["Bass", "bass", "BASS ", "A/B C"] {
        assert!(matches!(lib.create(taken), Err(PresetError::Taken(_))), "{taken}");
    }
    for bad in ["", "  ", "...", "/", "-", "NUL", "con.x", "com1", "LPT9"] {
        assert!(matches!(lib.create(bad), Err(PresetError::BadFolderName(_))), "{bad}");
    }
    let long = lib.create(&"x".repeat(200)).unwrap();
    assert_eq!(long.name.chars().count(), NAME_LIMIT);
    assert!(lib.create("company").is_ok() && lib.create("com10").is_ok());
    fs::write(t.0.join("notes"), "mine").unwrap();
    assert!(matches!(lib.create("Notes"), Err(PresetError::Taken(_))), "a file has the name");
    assert_eq!(fs::read_to_string(t.0.join("notes")).unwrap(), "mine");
}

#[test]
fn a_folder_renames_with_its_sounds_and_never_onto_another() {
    let t = TempDir::new("rename");
    let lib = Library::open(&t.0).unwrap();
    let a = lib.create("Bass").unwrap();
    lib.create("Keys").unwrap();
    Presets::at(&a.dir).unwrap().copy_in(&named("deep", 0.2)).unwrap();
    assert!(matches!(lib.rename(&a.dir, "keys"), Err(PresetError::Taken(_))));
    assert_eq!(files(&a.dir), ["deep.sound"]);
    let b = lib.rename(&a.dir, "BASS").unwrap();
    assert_eq!(files(&t.0), ["BASS", "Keys"], "only the capitals change");
    let c = lib.rename(&b.dir, "Low end").unwrap();
    assert_eq!(files(&c.dir), ["deep.sound"]);
    let gone = lib.rename(&b.dir, "again").unwrap_err();
    assert!(gone.plain().contains("no longer there"), "{}", gone.plain());
}

#[test]
fn only_an_empty_folder_is_deleted_and_the_refusal_says_what_it_holds() {
    let t = TempDir::new("delete");
    let lib = Library::open(&t.0).unwrap();
    let f = lib.create("Bass").unwrap();
    let refused = |what: &str| {
        let e = lib.delete(&f.dir).unwrap_err();
        assert!(matches!(&e, PresetError::NotEmpty(w) if w.contains(what)), "{e}: wanted {what}");
    };
    fs::write(f.dir.join(".hidden"), "x").unwrap();
    refused("the hidden file .hidden");
    fs::remove_file(f.dir.join(".hidden")).unwrap();
    fs::create_dir(f.dir.join("inner")).unwrap();
    refused("inner");
    fs::remove_dir(f.dir.join("inner")).unwrap();
    fs::write(f.dir.join("notes.txt"), "mine").unwrap();
    refused("notes.txt");
    fs::write(f.dir.join("broken.sound"), "?").unwrap();
    refused("1 sound");
    assert_eq!(files(&f.dir), ["broken.sound", "notes.txt"]);
    for file in files(&f.dir) {
        fs::remove_file(f.dir.join(file)).unwrap();
    }
    lib.delete(&f.dir).unwrap();
    assert!(lib.folders().unwrap().is_empty());
}

#[test]
fn a_folder_the_macs_file_browser_has_shown_is_still_empty_and_nothing_else_is() {
    let t = TempDir::new("browsed");
    let lib = Library::open(&t.0).unwrap();
    fs::write(t.0.join(".DS_Store"), "the one above").unwrap();
    let f = lib.create("Bass").unwrap();
    let left = f.dir.join(".DS_Store");
    fs::write(&left, "x").unwrap();
    assert_eq!(held_in(&f.dir).unwrap(), None);
    for other in ["notes.txt", ".hidden", ".ds_store2", "deep.sound"] {
        fs::write(f.dir.join(other), "mine").unwrap();
        let e = lib.delete(&f.dir).unwrap_err();
        assert!(matches!(&e, PresetError::NotEmpty(w) if !w.contains("more")), "{other}: {e}");
        assert!(left.is_file() && f.dir.join(other).is_file(), "{other}: nothing was removed");
        fs::remove_file(f.dir.join(other)).unwrap();
    }
    lib.delete(&f.dir).unwrap();
    assert!(!f.dir.exists());
    assert_eq!(files(&t.0), [".DS_Store"], "only the folder's own is removed");

    let f = lib.create("Bass").unwrap();
    fs::create_dir(f.dir.join(".DS_Store")).unwrap();
    assert!(matches!(lib.delete(&f.dir), Err(PresetError::NotEmpty(_))), "a folder of that name is kept");
    fs::remove_dir(f.dir.join(".DS_Store")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(t.0.join(".DS_Store"), f.dir.join(".DS_Store")).unwrap();
        assert!(matches!(lib.delete(&f.dir), Err(PresetError::NotEmpty(_))), "a link of that name is kept");
    }
}

#[test]
fn a_copy_takes_a_free_name_and_every_file_before_it_stays_byte_for_byte() {
    let t = TempDir::new("copy");
    let p = Presets::open(&t.0).unwrap();
    let (first, name) = p.copy_in(&named("Pad", 0.1)).unwrap();
    assert_eq!(name, "Pad");
    let before = fs::read(&first).unwrap();
    let names: Vec<String> = (0..3).map(|i| p.copy_in(&named("pad", 0.2 + i as f32 * 0.1)).unwrap().1).collect();
    assert_eq!(names, ["pad 2", "pad 3", "pad 4"]);
    assert_eq!(p.copy_in(&named("Pad 3", 0.9)).unwrap().1, "Pad 5", "a number counts on");
    assert_eq!(fs::read(&first).unwrap(), before);
    let long = "y".repeat(NAME_LIMIT);
    let twice: Vec<String> = (0..2).map(|_| p.copy_in(&named(&long, 0.5)).unwrap().1).collect();
    assert_ne!(twice[0], twice[1]);
    assert!(twice[1].chars().count() <= NAME_LIMIT && twice[1].ends_with(" 2"), "{twice:?}");
    fs::write(t.0.join("Lead.sound"), "unreadable").unwrap();
    let (file, name) = p.copy_in(&named("Lead", 0.3)).unwrap();
    assert_eq!((name.as_str(), file.file_name().unwrap().to_str().unwrap()), ("Lead", "Lead-2.sound"));
    assert_eq!(fs::read_to_string(t.0.join("Lead.sound")).unwrap(), "unreadable");
    let (ok, bad) = p.list().unwrap();
    assert_eq!((ok.len(), bad.len()), (8, 1));
}

#[test]
fn a_copy_is_the_whole_sound_with_lines_this_version_does_not_know() {
    let t = TempDir::new("whole");
    let p = Presets::open(&t.0).unwrap();
    let text = to_text(&named("Pad", 0.1)).replace("end\n", "colour teal\nend\n");
    fs::write(t.0.join("Pad.sound"), &text).unwrap();
    let to = Library::open(&t.0).unwrap().create("Bass").unwrap();
    let sound = p.load(&t.0.join("Pad.sound")).unwrap();
    let (file, _) = Presets::at(&to.dir).unwrap().copy_in(&sound).unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), text);
}

#[test]
fn a_sound_renames_in_place_for_capitals_and_never_onto_another() {
    let t = TempDir::new("rename-sound");
    let p = Presets::open(&t.0).unwrap();
    let (pad, _) = p.copy_in(&named("pad", 0.1)).unwrap();
    let (lead, _) = p.copy_in(&named("Lead", 0.7)).unwrap();
    let before = fs::read(&lead).unwrap();
    assert!(matches!(p.rename(&pad, "LEAD"), Err(PresetError::Taken(_))));
    assert!(matches!(p.rename(&pad, "  "), Err(PresetError::BadName)));
    let (same, name) = p.rename(&pad, "Pad").unwrap();
    assert_eq!((same.as_path(), name.as_str()), (pad.as_path(), "Pad"));
    assert_eq!(p.load(&pad).unwrap().name, "Pad", "the only copy is still there");
    let (new, _) = p.rename(&pad, "Le/ad").unwrap();
    assert_eq!(files(&t.0), ["Le-ad.sound", "Lead.sound"]);
    assert_eq!((p.load(&new).unwrap().name.as_str(), p.load(&new).unwrap().params[0]), ("Le/ad", 0.1));
    assert_eq!(fs::read(&lead).unwrap(), before);
    fs::write(t.0.join("odd.sound"), "unreadable").unwrap();
    assert!(p.rename(&t.0.join("odd.sound"), "x").unwrap_err().plain().contains("cannot be read"));
    assert_eq!(fs::read_to_string(t.0.join("odd.sound")).unwrap(), "unreadable");
}

#[test]
fn slots_follow_a_renamed_file_and_folder_and_let_go_of_a_deleted_one() {
    let t = TempDir::new("slots");
    let lib = Library::open(&t.0).unwrap();
    let dir = lib.create("Bass").unwrap().dir;
    let p = Presets::at(&dir).unwrap();
    let mut bank = Bank::synth();
    let (file, _) = p.copy_in(&named("deep", 0.2)).unwrap();
    bank.load(3, p.load(&file).unwrap(), Some(file.clone())).unwrap();
    bank.select(3);
    bank.edit(|s| s.params[1] = 0.9);
    let others = bank.slot(0).clone();
    let (new, name) = p.rename(&file, "deeper").unwrap();
    bank.moved(&file, &new, Some(&name));
    assert_eq!((bank.sound().name.as_str(), bank.slot(3).saved.name.as_str()), ("deeper", "deeper"));
    assert!(bank.slot(3).changed() && bank.sound().params[1] == 0.9, "the edit is kept");
    let to = lib.rename(&dir, "Low").unwrap().dir;
    bank.moved(&dir, &to, None);
    let at = bank.slot(3).file.clone().unwrap();
    assert!(at.is_file() && at.starts_with(&to));
    let now = Stamp::from_unix(0);
    assert_eq!(bank.save(3, &Presets::at(&to).unwrap(), Some("deeper"), now).unwrap(), at, "saves to its own file");
    assert_eq!(files(&to).len(), 1);
    Presets::at(&to).unwrap().delete(&at).unwrap();
    assert_eq!(bank.forget(&at), [3]);
    assert!(bank.slot(3).file.is_none() && bank.sound().name == "deeper", "the key keeps its sound");
    assert_eq!(bank.slot(0), &others);
}

#[cfg(unix)]
#[test]
fn a_folder_that_is_gone_is_not_made_again_and_one_that_is_read_only_says_so() {
    use std::os::unix::fs::PermissionsExt;
    let t = TempDir::new("gone");
    let lib = Library::open(&t.0).unwrap();
    let dir = lib.create("Bass").unwrap().dir;
    let p = Presets::at(&dir).unwrap();
    let (file, _) = p.copy_in(&named("deep", 0.2)).unwrap();
    let before = fs::read(&file).unwrap();
    let mode = |m: u32| fs::set_permissions(&dir, fs::Permissions::from_mode(m)).unwrap();
    mode(0o555);
    let all = [p.copy_in(&named("x", 0.1)).map(|_| ()), p.rename(&file, "y").map(|_| ()), p.delete(&file)];
    mode(0o755);
    for r in all {
        let why = r.unwrap_err().plain();
        assert!(why.contains("does not allow changes"), "{why}");
    }
    assert_eq!((files(&dir), fs::read(&file).unwrap()), (vec!["deep.sound".to_string()], before));
    fs::remove_dir_all(&dir).unwrap();
    assert!(Presets::at(&dir).is_err() && p.copy_in(&named("x", 0.1)).is_err());
    assert!(!dir.exists());
}

#[test]
fn a_write_that_fails_leaves_no_file_behind_and_a_full_disk_is_named() {
    let t = TempDir::new("full");
    fs::create_dir(t.0.join("Pad.sound")).unwrap();
    let r = Presets::open(&t.0).unwrap().write(&t.0.join("Pad.sound"), &named("Pad", 0.1));
    assert!(r.is_err(), "a folder is in the way");
    assert_eq!(files(&t.0), ["Pad.sound"], "and the half-written file is gone");
    let full = PresetError::Io { what: "writing".into(), source: std::io::ErrorKind::StorageFull.into() };
    assert_eq!(full.plain(), "the disk is full");
}
