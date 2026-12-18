//! What the list of sounds does to the user's folders and files: SHIFT then T1 makes a folder,
//! T1 and T2 name and delete the one shown, T3 and T4 the sound highlighted, and LIFT then DROP
//! copies a sound into another folder. The starting sounds can only be copied.

use super::model::Model;
use super::naming::{self, NameTarget};
use super::screens::Encoder;
use super::sound_list::{self, Ask, Place, SAVED, noun, picked, place, place_name, refresh, short};
use super::types::{Action, Control, Hue, Mode, RowAction};
use super::view::Light;
use reel_core::{Library, PresetError, Presets, Sound};
use std::path::{Path, PathBuf};

fn library(m: &Model) -> Result<Library, PresetError> {
    let root = m.dirs.as_ref().map(|d| d.sounds()).unwrap_or_default();
    Library::open(&root)
}

/// A name short enough for the line that says what happened.
fn brief(name: &str) -> String {
    short(name, 24)
}

fn gone(e: &PresetError) -> bool {
    matches!(e, PresetError::Io { source, .. } if source.kind() == std::io::ErrorKind::NotFound)
}

/// Says what did not happen and why; a list that no longer matches the files is read again.
pub(super) fn failed(m: &mut Model, what: &str, e: PresetError) {
    if gone(&e) {
        refresh(m, None, None);
    }
    say(m, format!("{what}: {}", e.plain()));
}

/// Says how a job over the list ended, also where the list hides the line that says it.
fn say(m: &mut Model, text: String) {
    m.status = text;
    m.sound_list.said = true;
}

/// T1 to T4 over the list of sounds: true when it was open and took the key.
pub(super) fn t_key(m: &mut Model, i: usize, shift: bool) -> bool {
    if sound_list::slot(m).is_none() || shift && i > 0 {
        return false;
    }
    m.sound_list.said = false;
    match i {
        0 if shift => start_folder(m),
        0 => rename_folder(m),
        1 => delete_folder(m),
        2 => rename_sound(m),
        _ => delete_sound(m),
    }
    true
}

fn start_folder(m: &mut Model) {
    if m.dirs.is_none() {
        say(m, "Cannot make a folder: there is no data folder to keep sounds in".into());
        return;
    }
    m.sound_list.asked = None;
    naming::start(m, NameTarget::NewFolder);
    m.status = "Type a name for the new folder, then Done; Cancel makes none".into();
}

/// The folder shown, if the user made it; else says why it keeps its name and place.
fn own_folder(m: &mut Model) -> Option<(String, PathBuf)> {
    let blue = Hue::Blue.name();
    let why = match place(m) {
        Some(Place::Folder { name, dir }) => return Some((name.clone(), dir.clone())),
        Some(Place::Saved(_)) => format!("{SAVED} is where every save goes: it keeps its name and cannot be deleted"),
        _ => format!("{} is not a folder: turn {blue} to one, or SHIFT then T1 makes one", place_name(m)),
    };
    say(m, why);
    None
}

/// The saved sound highlighted, or says why there is nothing to change.
fn own_sound(m: &mut Model) -> Option<(String, PathBuf)> {
    let why = match picked(m) {
        None => format!("{} is empty", place_name(m)),
        Some(e) if e.sound.is_none() => format!("{} cannot be read, so it is left as it is", brief(&e.label)),
        Some(e) => match &e.file {
            Some(f) => return Some((e.label.clone(), f.clone())),
            None => format!("{} is a starting sound and stays as it is; a copy of it can be changed", brief(&e.label)),
        },
    };
    say(m, why);
    None
}

fn rename_folder(m: &mut Model) {
    m.sound_list.asked = None;
    if let Some((_, dir)) = own_folder(m) {
        m.sound_list.renaming = Some(dir);
        naming::start(m, NameTarget::Folder);
    }
}

fn rename_sound(m: &mut Model) {
    m.sound_list.asked = None;
    if let Some((_, file)) = own_sound(m) {
        m.sound_list.renaming = Some(file);
        naming::start(m, NameTarget::SoundFile);
    }
}

/// The name a rename starts from.
pub(super) fn old_name(m: &Model, target: NameTarget) -> String {
    match target {
        NameTarget::Folder => place_name(m),
        NameTarget::SoundFile => picked(m).map(|e| e.label.clone()).unwrap_or_default(),
        _ => String::new(),
    }
}

/// The name typed for a new folder, a folder or a saved sound.
pub(super) fn named(m: &mut Model, target: NameTarget, typed: &str) {
    let path = m.sound_list.renaming.take();
    m.sound_list.said = false;
    match (target, path) {
        (NameTarget::NewFolder, _) => make_folder(m, typed),
        (NameTarget::Folder, Some(dir)) => name_folder(m, &dir, typed),
        (NameTarget::SoundFile, Some(file)) => name_sound(m, &file, typed),
        _ => {}
    }
}

/// The name of the saved sounds' own folder, which no other may take.
fn kept(typed: &str) -> Result<(), PresetError> {
    let taken = reel_core::plain_name(typed).to_lowercase() == SAVED.to_lowercase();
    if taken { Err(PresetError::Taken(SAVED.into())) } else { Ok(()) }
}

fn make_folder(m: &mut Model, typed: &str) {
    match kept(typed).and_then(|()| library(m)).and_then(|l| l.create(typed)) {
        Ok(f) => {
            refresh(m, Some(&f.dir), None);
            m.status = match &m.sound_list.clip {
                Some(c) => format!("Made the folder {}: DROP puts {} in it", brief(&f.name), brief(&c.name)),
                None => format!("Made the folder {}: turn to a {}, LIFT it, come back, DROP", brief(&f.name), noun(m)),
            };
        }
        Err(e) => failed(m, "No folder was made", e),
    }
}

fn name_folder(m: &mut Model, dir: &Path, typed: &str) {
    match kept(typed).and_then(|()| library(m)).and_then(|l| l.rename(dir, typed)) {
        Ok(f) => {
            for bank in [&mut m.sounds.synth, &mut m.sounds.drum] {
                bank.moved(dir, &f.dir, None);
            }
            let file = picked(m).and_then(|e| e.file.as_ref()?.strip_prefix(dir).ok().map(|r| f.dir.join(r)));
            refresh(m, Some(&f.dir), file.as_deref());
            say(m, format!("The folder is called {} now", f.name));
            m.changed();
        }
        Err(e) => failed(m, "The folder keeps its name", e),
    }
}

fn name_sound(m: &mut Model, file: &Path, typed: &str) {
    let dir = file.parent().unwrap_or(Path::new(""));
    match Presets::at(dir).and_then(|p| p.rename(file, typed)) {
        Ok((new, name)) => {
            for bank in [&mut m.sounds.synth, &mut m.sounds.drum] {
                bank.moved(file, &new, Some(&name));
            }
            refresh(m, None, Some(&new));
            say(m, format!("The {} is called {name} now", noun(m)));
            m.changed();
        }
        Err(e) => failed(m, &format!("The {} keeps its name", noun(m)), e),
    }
}

fn delete_folder(m: &mut Model) {
    let asked = m.sound_list.asked.take() == Some(Ask::DeleteFolder);
    let Some((name, dir)) = own_folder(m) else { return };
    if !asked {
        match empty(&dir) {
            Ok(()) => {
                m.sound_list.asked = Some(Ask::DeleteFolder);
                m.status = format!("Press T2 again to delete the empty folder {}; a turn keeps it", brief(&name));
            }
            Err(e) => failed(m, &format!("{} is not deleted", brief(&name)), e),
        }
        return;
    }
    match library(m).and_then(|l| l.delete(&dir)) {
        Ok(()) => {
            refresh(m, None, None);
            say(m, format!("Deleted the folder {name}"));
        }
        Err(e) => failed(m, &format!("{} is not deleted", brief(&name)), e),
    }
}

fn empty(dir: &Path) -> Result<(), PresetError> {
    reel_core::held_in(dir)?.map_or(Ok(()), |what| Err(PresetError::NotEmpty(what)))
}

fn delete_sound(m: &mut Model) {
    let asked = m.sound_list.asked.take() == Some(Ask::DeleteSound);
    let Some((name, file)) = own_sound(m) else { return };
    if !asked {
        m.sound_list.asked = Some(Ask::DeleteSound);
        m.status =
            format!("Press T4 again to delete {} from {}; a turn keeps it", brief(&name), brief(&place_of(m, &file)));
        return;
    }
    let dir = file.parent().unwrap_or(Path::new(""));
    match Presets::at(dir).and_then(|p| p.delete(&file)) {
        Ok(()) => {
            let mut keys = Vec::new();
            for bank in [&mut m.sounds.synth, &mut m.sounds.drum] {
                let mode = keys.len();
                keys.push((mode, bank.forget(&file)));
            }
            let on = |(mode, k): &(usize, Vec<usize>)| {
                let mode = if *mode == 0 { Mode::Synth } else { Mode::Drum };
                k.first().map(|i| format!("{} key {} still plays it", mode.name(), i + 1))
            };
            let still = keys.iter().find_map(on).map(|s| format!("; {s}")).unwrap_or_default();
            refresh(m, None, None);
            say(m, format!("Deleted {name}{still}"));
            m.changed();
        }
        Err(e) => failed(m, &format!("{} is not deleted", brief(&name)), e),
    }
}

/// The folder a saved file is in, as the list calls it.
fn place_of(m: &Model, file: &Path) -> String {
    let dir = file.parent();
    if dir == m.dirs.as_ref().map(|d| d.sounds()).as_deref() {
        return SAVED.into();
    }
    dir.and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// LIFT and DROP over the list of sounds: true when it was open. What the tape or a key lifted
/// is kept apart from this.
pub(super) fn lift_drop(m: &mut Model, lift: bool) -> bool {
    if sound_list::slot(m).is_none() {
        return false;
    }
    m.sound_list.asked = None;
    m.sound_list.said = false;
    if lift {
        lift_sound(m)
    } else {
        drop_sound(m)
    }
    true
}

/// A sound as its file is now, which may have changed since it was `listed`.
pub(super) fn now(file: &Option<PathBuf>, listed: Sound) -> Result<Sound, PresetError> {
    match file {
        Some(f) => Presets::at(f.parent().unwrap_or(Path::new(""))).and_then(|p| p.load(f)),
        None => Ok(listed),
    }
}

fn lift_sound(m: &mut Model) {
    let Some(entry) = picked(m).cloned() else {
        say(m, format!("{} is empty: there is nothing to lift", place_name(m)));
        return;
    };
    let Some(listed) = entry.sound else {
        say(m, format!("{} cannot be read, so it is not copied", brief(&entry.label)));
        return;
    };
    match now(&entry.file, listed) {
        Ok(sound) => {
            m.status = format!("Lifted {}: turn {} to a folder, then DROP", brief(&sound.name), Hue::Blue.name());
            m.sound_list.clip = Some(sound);
        }
        Err(e) => failed(m, &format!("{} is not lifted", brief(&entry.label)), e),
    }
}

fn drop_sound(m: &mut Model) {
    let key = sound_list::slot(m).unwrap_or(0) + 1;
    let blue = Hue::Blue.name();
    let Some(sound) = m.sound_list.clip.clone() else {
        say(m, format!("Nothing is lifted from this list yet: highlight a {} and press LIFT", noun(m)));
        return;
    };
    let dir = match place(m) {
        Some(Place::Folder { dir, .. } | Place::Saved(dir)) => dir.clone(),
        _ => {
            say(m, format!("Copies go into folders: turn {blue} to one, then DROP; SHIFT then T1 makes one"));
            return;
        }
    };
    let folder = brief(&place_name(m));
    match Presets::at(&dir).and_then(|p| p.copy_in(&sound)) {
        Ok((file, name)) => {
            refresh(m, Some(&dir), Some(&file));
            let text = if name == sound.name {
                format!("Copied {} into {folder}; key {key} loads it", brief(&name))
            } else {
                format!("{folder} has that name already: the copy is called {name}")
            };
            say(m, text);
        }
        Err(e) => failed(m, &format!("{} is not copied", brief(&sound.name)), e),
    }
}

/// Where a save of slot `slot` under `name` goes: back to the folder its file is in when it
/// keeps its name, else to the saved sounds.
pub(super) fn home_of(m: &Model, mode: Mode, slot: usize, name: &str) -> Option<PathBuf> {
    let root = m.dirs.as_ref()?.sounds();
    let bank = if mode == Mode::Drum { &m.sounds.drum } else { &m.sounds.synth };
    let s = bank.slot(slot);
    let own = s.file.as_ref().filter(|f| f.is_file() && reel_core::clean_name(name).as_ref() == Some(&s.saved.name));
    let dir = own.and_then(|f| f.parent()).filter(|d| d.parent() == Some(root.as_path()));
    Some(dir.map_or(root.clone(), Path::to_path_buf))
}

pub(super) fn coach(m: &Model, slot: usize) -> String {
    let key = slot + 1;
    let (a, b, noun) = (Hue::Blue.name(), Hue::Green.name(), noun(m));
    let name = |n: usize| picked(m).map(|e| short(&e.label, n)).unwrap_or_default();
    let place_is = short(&place_name(m), 24);
    match m.sound_list.asked {
        Some(Ask::Load) => {
            return format!("Press {key} again to load over the changes on key {key}, or Close to keep them");
        }
        Some(Ask::DeleteSound) => return format!("Delete {}? T4 again deletes it; a turn keeps it", name(28)),
        Some(Ask::DeleteFolder) => {
            return format!("Delete the folder {place_is}? T2 again deletes it; a turn keeps it");
        }
        None => {}
    }
    if m.shift() {
        return "SHIFT on: T1 makes a new folder; a tap on SHIFT ends it".into();
    }
    if picked(m).is_some_and(|e| e.sound.is_none()) {
        return format!("{} cannot be read and is left as it is; {b} picks another {noun}", name(24));
    }
    let clip = m.sound_list.clip.as_ref().map(|c| short(&c.name, 20));
    match (place(m), clip) {
        (Some(Place::Folder { .. }), Some(c)) if picked(m).is_none() => {
            format!("Empty: DROP puts {c} here; T1 names the folder, T2 deletes it")
        }
        (Some(Place::Folder { .. }), None) if picked(m).is_none() => {
            format!("Empty: turn {a} to a {noun}, LIFT it, come back and DROP; T1 names the folder, T2 deletes it")
        }
        (Some(Place::Folder { .. } | Place::Saved(_)), Some(c)) => {
            format!("DROP puts {c} here; key {key} loads the {noun} shown; T3 names it, T4 deletes it")
        }
        (Some(Place::Folder { .. }), None) => {
            format!("{b} picks the {noun}, key {key} loads it; T3 names it, T4 deletes it; T1 names the folder")
        }
        (Some(Place::Saved(_)), None) => {
            format!("{b} picks the {noun}, key {key} loads it; LIFT copies it, T3 names it, T4 deletes it")
        }
        (_, Some(c)) => format!("{c} is lifted: turn {a} to a folder and DROP; SHIFT then T1 makes one"),
        _ => format!(
            "{a} picks the engine or folder, {b} the {noun}; key {key} or a second tap loads it; LIFT copies it"
        ),
    }
}

/// The same where the list covers the keys and has buttons under it.
fn tap_hint(m: &Model, slot: usize) -> String {
    let (key, noun) = (slot + 1, noun(m));
    let name = picked(m).map(|e| short(&e.label, 24)).unwrap_or_default();
    match m.sound_list.asked {
        Some(Ask::Load) => {
            return format!("Tap Load again to load over the changes on key {key}, or Close to keep them");
        }
        Some(Ask::DeleteSound) => return format!("Delete {name}? Tap again to delete; Close keeps it"),
        Some(Ask::DeleteFolder) => return "Delete this empty folder? Tap again to delete; < Place keeps it".into(),
        None => {}
    }
    let clip = m.sound_list.clip.as_ref().map(|c| short(&c.name, 20));
    let target = matches!(place(m), Some(Place::Folder { .. } | Place::Saved(_)));
    match (clip, picked(m)) {
        (Some(c), _) if target => {
            format!("Paste here puts {c} in this folder; Load puts the {noun} shown on key {key}")
        }
        (Some(c), _) => format!("{c} is copied: Place > goes to the next folder, then Paste here"),
        (None, None) => format!("Empty: Place > goes to the {noun}s; tap one, Copy, come back and Paste here"),
        (None, Some(_)) => format!("Tap a {noun}, then Load puts it on key {key}; Copy takes it to another folder"),
    }
}

/// What the T keys do over the list, as their labels.
pub(super) const T_NAMES: [&str; 4] = ["name folder", "delete folder", "name sound", "delete sound"];

/// What the display says the keys do while the list is open.
#[derive(Clone, Debug, PartialEq)]
pub struct FoldersView {
    pub place: String,
    /// What the coach line says the keys do, and the same for the buttons under the list.
    pub hints: [String; 2],
    /// How the last job ended, until the highlight moves.
    pub said: Option<String>,
    /// A key or two, and what they do.
    pub jobs: [(&'static str, String); 3],
    pub t_names: [&'static str; 4],
    /// The T key whose second press deletes something.
    pub asked: Option<usize>,
}

fn asked_key(m: &Model) -> Option<usize> {
    match m.sound_list.asked {
        Some(Ask::DeleteFolder) => Some(1),
        Some(Ask::DeleteSound) => Some(3),
        _ => None,
    }
}

pub(super) fn view(m: &Model) -> Option<FoldersView> {
    let slot = sound_list::slot(m)?;
    let drop = match &m.sound_list.clip {
        Some(c) => format!("paste {}", short(&c.name, 12)),
        None => "nothing lifted yet".into(),
    };
    let jobs = [("LIFT", format!("copy the {}", noun(m))), ("DROP", drop), ("SHIFT T1", "new folder".into())];
    let said = (m.sound_list.said && !m.shift()).then(|| m.status.clone());
    let hints = [coach(m, slot), tap_hint(m, slot)];
    Some(FoldersView { place: short(&place_name(m), 28), hints, said, jobs, t_names: T_NAMES, asked: asked_key(m) })
}

pub(super) fn title(m: &Model) -> Option<String> {
    let slot = sound_list::slot(m)?;
    Some(format!("{}s for key {}", if noun(m) == "kit" { "Kit" } else { "Sound" }, slot + 1))
}

pub(super) fn lights(m: &Model) -> Vec<(Control, Light)> {
    if sound_list::slot(m).is_none() {
        return Vec::new();
    }
    let lit = |i: usize| if asked_key(m) == Some(i) { Light::Armed } else { Light::Off };
    (0..4).map(|i| (Control::T(i), lit(i))).collect()
}

pub(super) fn encoders(m: &Model) -> Option<[Encoder; 4]> {
    sound_list::slot(m)?;
    let e = |i: usize, name: &str, value: String, help: &str| Encoder {
        hue: Hue::ALL[i],
        name: name.into(),
        value,
        position: 0.0,
        other: None,
        dead: false,
        help: help.into(),
    };
    let none = |i: usize| Encoder { dead: true, ..e(i, "", "-".into(), "does nothing in this list") };
    let target = matches!(place(m), Some(Place::Folder { .. } | Place::Saved(_)));
    let picked = picked(m).map_or("-".into(), |x| short(&x.label, 14));
    Some([
        e(0, if target { "folder" } else { "engine" }, short(&place_name(m), 14), "picks the engine or folder to list"),
        e(1, noun(m), picked, "picks what the sound key loads, LIFT copies, T3 names and T4 deletes"),
        none(2),
        none(3),
    ])
}

/// A button for a job whose key the list covers.
#[derive(Clone, Debug, PartialEq)]
pub struct ListKey {
    pub label: String,
    pub light: Light,
    /// What a press of it does: the same as the keys'.
    pub does: Vec<Action>,
}

/// The buttons under the list where it hides the keys: the folder's, then the sound's.
pub(super) fn keys(m: &Model) -> Vec<ListKey> {
    if sound_list::slot(m).is_none() {
        return Vec::new();
    }
    let press = |c: Control| vec![Action::Press(c), Action::Release(c)];
    // SHIFT may be on from before the list hid it.
    let with = |shift: bool, c: Control| match m.shift() == shift {
        true => press(c),
        false => [press(Control::Shift), press(c)].concat(),
    };
    let (tap, shifted) = (|c: Control| with(false, c), |c: Control| with(true, c));
    let turn = |steps: i32| vec![Action::Turn { encoder: 0, steps }];
    let on = |yes: bool| if yes { Light::Off } else { Light::Dim };
    let folder = matches!(place(m), Some(Place::Folder { .. }));
    let target = folder || matches!(place(m), Some(Place::Saved(_)));
    let sound = picked(m).is_some_and(|e| e.sound.is_some());
    let own = picked(m).is_some_and(|e| e.file.is_some());
    let delete = |i: usize, yes: bool, what: &str| match asked_key(m) == Some(i) {
        true => ("Tap again to delete".to_string(), Light::Armed, tap(Control::T(i))),
        false => (format!("Delete {what}"), on(yes), tap(Control::T(i))),
    };
    let noun = noun(m);
    let all = [
        ("< Place".into(), Light::Off, turn(-1)),
        ("Place >".into(), Light::Off, turn(1)),
        ("New folder".into(), Light::Off, shifted(Control::T(0))),
        ("Name folder".into(), on(folder), tap(Control::T(0))),
        delete(1, folder, "folder"),
        ("Load".into(), on(sound), vec![Action::Row(RowAction::Activate)]),
        ("Copy".into(), on(sound), tap(Control::Lift)),
        ("Paste here".into(), on(target && m.sound_list.clip.is_some()), tap(Control::Drop)),
        (format!("Name {noun}"), on(own), tap(Control::T(2))),
        delete(3, own, noun),
    ];
    all.into_iter().map(|(label, light, does)| ListKey { label, light, does }).collect()
}

/// What help says about a control while the list is open: its name there and its job.
pub(super) fn explain(m: &Model, c: Control) -> Option<(String, String)> {
    let slot = sound_list::slot(m)?;
    let noun = noun(m);
    let shift = m.shift();
    let job = match c {
        Control::T(0) if shift => "makes a new folder for sounds".into(),
        Control::T(0) => "gives the folder shown another name".into(),
        Control::T(1) if !shift => "deletes the folder shown, if it is empty, after asking".into(),
        Control::T(2) if !shift => format!("gives the {noun} highlighted another name"),
        Control::T(3) if !shift => format!("deletes the {noun} highlighted from its folder, after asking"),
        Control::Lift => format!("copies the {noun} highlighted, to DROP it into a folder"),
        Control::Drop => "puts a copy of what LIFT took from this list into the folder shown".into(),
        Control::Encoder(0) => "turned, it picks the engine or folder whose sounds are listed".into(),
        Control::Encoder(1) => format!("turned, it picks the {noun}; a tap loads it"),
        Control::Sound(i) if i == slot && !shift => format!("loads the {noun} highlighted into this key"),
        _ => return None,
    };
    let name = if shift { format!("SHIFT + {}", c.label()) } else { c.label() };
    Some((name, job))
}
