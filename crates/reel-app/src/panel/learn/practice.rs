//! The practice tape lessons run on: a fresh tape, fresh sounds and a fresh mix in a folder
//! of their own. The user's tape, sounds, mix, settings and folders wait in memory untouched
//! and come back when the lesson ends; nothing of theirs is written while it runs.

use std::path::{Path, PathBuf};

use super::super::memories::Memories;
use super::super::model::Model;
use super::super::tape::{self, TapeState};
use super::super::types::Mode;
use crate::dirs::Dirs;
use crate::settings::Settings;
use reel_core::Sounds;
use reel_core::mixer::Mix;
use reel_tape::TapeCmd;
use reel_tape::live::STOPPED;

/// The practice folder's own name; only a folder with this name is ever cleared.
pub const FOLDER: &str = "reelsynth-practice";

pub struct Stash {
    root: PathBuf,
    dirs: Option<Dirs>,
    tape: TapeState,
    sounds: Sounds,
    mix: Mix,
    memories: Memories,
    settings: Settings,
    mode: Mode,
    sound_mode: Mode,
    pages: [usize; 4],
    octave: i32,
    last_export: Vec<PathBuf>,
}

/// A practice folder of its own under `parent`, or under the system's temp folder.
pub fn root(parent: Option<&Path>) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let parent = parent.map_or_else(std::env::temp_dir, Path::to_path_buf);
    parent.join(format!("{FOLDER}-{}-{n}", std::process::id()))
}

fn clear(root: &Path) {
    let named = root.file_name().is_some_and(|n| n.to_string_lossy().starts_with(FOLDER));
    if named && root.is_dir() {
        let _ = std::fs::remove_dir_all(root);
    }
}

fn halt(m: &mut Model) {
    if m.mixdown.recording {
        super::super::mixdown::run(m, super::super::mixdown::Item::Stop);
    }
    tape::send(m, TapeCmd::Stop);
    m.tape.live.state = STOPPED;
    m.tape.live.armed = None;
    m.tape.live.recording = None;
    m.overlay = None;
    m.help = false;
}

/// Puts the user's work aside and opens a fresh practice tape starting on `start`.
pub fn open(m: &mut Model, start: Mode) -> Result<Box<Stash>, String> {
    if m.tape.live.recording.is_some() || m.tape.writing() || m.mixdown.recording {
        return Err("stop recording first".into());
    }
    m.save_now();
    halt(m);
    m.memories.let_go();
    let root = root(m.learn.practice.as_deref());
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let dirs = Dirs::under(&root);
    let stash = Box::new(Stash {
        root,
        dirs: m.dirs.replace(dirs.clone()),
        tape: std::mem::take(&mut m.tape),
        sounds: std::mem::take(&mut m.sounds),
        mix: std::mem::take(&mut m.mixer.mix),
        memories: std::mem::take(&mut m.memories),
        settings: m.settings.clone(),
        mode: m.mode,
        sound_mode: m.sound_mode,
        pages: m.pages,
        octave: m.octave,
        last_export: std::mem::take(&mut m.last_export),
    });
    for key in ["tape.current", "export.folder", "memory.1", "memory.2"] {
        m.settings.set(key, None);
    }
    m.tape.home = Some(dirs.data.join("tapes"));
    m.tape.level = stash.tape.level.max(1.0);
    m.mode = start;
    m.sound_mode = Mode::Synth;
    m.pages = [0; 4];
    m.octave = 0;
    sync(m);
    Ok(stash)
}

/// Puts the user's work back as it was, and clears the practice folder.
pub fn close(m: &mut Model, s: Box<Stash>) {
    halt(m);
    let s = *s;
    m.dirs = s.dirs;
    m.tape = s.tape;
    m.sounds = s.sounds;
    m.mixer.mix = s.mix;
    m.memories = s.memories;
    m.settings = s.settings;
    m.mode = s.mode;
    m.sound_mode = s.sound_mode;
    m.pages = s.pages;
    m.octave = s.octave;
    m.last_export = s.last_export;
    sync(m);
    clear(&s.root);
}

fn sync(m: &mut Model) {
    if m.audio.is_ok() {
        m.send_sound();
        tape::attach(m);
    }
    super::super::mixer::send(m);
    super::super::mixer::load_names(m);
}
