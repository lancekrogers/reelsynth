//! The list of sounds for a key: the user's folders, the saved sounds, and the engines with the
//! sounds of each. Blue picks the place, the second encoder the sound, and the sound key that
//! opened it loads the sound. What it does to folders and files is in `folders`.

use super::lists::ListRow;
use super::model::Model;
use super::params::engine_label;
use super::types::{Chooser, Hue, Mode, Overlay, RowAction};
use reel_core::{Bank, HIT_ENV, Library, Presets, Sound};
use reel_dsp::Kind;
use reel_dsp::two_tone::KITS;
use std::path::{Path, PathBuf};

/// Rows above the sounds: the place, and the heading.
const ABOVE: usize = 2;
/// What the folder that saving writes to is called here.
pub(super) const SAVED: &str = "Saved sounds";

/// Where sounds are listed from.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Place {
    /// A folder the user made.
    Folder { name: String, dir: PathBuf },
    /// The folder every save goes to.
    Saved(PathBuf),
    /// The starting and the saved sounds of one engine.
    Engine(Kind),
    /// Files among the saved sounds that cannot be read.
    Broken,
}

/// A sound to load, or a file that cannot be read.
#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub label: String,
    pub sound: Option<Sound>,
    pub file: Option<PathBuf>,
    /// What is wrong with it, if anything.
    trouble: Option<String>,
}

#[derive(Clone, Debug)]
struct Group {
    place: Place,
    entries: Vec<Entry>,
}

impl Group {
    fn name(&self) -> String {
        match &self.place {
            Place::Folder { name, .. } => name.clone(),
            Place::Saved(_) => SAVED.into(),
            Place::Engine(k) => engine_label(*k).into(),
            Place::Broken => "Files that cannot be read".into(),
        }
    }
}

/// What a second press of the same key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ask {
    /// Load over a sound with unsaved changes.
    Load,
    DeleteSound,
    DeleteFolder,
}

#[derive(Clone, Debug, Default)]
pub struct SoundList {
    groups: Vec<Group>,
    at: usize,
    pub(super) asked: Option<Ask>,
    /// The status says how a job over the list ended.
    pub(super) said: bool,
    /// The sound LIFT took from the list, for DROP in another place.
    pub(super) clip: Option<Sound>,
    /// The file or folder whose name is being typed.
    pub(super) renaming: Option<PathBuf>,
}

fn ours(sound: Sound) -> Entry {
    Entry { label: sound.name.clone(), sound: Some(sound), file: None, trouble: None }
}

/// The word for what this mode's keys hold.
pub(super) fn noun(m: &Model) -> &'static str {
    if m.sound_mode == Mode::Drum { "kit" } else { "sound" }
}

/// The sounds made in code; among the kits, hits ring out after their key is let go.
fn starting(m: &Model) -> Vec<Entry> {
    let banks = |a: Bank, b: Bank| -> Vec<Entry> {
        [a, b].iter().flat_map(|b| b.slots()).map(|s| ours(s.sound.clone())).collect()
    };
    if m.sound_mode != Mode::Drum {
        return banks(Bank::synth(), Bank::drum());
    }
    let new = |name: &str, kind| Sound::new(name, kind, reel_core::default_params(kind), HIT_ENV);
    let mut out = vec![ours(new("Empty kit", Kind::Drums))];
    out.extend(KITS.map(|(name, tones)| ours(Sound { tones: tones(), ..new(name, Kind::TwoTone) })));
    out.extend(banks(Bank::drum(), Bank::synth()));
    out
}

/// The sounds in `presets`, and the files there that cannot be read.
fn read(m: &Model, presets: &Presets) -> Result<(Vec<Entry>, Vec<Entry>), String> {
    let (ok, bad) = presets.list().map_err(|e| e.plain())?;
    let folder = super::sampler::folder(m);
    let missing = |s: &Sound| {
        let name = s.sample.as_ref().filter(|_| s.engine.samples())?;
        let there = m.samples.contains_key(name) || folder.as_ref().is_some_and(|f| f.join(name).is_file());
        (!there).then(|| format!("{name} is missing"))
    };
    let good = ok.into_iter().map(|(file, s)| {
        let trouble = missing(&s);
        Entry { file: Some(file), trouble, ..ours(s) }
    });
    let broken = bad.into_iter().map(|b| {
        let label = b.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Entry { label, sound: None, file: None, trouble: Some(b.reason) }
    });
    Ok((good.collect(), broken.collect()))
}

fn by_name(list: &mut [Entry]) {
    list.sort_by_key(|e| e.label.to_lowercase());
}

/// Every place with its sounds, and why the saved ones could not be listed.
fn places(m: &Model) -> (Vec<Group>, Option<String>) {
    let (mut out, mut why) = (Vec::new(), None);
    let (mut good, mut broken) = (Vec::new(), Vec::new());
    if let Some(root) = m.dirs.as_ref().map(|d| d.sounds()) {
        match Library::open(&root).and_then(|l| l.folders()) {
            Ok(folders) => {
                for f in folders {
                    let entries = match Presets::at(&f.dir).map_err(|e| e.plain()).and_then(|p| read(m, &p)) {
                        Ok((mut good, bad)) => {
                            by_name(&mut good);
                            good.into_iter().chain(bad).collect()
                        }
                        Err(e) => {
                            vec![Entry { label: "Not listed".into(), sound: None, file: None, trouble: Some(e) }]
                        }
                    };
                    out.push(Group { place: Place::Folder { name: f.name, dir: f.dir }, entries });
                }
            }
            Err(e) => why = Some(e.plain()),
        }
        match Presets::open(&root).map_err(|e| e.plain()).and_then(|p| read(m, &p)) {
            Ok(l) => (good, broken) = l,
            Err(e) => why = Some(e),
        }
        out.push(Group { place: Place::Saved(root), entries: good.clone() });
    }
    out.extend(engines(m, starting(m).into_iter().chain(good).collect()));
    if !broken.is_empty() {
        out.push(Group { place: Place::Broken, entries: broken });
    }
    (out, why)
}

fn engines(m: &Model, all: Vec<Entry>) -> Vec<Group> {
    let first: &[Kind] = if m.sound_mode == Mode::Drum { &[Kind::Drums, Kind::TwoTone] } else { &[] };
    let rest = Kind::ALL.into_iter().filter(|k| !first.contains(k));
    let mut out: Vec<Group> =
        first.iter().copied().chain(rest).map(|k| Group { place: Place::Engine(k), entries: Vec::new() }).collect();
    for entry in all {
        let Some(engine) = entry.sound.as_ref().map(|s| s.engine) else { continue };
        if let Some(g) = out.iter_mut().find(|g| g.place == Place::Engine(engine)) {
            g.entries.push(entry);
        }
    }
    out.retain(|g| !g.entries.is_empty());
    out
}

pub(super) fn open(m: &mut Model, slot: usize) {
    let (groups, why) = places(m);
    let n = groups.iter().find(|g| g.place == Place::Broken).map_or(0, |g| g.entries.len());
    let s = m.bank().slot(slot);
    let engine = Place::Engine(s.sound.engine);
    let home = s.file.as_deref().and_then(Path::parent);
    let in_folder = |g: &Group| matches!(&g.place, Place::Folder { dir, .. } if Some(dir.as_path()) == home);
    let at = groups
        .iter()
        .position(in_folder)
        .or_else(|| groups.iter().position(|g| g.place == engine))
        .or_else(|| groups.iter().position(|g| matches!(g.place, Place::Engine(_))))
        .unwrap_or(0);
    m.sound_list = SoundList { groups, at, clip: m.sound_list.clip.take(), ..SoundList::default() };
    m.help = false;
    m.list_touched = false;
    let what = if m.sound_mode == Mode::Drum { Chooser::Kit { slot } } else { Chooser::Sound { slot } };
    m.overlay = Some(Overlay::Choose { what, sel: ABOVE });
    highlight(m, slot);
    let (a, b, noun) = (Hue::Blue.name(), Hue::Green.name(), noun(m));
    m.status = match (why, n) {
        (Some(why), _) => format!("The saved {noun}s cannot be listed: {why}"),
        (None, 0) => {
            format!("Turn {a} for the engine or folder and {b} for the {noun}, then press key {} to load it", slot + 1)
        }
        (None, 1) => "One saved file cannot be read: it is listed after the last engine".into(),
        (None, n) => format!("{n} saved files cannot be read: they are listed after the last engine"),
    };
}

/// Opens the list on the user's first folder, or on the saved sounds.
pub(super) fn open_folders(m: &mut Model, slot: usize) {
    open(m, slot);
    if matches!(m.sound_list.groups.first(), Some(g) if !matches!(g.place, Place::Engine(_))) {
        m.sound_list.at = 0;
        highlight(m, slot);
        m.status = format!("Folders: {} turns through them", Hue::Blue.name());
    }
}

/// Reads the folders again, and stays on the place and the sound highlighted, or goes to the
/// folder `dir` and the sound in `file`.
pub(super) fn refresh(m: &mut Model, dir: Option<&Path>, file: Option<&Path>) {
    let was = m.sound_list.groups.get(m.sound_list.at).map(|g| g.place.clone());
    let sel = super::lists::selected(m).unwrap_or(ABOVE);
    let (groups, why) = places(m);
    let wanted = |g: &Group| match (&g.place, dir) {
        (Place::Folder { dir: d, .. } | Place::Saved(d), Some(dir)) => d == dir,
        (p, None) => Some(p) == was.as_ref(),
        _ => false,
    };
    let saved = |g: &Group| matches!(g.place, Place::Saved(_));
    let at = groups.iter().position(wanted).or_else(|| groups.iter().position(saved)).unwrap_or(0);
    m.sound_list.groups = groups;
    m.sound_list.at = at;
    let entries = entries(m);
    let named = file.and_then(|f| entries.iter().position(|e| e.file.as_deref() == Some(f)));
    let to = named.map_or(sel, |i| i + ABOVE).min((ABOVE + entries.len()).saturating_sub(1)).max(ABOVE);
    set(m, to);
    if let Some(why) = why {
        m.status = format!("The saved {}s cannot be listed: {why}", noun(m));
    }
}

/// Puts the highlight on the sound the key holds, or else on the first.
fn highlight(m: &mut Model, slot: usize) {
    let sel = current(m, slot).unwrap_or(0) + ABOVE;
    set(m, sel);
}

/// The row of the place shown that the key's sound came from.
fn current(m: &Model, slot: usize) -> Option<usize> {
    let s = m.bank().slot(slot);
    let list = entries(m);
    let listed = |f: &PathBuf| m.sound_list.groups.iter().flat_map(|g| &g.entries).any(|e| e.file.as_ref() == Some(f));
    if let Some(f) = s.file.as_ref().filter(|f| listed(f)) {
        return list.iter().position(|e| e.file.as_ref() == Some(f));
    }
    let engine = matches!(place(m), Some(Place::Engine(k)) if *k == s.sound.engine);
    list.iter().position(|e| engine && e.label == s.sound.name)
}

fn set(m: &mut Model, to: usize) {
    if let Some(Overlay::Choose { sel, .. }) = m.overlay.as_mut() {
        *sel = to;
    }
    m.sound_list.asked = None;
    m.sound_list.said = false;
}

pub(super) fn place(m: &Model) -> Option<&Place> {
    m.sound_list.groups.get(m.sound_list.at).map(|g| &g.place)
}

fn entries(m: &Model) -> &[Entry] {
    m.sound_list.groups.get(m.sound_list.at).map_or(&[], |g| &g.entries)
}

/// The name of the place shown.
pub(super) fn place_name(m: &Model) -> String {
    m.sound_list.groups.get(m.sound_list.at).map(Group::name).unwrap_or_default()
}

/// The sound or file highlighted, unless the place is empty.
pub(super) fn picked(m: &Model) -> Option<&Entry> {
    entries(m).get(super::lists::selected(m)?.checked_sub(ABOVE)?)
}

pub(super) fn short(s: &str, most: usize) -> String {
    if s.chars().count() <= most {
        return s.into();
    }
    let cut: String = s.chars().take(most.saturating_sub(2)).collect();
    format!("{}..", cut.trim_end())
}

pub(super) fn rows(m: &Model, slot: usize) -> (String, Vec<ListRow>) {
    let Some(g) = m.sound_list.groups.get(m.sound_list.at) else {
        return (format!("Key {}", slot + 1), Vec::new());
    };
    let noun = noun(m);
    let name = short(&g.name(), 26);
    let title = format!("Key {}: {name}", slot + 1);
    let of = format!("{} of {}", m.sound_list.at + 1, m.sound_list.groups.len());
    let (label, place) = match g.place {
        Place::Folder { .. } | Place::Saved(_) => ("Folder", format!("{} ({of})", short(&g.name(), 18))),
        _ => ("Engine", format!("{name} ({of})")),
    };
    let first = ListRow { label: label.into(), detail: place, value: true, ..ListRow::default() };
    let what = match (&g.place, g.entries.is_empty()) {
        (Place::Broken, _) => "Not loaded, and left as they are",
        (Place::Saved(_), true) => "Nothing saved yet: hold a sound key for two seconds",
        (_, true) => "Empty: copy a sound from another place, then put it here",
        _ if noun == "kit" => "Kits",
        _ => "Sounds",
    };
    let now = current(m, slot);
    let list = g.entries.iter().enumerate().map(|(i, k)| ListRow {
        label: k.label.clone(),
        detail: k.trouble.clone().unwrap_or_default(),
        mark: now == Some(i),
        choice: k.sound.is_some(),
        dim: k.trouble.is_some(),
        ..ListRow::default()
    });
    let heading = ListRow { spare: matches!(what, "Kits" | "Sounds"), ..ListRow::heading(what) };
    (title, [first, heading].into_iter().chain(list).collect())
}

/// The key the list is open for, if it is open.
pub(super) fn slot(m: &Model) -> Option<usize> {
    match m.overlay {
        Some(Overlay::Choose { what: Chooser::Kit { slot } | Chooser::Sound { slot }, .. }) => Some(slot),
        _ => None,
    }
}

/// Moves `d` places along: the turn stops at the ends, a tap goes round.
fn step(m: &mut Model, d: i32, round: bool) {
    let Some(slot) = slot(m) else { return };
    let n = (m.sound_list.groups.len() as i32).max(1);
    let to = m.sound_list.at as i32 + d;
    m.sound_list.at = if round { to.rem_euclid(n) } else { to.clamp(0, n - 1) } as usize;
    highlight(m, slot);
    m.status = match place(m) {
        None => return,
        Some(Place::Broken) => "These saved files cannot be read: each says why, and none is changed".into(),
        Some(_) => format!("{}: {} to choose from", place_name(m), entries(m).len()),
    };
}

/// A list action on the list of sounds: true when it was open and took it.
pub(super) fn action(m: &mut Model, action: RowAction) -> bool {
    if slot(m).is_none() {
        return false;
    }
    let n = entries(m).len();
    let sel = super::lists::selected(m).unwrap_or(ABOVE);
    match action {
        RowAction::Move(d) => {
            let last = (ABOVE + n.max(1)) as i64 - 1;
            let to = (sel as i64 + d as i64).clamp(ABOVE as i64, last) as usize;
            if to != sel {
                set(m, to);
            }
            m.list_touched = true;
        }
        RowAction::Change(d) => step(m, d, false),
        RowAction::Tap(0) => step(m, 1, true),
        RowAction::Tap(i) if i == sel && m.list_touched => confirm(m),
        RowAction::Tap(i) if i >= ABOVE && i < ABOVE + n => {
            set(m, i);
            m.list_touched = true;
            m.status = format!("{}: tap again to load it", entries(m)[i - ABOVE].label);
        }
        RowAction::Tap(_) => {}
        RowAction::Activate => confirm(m),
    }
    true
}

/// An encoder turned over the list: true when it was open.
pub(super) fn turn(m: &mut Model, i: usize, steps: i32) -> bool {
    if slot(m).is_none() {
        return false;
    }
    match i {
        0 => step(m, steps, false),
        1 => {
            action(m, RowAction::Move(steps));
        }
        _ => {
            let (a, b) = (Hue::Blue.name(), Hue::Green.name());
            m.status = format!("The {a} encoder picks the engine or folder, the {b} one the {}", noun(m));
        }
    }
    true
}

/// Loads the sound highlighted, after a second press where the key's sound would be lost.
pub(super) fn confirm(m: &mut Model) {
    let Some(slot) = slot(m) else { return };
    let Some(entry) = picked(m).cloned() else {
        m.status = format!("{} holds nothing to load", place_name(m));
        return;
    };
    let Some(listed) = entry.sound else {
        m.status = format!("{} cannot be read: nothing was loaded, and the file is as it was", short(&entry.label, 40));
        m.sound_list.said = true;
        return;
    };
    let sound = match super::folders::now(&entry.file, listed) {
        Ok(s) => s,
        Err(e) => return super::folders::failed(m, &format!("{} is not loaded", short(&entry.label, 24)), e),
    };
    let key = slot + 1;
    if m.bank().slot(slot).changed() && m.sound_list.asked != Some(Ask::Load) {
        m.sound_list.asked = Some(Ask::Load);
        m.list_touched = true;
        m.status = format!("Key {key} has changes that are not saved: press {key} again to load over them");
        return;
    }
    let recording = sound.sample.clone().filter(|_| sound.engine.samples());
    m.overlay = None;
    let _ = m.bank_mut().load(slot, sound, entry.file);
    m.bank_mut().select(slot);
    m.slice = 0;
    m.zoom = None;
    m.status = format!("Loaded {} into key {key}", entry.label);
    m.send_sound();
    if let Some((name, _)) = m.unreadable.clone().filter(|(n, _)| recording.as_ref() == Some(n)) {
        m.status = format!("Loaded {} into key {key}; its recording {name} cannot be read", entry.label);
    }
    m.changed();
}
