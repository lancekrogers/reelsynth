//! What a plain launch reopens: the settings file holds the mode, screens, chosen sounds,
//! octave and devices; the sixteen slots' sounds are sound files in the data folder.

use crate::dirs::Dirs;
use crate::host::Host;
use crate::panel::{Mode, Model, settings_page};
use crate::settings::{Loaded, Settings};
use reel_core::{Bank, Presets, SLOTS};

fn banks(m: &mut Model) -> [(&'static str, &mut Bank); 2] {
    [("synth", &mut m.sounds.synth), ("drum", &mut m.sounds.drum)]
}

/// Writes the settings file and the slots' sounds.
pub fn save(m: &mut Model, dirs: &Dirs) -> Result<(), String> {
    let s = &mut m.settings;
    s.set("session.mode", Some(m.mode.name()));
    s.set("session.sounds", Some(m.sound_mode.name()));
    let pages: Vec<String> = m.pages.iter().map(|p| p.to_string()).collect();
    s.set("session.pages", Some(&pages.join(",")));
    s.set("session.octave", Some(&m.octave.to_string()));
    s.set("session.synth", Some(&m.sounds.synth.selected().to_string()));
    s.set("session.drum", Some(&m.sounds.drum.selected().to_string()));
    crate::panel::sequencer::store(m);
    let presets = Presets::open(&dirs.slots()).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    for (name, bank) in banks(m) {
        for i in 0..SLOTS {
            let slot = bank.slot(i);
            presets
                .write(&dirs.slots().join(format!("{name}-{}.sound", i + 1)), &slot.sound.clamped())
                .map_err(|e| e.to_string())?;
            presets
                .write(&dirs.slots().join(format!("{name}-{}.saved", i + 1)), &slot.saved.clamped())
                .map_err(|e| e.to_string())?;
            let file = slot.file.as_ref().map(|p| p.display().to_string());
            files.push((format!("slots.{name}.{}.file", i + 1), file));
        }
    }
    for (k, v) in files {
        m.settings.set(&k, v.as_deref());
    }
    m.settings.save(&dirs.settings_file())
}

/// A panel as it was left: settings, screens, sounds and devices. Opens the output and MIDI
/// input the settings name.
pub fn open(host: Box<dyn Host>, dirs: Option<Dirs>, now: f64) -> Model {
    open_with(host, dirs, now, &[])
}

/// As `open`, with settings given on the command line put in first; they are kept like any
/// other choice.
pub fn open_with(host: Box<dyn Host>, dirs: Option<Dirs>, now: f64, set: &[(String, String)]) -> Model {
    let mut m = Model::new(host);
    m.now = now;
    let mut notes = Vec::new();
    if let Some(d) = &dirs {
        let (settings, loaded) = Settings::load(&d.settings_file());
        m.settings = settings;
        if crate::panel::tablet::is(&m) {
            crate::panel::tablet::moved_home(&mut m.settings, &d.data);
        }
        if let Loaded::Quarantined { moved, reason } = loaded {
            notes.push(format!("Settings file unreadable ({reason}); kept as {}; using defaults", moved.display()));
        }
    }
    for (k, v) in set {
        if k == "output.device" && m.settings.get(k) != Some(v.as_str()) {
            m.settings.set("output.label", None);
        }
        m.settings.set(k, Some(v));
    }
    if let Some(d) = &dirs {
        restore(&mut m, d);
    }
    m.dirs = dirs;
    crate::panel::learn::first_launch(&mut m);
    notes.extend(crate::panel::tape::open(&mut m));
    crate::panel::mixer::load_names(&mut m);
    notes.extend(crate::panel::mixdown::restore(&mut m));
    settings_page::apply_output(&mut m);
    settings_page::apply_midi(&mut m);
    notes.extend(crate::panel::tempo::reopened(&mut m));
    if let Some(Err(e)) = &m.midi {
        notes.push(format!("MIDI: {e}"));
    }
    m.status = match (&m.audio, notes.is_empty()) {
        (_, false) => notes.join("; "),
        (Ok(info), true) => match crate::panel::outs::opened(&m, Default::default()) {
            Some(what) => format!("Sound output: {}; {what}", info.device),
            None => format!("Sound output: {}", info.device),
        },
        (Err(e), true) => format!("No sound: {e}"),
    };
    m
}

fn restore(m: &mut Model, d: &Dirs) {
    let s = m.settings.clone();
    m.tempo = crate::panel::tempo::Tempo::from_settings(&s);
    m.mixer.mix = crate::panel::mixer::from_settings(&s);
    m.memories = crate::panel::memories::Memories::from_settings(&s);
    crate::panel::sequencer::restore(m);
    if let Some(mode) = s.get("session.mode").and_then(Mode::from_name) {
        m.mode = mode;
    }
    if let Some(mode) = s.get("session.sounds").and_then(Mode::from_name).filter(|m| m.has_sounds()) {
        m.sound_mode = mode;
    }
    if let Some(p) = s.get("session.pages") {
        for (i, v) in p.split(',').take(4).enumerate() {
            m.pages[i] = v.parse::<usize>().unwrap_or(0).min(3);
        }
    }
    if let Some(o) = s.number("session.octave") {
        m.octave = (o as i32).clamp(*crate::panel::OCTAVES.start(), *crate::panel::OCTAVES.end());
    }
    let presets = Presets::open(&d.slots()).ok();
    for (name, bank) in banks(m) {
        for i in 0..SLOTS {
            let load = |ext: &str| {
                presets.as_ref().and_then(|p| p.load(&d.slots().join(format!("{name}-{}.{ext}", i + 1))).ok())
            };
            let file = s.get(&format!("slots.{name}.{}.file", i + 1)).map(std::path::PathBuf::from);
            if let Some(saved) = load("saved") {
                let _ = bank.load(i, saved, file);
            }
            if let Some(sound) = load("sound") {
                let was = bank.selected();
                bank.select(i);
                bank.edit(|x| *x = sound);
                bank.select(was);
            }
        }
        if let Some(sel) = s.number(&format!("session.{name}")) {
            bank.select((sel as usize).min(SLOTS - 1));
        }
    }
}
