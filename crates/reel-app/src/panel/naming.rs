use super::model::Model;
use super::types::Mode;
use reel_core::{NAME_LIMIT, Presets, Stamp};

/// Typed to switch the on-screen keys between capitals and small letters.
pub const CAPS: char = '\u{f}';
pub const BACKSPACE: char = '\u{8}';
pub const DONE: char = '\n';
pub const CANCEL: char = '\u{1b}';

/// What a name being typed is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameTarget {
    Tape,
    /// A sound slot of synth or drum mode; the sound is saved under the name.
    Sound {
        mode: Mode,
        slot: usize,
    },
    /// A folder for sounds about to be made.
    NewFolder,
    /// The user's folder the list of sounds shows.
    Folder,
    /// The saved sound highlighted in the list.
    SoundFile,
    /// The name of the file an export writes.
    Export,
    /// A new name for the file the last export wrote.
    RenameExport,
}

/// A name being typed, on the computer keyboard or the on-screen keys.
#[derive(Clone, Debug, PartialEq)]
pub struct Naming {
    pub target: NameTarget,
    pub buf: String,
    pub caps: bool,
}

impl Naming {
    /// What the name is for, as the keyboard sheet's title says it.
    pub fn title(&self) -> String {
        match self.target {
            NameTarget::Tape => "Name this tape".into(),
            NameTarget::Sound { mode, slot } => format!("Name and save {} sound {}", mode.name(), slot + 1),
            NameTarget::NewFolder => "Name the new folder".into(),
            NameTarget::Folder => "Rename this folder".into(),
            NameTarget::SoundFile => "Rename this saved sound".into(),
            NameTarget::Export => "Name the exported file".into(),
            NameTarget::RenameExport => "Rename the exported file".into(),
        }
    }
}

pub fn start(m: &mut Model, target: NameTarget) {
    let buf = match target {
        NameTarget::Tape => m.tape.tape.name.clone(),
        NameTarget::Sound { mode, slot } => {
            let bank = if mode == Mode::Drum { &m.sounds.drum } else { &m.sounds.synth };
            bank.slot(slot).sound.name.clone()
        }
        NameTarget::NewFolder | NameTarget::Folder | NameTarget::SoundFile => super::folders::old_name(m, target),
        NameTarget::Export => m.export.as_ref().map(|d| d.name.clone()).unwrap_or_default(),
        NameTarget::RenameExport => m
            .last_export
            .first()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
    };
    let caps = buf.is_empty();
    m.help = false;
    m.naming = Some(Naming { target, buf, caps });
    m.status = "Type a name on the keys below, then Done (Cancel keeps the old one)".into();
}

/// A character typed while a name is being edited: a letter, `BACKSPACE`, `DONE`, `CANCEL` or
/// `CAPS`.
pub fn typed(m: &mut Model, c: char) {
    let Some(n) = m.naming.as_mut() else { return };
    match c {
        DONE | '\r' => {
            let n = m.naming.take().unwrap_or_else(|| unreachable!());
            finish(m, n);
        }
        CANCEL => {
            let new = n.target == NameTarget::NewFolder;
            m.naming = None;
            m.status = if new { "No folder was made" } else { "Name unchanged" }.into();
        }
        BACKSPACE => {
            n.buf.pop();
        }
        CAPS => n.caps = !n.caps,
        c if !c.is_control() && n.buf.chars().count() < NAME_LIMIT => {
            n.buf.push(c);
            if c.is_alphabetic() && n.buf.chars().count() == 1 {
                n.caps = false;
            }
        }
        c if !c.is_control() => m.status = format!("A name holds at most {NAME_LIMIT} characters"),
        _ => {}
    }
}

fn finish(m: &mut Model, n: Naming) {
    match n.target {
        NameTarget::Tape => super::browser::finish_name(m, n.buf),
        NameTarget::Sound { mode, slot } => save_named(m, mode, slot, &n.buf),
        t @ (NameTarget::NewFolder | NameTarget::Folder | NameTarget::SoundFile) => super::folders::named(m, t, &n.buf),
        NameTarget::Export => super::export::named(m, n.buf),
        NameTarget::RenameExport => super::export::rename_last(m, n.buf),
    }
}

fn save_named(m: &mut Model, mode: Mode, slot: usize, name: &str) {
    if reel_core::clean_name(name).is_none() {
        m.status = "A name needs at least one letter; the old name is kept".into();
        return;
    }
    let Some(home) = super::folders::home_of(m, mode, slot, name) else {
        m.status = "Cannot save: no folder for sounds is set".into();
        return;
    };
    let bank = if mode == Mode::Drum { &mut m.sounds.drum } else { &mut m.sounds.synth };
    let result = Presets::open(&home).and_then(|p| bank.save(slot, &p, Some(name), Stamp::now_utc()));
    m.status = match result {
        Ok(_) => format!("Saved {} sound {} as {}", mode.name(), slot + 1, bank.slot(slot).sound.name),
        Err(e) => format!("Cannot save: {e}"),
    };
    if mode == m.sound_mode {
        m.send_sound();
    }
    m.changed();
}
