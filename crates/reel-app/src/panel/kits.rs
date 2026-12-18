//! The kit browser: the drum engines and the kits of each. Blue picks the engine, the second
//! encoder the kit, and the sound key that opened it loads the kit. It only ever loads: no file
//! is written, replaced or removed here.

use super::lists::ListRow;
use super::model::Model;
use super::params::engine_label;
use super::types::{Chooser, Hue, Overlay};
use reel_core::{Bank, Presets, Sound};
use reel_dsp::two_tone::KITS;
use reel_dsp::{Env, Kind};
use std::path::PathBuf;

/// Rows above the kits: the engine, and the heading.
const ABOVE: usize = 2;

/// A kit to load, or a file that cannot be read.
#[derive(Clone, Debug)]
struct Kit {
    label: String,
    sound: Option<Sound>,
    file: Option<PathBuf>,
    /// What is wrong with it, if anything.
    trouble: Option<String>,
}

/// The kits of one engine; no engine holds the files that cannot be read.
#[derive(Clone, Debug)]
struct Group {
    engine: Option<Kind>,
    kits: Vec<Kit>,
}

impl Group {
    fn name(&self) -> &'static str {
        self.engine.map_or("Files that cannot be read", engine_label)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Kits {
    groups: Vec<Group>,
    at: usize,
    /// The key has unsaved changes, and the kit highlighted has been confirmed once.
    asked: bool,
}

fn ours(sound: Sound) -> Kit {
    Kit { label: sound.name.clone(), sound: Some(sound), file: None, trouble: None }
}

/// The kits made in code: hits ring out after their key is let go.
fn starting() -> Vec<Kit> {
    let env = Env { attack: 0.0, decay: 0.1, sustain: 1.0, release: 2.0 };
    let new = |name: &str, kind| Sound::new(name, kind, reel_core::default_params(kind), env);
    let mut out = vec![ours(new("Empty kit", Kind::Drums))];
    out.extend(KITS.map(|(name, tones)| ours(Sound { tones: tones(), ..new(name, Kind::TwoTone) })));
    let banks = [Bank::drum(), Bank::synth()];
    out.extend(banks.iter().flat_map(|b| b.slots()).map(|s| ours(s.sound.clone())));
    out
}

/// The saved sounds, the files that cannot be read, and why the folder could not be listed.
fn saved(m: &Model) -> (Vec<Kit>, Vec<Kit>, Option<String>) {
    let Some(dirs) = &m.dirs else { return Default::default() };
    let (ok, bad) = match Presets::open(&dirs.sounds()).and_then(|p| p.list()) {
        Ok(l) => l,
        Err(e) => return (Vec::new(), Vec::new(), Some(e.to_string())),
    };
    let folder = super::sampler::folder(m);
    let missing = |s: &Sound| {
        let name = s.sample.as_ref().filter(|_| s.engine.samples())?;
        let there = m.samples.contains_key(name) || folder.as_ref().is_some_and(|f| f.join(name).is_file());
        (!there).then(|| format!("{name} is missing"))
    };
    let good = ok.into_iter().map(|(file, s)| {
        let trouble = missing(&s);
        Kit { file: Some(file), trouble, ..ours(s) }
    });
    let broken = bad.into_iter().map(|b| {
        let label = b.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Kit { label, sound: None, file: None, trouble: Some(b.reason) }
    });
    (good.collect(), broken.collect(), None)
}

fn group(all: Vec<Kit>, broken: Vec<Kit>) -> Vec<Group> {
    let order = [Kind::Drums, Kind::TwoTone];
    let rest = Kind::ALL.into_iter().filter(|k| !order.contains(k));
    let mut out: Vec<Group> =
        order.into_iter().chain(rest).map(|k| Group { engine: Some(k), kits: Vec::new() }).collect();
    for kit in all {
        let engine = kit.sound.as_ref().map(|s| s.engine);
        if let Some(g) = out.iter_mut().find(|g| g.engine == engine) {
            g.kits.push(kit);
        }
    }
    out.push(Group { engine: None, kits: broken });
    out.retain(|g| !g.kits.is_empty());
    out
}

pub(super) fn open(m: &mut Model, slot: usize) {
    let (good, broken, why) = saved(m);
    let n = broken.len();
    let groups = group(starting().into_iter().chain(good).collect(), broken);
    let engine = m.bank().slot(slot).sound.engine;
    let at = groups.iter().position(|g| g.engine == Some(engine)).unwrap_or(0);
    m.kits = Kits { groups, at, asked: false };
    m.help = false;
    m.list_touched = false;
    m.overlay = Some(Overlay::Choose { what: Chooser::Kit { slot }, sel: ABOVE });
    highlight(m, slot);
    let (a, b) = (Hue::Blue.name(), Hue::Green.name());
    m.status = match (why, n) {
        (Some(why), _) => format!("The saved kits cannot be listed: {why}"),
        (None, 0) => format!("Turn {a} for the engine and {b} for the kit, then press key {} to load it", slot + 1),
        (None, 1) => "One saved file cannot be read: it is listed after the last engine".into(),
        (None, n) => format!("{n} saved files cannot be read: they are listed after the last engine"),
    };
}

/// Puts the highlight on the kit the key holds, or else on the first.
fn highlight(m: &mut Model, slot: usize) {
    let sel = current(m, slot).unwrap_or(0) + ABOVE;
    set(m, sel);
}

fn current(m: &Model, slot: usize) -> Option<usize> {
    let now = &m.bank().slot(slot).sound;
    let g = m.kits.groups.get(m.kits.at).filter(|g| g.engine == Some(now.engine))?;
    g.kits.iter().position(|k| k.label == now.name)
}

fn set(m: &mut Model, to: usize) {
    if let Some(Overlay::Choose { sel, .. }) = m.overlay.as_mut() {
        *sel = to;
    }
    m.kits.asked = false;
}

pub(super) fn rows(m: &Model, slot: usize) -> (String, Vec<ListRow>) {
    let title = format!("Kit for key {}", slot + 1);
    let Some(g) = m.kits.groups.get(m.kits.at) else { return (title, Vec::new()) };
    let place = format!("{} ({} of {})", g.name(), m.kits.at + 1, m.kits.groups.len());
    let engine = ListRow { label: "Engine".into(), detail: place, value: true, ..ListRow::default() };
    let what = if g.engine.is_some() { "Kits" } else { "Not loaded, and left as they are" };
    let now = current(m, slot);
    let kits = g.kits.iter().enumerate().map(|(i, k)| ListRow {
        label: k.label.clone(),
        detail: k.trouble.clone().unwrap_or_default(),
        mark: now == Some(i),
        choice: k.sound.is_some(),
        dim: k.trouble.is_some(),
        ..ListRow::default()
    });
    (title, [engine, ListRow::heading(what)].into_iter().chain(kits).collect())
}

/// Whether the browser is open, and for which key.
fn slot(m: &Model) -> Option<usize> {
    match m.overlay {
        Some(Overlay::Choose { what: Chooser::Kit { slot }, .. }) => Some(slot),
        _ => None,
    }
}

/// Moves `d` engines along: the turn stops at the ends, a tap goes round.
fn engine(m: &mut Model, d: i32, round: bool) {
    let Some(slot) = slot(m) else { return };
    let n = m.kits.groups.len() as i32;
    let to = m.kits.at as i32 + d;
    m.kits.at = if round { to.rem_euclid(n.max(1)) } else { to.clamp(0, n - 1) } as usize;
    highlight(m, slot);
    let Some(g) = m.kits.groups.get(m.kits.at) else { return };
    m.status = match g.engine {
        Some(_) => format!("{}: {} to choose from", g.name(), g.kits.len()),
        None => "These saved files cannot be read: each says why, and none is changed".into(),
    };
}

/// A list action on the browser: true when it was open and took it.
pub(super) fn action(m: &mut Model, action: super::types::RowAction) -> bool {
    use super::types::RowAction;
    if slot(m).is_none() {
        return false;
    }
    let kits = m.kits.groups.get(m.kits.at).map_or(0, |g| g.kits.len());
    let sel = super::lists::selected(m).unwrap_or(ABOVE);
    match action {
        RowAction::Move(d) => {
            let to = (sel as i64 + d as i64).clamp(ABOVE as i64, (ABOVE + kits) as i64 - 1) as usize;
            if to != sel {
                set(m, to);
            }
            m.list_touched = true;
        }
        RowAction::Change(d) => engine(m, d, false),
        RowAction::Tap(0) => engine(m, 1, true),
        RowAction::Tap(i) if i == sel && m.list_touched => confirm(m),
        RowAction::Tap(i) if i >= ABOVE && i < ABOVE + kits => {
            set(m, i);
            m.list_touched = true;
            let label = &m.kits.groups[m.kits.at].kits[i - ABOVE].label;
            m.status = format!("{label}: tap again to load it");
        }
        RowAction::Tap(_) => {}
        RowAction::Activate => confirm(m),
    }
    true
}

/// An encoder turned over the browser: true when it was open.
pub(super) fn turn(m: &mut Model, i: usize, steps: i32) -> bool {
    if slot(m).is_none() {
        return false;
    }
    match i {
        0 => engine(m, steps, false),
        1 => {
            action(m, super::types::RowAction::Move(steps));
        }
        _ => {
            let (a, b) = (Hue::Blue.name(), Hue::Green.name());
            m.status = format!("The {a} encoder picks the engine, the {b} one the kit");
        }
    }
    true
}

/// Loads the kit highlighted, after a second press where the key's sound would be lost.
pub(super) fn confirm(m: &mut Model) {
    let Some(slot) = slot(m) else { return };
    let sel = super::lists::selected(m).unwrap_or(ABOVE);
    let kit = m.kits.groups.get(m.kits.at).and_then(|g| g.kits.get(sel.wrapping_sub(ABOVE)));
    let Some(kit) = kit.cloned() else { return };
    let Some(sound) = kit.sound else {
        m.status = format!("{} cannot be read: nothing was loaded, and the file is as it was", kit.label);
        return;
    };
    let key = slot + 1;
    if m.bank().slot(slot).changed() && !m.kits.asked {
        m.kits.asked = true;
        m.list_touched = true;
        m.status = format!("Key {key} has changes that are not saved: press {key} again to load over them");
        return;
    }
    let recording = sound.sample.clone().filter(|_| sound.engine.samples());
    m.overlay = None;
    let _ = m.bank_mut().load(slot, sound, kit.file);
    m.bank_mut().select(slot);
    m.slice = 0;
    m.zoom = None;
    m.status = format!("Loaded {} into key {key}", kit.label);
    m.send_sound();
    if let Some((name, _)) = m.unreadable.clone().filter(|(n, _)| recording.as_ref() == Some(n)) {
        m.status = format!("Loaded {} into key {key}; its recording {name} cannot be read", kit.label);
    }
    m.changed();
}

pub(super) fn coach(m: &Model, slot: usize) -> String {
    let key = slot + 1;
    if m.kits.asked {
        return format!("Press {key} again to load over the changes on key {key}, or Close to keep them");
    }
    let (a, b) = (Hue::Blue.name(), Hue::Green.name());
    format!("{a} picks the engine, {b} the kit; key {key} or a second tap loads it; Close shuts it")
}
