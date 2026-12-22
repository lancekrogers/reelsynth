//! The export dialog: choose a folder and a name, then write a mixdown, a mixdown of the whole
//! tape or the four tracks as WAV files. Nothing is written until "Export here" is tapped, and
//! a file already there is never replaced.

use super::lists::ListRow;
use super::model::Model;
use super::types::Overlay;
use reel_dsp::wav::{self, Export as Format};
use std::path::{Path, PathBuf};

/// Subfolders listed at most.
const FOLDERS: usize = 60;

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// A kept mixdown file.
    Mixdown(PathBuf),
    /// The tape mixed down now through the mixer, without the metronome.
    Bounce,
    /// Each track's takes from the start of the tape, raw.
    Tracks,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportDialog {
    pub what: What,
    pub folder: PathBuf,
    pub name: String,
    /// What was written, once it has been, and as what.
    pub done: Vec<PathBuf>,
    pub format: Option<Format>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Info,
    Rename,
    Here,
    /// The system's share sheet, on a tablet.
    Send,
    Name,
    Up,
    Into(PathBuf),
}

fn default_name(m: &Model, what: &What) -> String {
    let tape = m.tape.tape.name.trim();
    let base = if tape.is_empty() { "reelsynth".to_string() } else { tape.to_string() };
    match what {
        What::Mixdown(_) => format!("{base} mixdown {}", m.mixdown.slot + 1),
        What::Bounce => format!("{base} mix"),
        What::Tracks => base,
    }
}

pub fn open(m: &mut Model, what: What) {
    let Some(dirs) = m.dirs.clone() else {
        m.status = "Exporting needs a folder to start from, and there is none".into();
        return;
    };
    let last = m.settings.get("export.folder").map(PathBuf::from).filter(|p| p.is_dir());
    let folder = last.unwrap_or(dirs.exports);
    let name = default_name(m, &what);
    m.export = Some(ExportDialog { what, folder, name, done: Vec::new(), format: None });
    m.help = false;
    m.overlay = Some(Overlay::Export { sel: 1 });
    m.status = "Choose a folder, then tap Export here; nothing is written before that".into();
}

fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir() && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v.truncate(FOLDERS);
    v
}

fn files(d: &ExportDialog) -> Vec<String> {
    match d.what {
        What::Tracks => (1..=reel_tape::TRACKS).map(|t| format!("{} track {t}.wav", d.name)).collect(),
        _ => vec![format!("{}.wav", d.name)],
    }
}

pub fn entries(m: &Model) -> Vec<(Item, ListRow)> {
    let Some(d) = &m.export else { return Vec::new() };
    let row = |label: String, detail: &str| ListRow { label, detail: detail.into(), ..ListRow::default() };
    let tablet = super::tablet::is(m);
    let pretty = |p: &Path| super::tablet::shown(m, p);
    if !d.done.is_empty() {
        let kind = match d.format {
            Some(Format::Float) => "32-bit float WAV",
            _ => "24-bit WAV",
        };
        let mut out = vec![(Item::Info, ListRow::heading(&format!("Exported as {kind}; any player opens it:")))];
        for p in &d.done {
            out.push((Item::Info, ListRow::tall(&pretty(p))));
        }
        if tablet {
            let what = if d.done.len() == 1 { "Send it to another app" } else { "Send them to another app" };
            out.push((Item::Send, row(what.into(), "mail, a music app")));
        }
        if d.done.len() == 1 {
            out.push((Item::Rename, row("Rename it".into(), "type a new name")));
        }
        return out;
    }
    let what = match &d.what {
        What::Mixdown(_) => format!("mixdown {}", m.mixdown.slot + 1),
        What::Bounce => "the whole tape, mixed down".into(),
        What::Tracks => "the four tracks".into(),
    };
    let mut out = vec![(Item::Info, ListRow::tall(&format!("Export {what} to {}", pretty(&d.folder))))];
    let new = if d.folder.is_dir() { "" } else { " (made when you tap)" };
    out.push((Item::Here, row(format!("Export here{new}"), &files(d).join(", "))));
    out.push((Item::Name, row(format!("Name: {}", d.name), "tap to change")));
    let top = m.dirs.as_ref().filter(|_| tablet).is_some_and(|dirs| d.folder == dirs.exports);
    if let Some(parent) = d.folder.parent().filter(|_| !top) {
        out.push((Item::Up, row(format!("Up to {}", pretty(parent)), "")));
    }
    let subs = subfolders(&d.folder);
    if !subs.is_empty() {
        out.push((Item::Info, ListRow::heading("Folders here")));
    }
    for p in subs {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        out.push((Item::Into(p), row(format!("Open {name}"), "")));
    }
    out
}

pub fn run(m: &mut Model, item: Item) {
    let Some(d) = m.export.as_mut() else { return };
    match item {
        Item::Info => {}
        Item::Send => {
            let files = d.done.clone();
            super::tablet::share(m, &files);
        }
        Item::Rename => super::naming::start(m, super::naming::NameTarget::RenameExport),
        Item::Up => {
            if let Some(p) = d.folder.parent() {
                d.folder = p.to_path_buf();
            }
            m.overlay = Some(Overlay::Export { sel: 1 });
            m.status = format!("In {}: tap Export here, or open another folder", folder_name(m));
        }
        Item::Into(p) => {
            d.folder = p;
            m.overlay = Some(Overlay::Export { sel: 1 });
            m.status = format!("In {}: tap Export here, or open another folder", folder_name(m));
        }
        Item::Name => super::naming::start(m, super::naming::NameTarget::Export),
        Item::Here => {
            let d = d.clone();
            m.status = match write(m, &d) {
                Ok((text, format)) => {
                    m.settings.set("export.folder", Some(&d.folder.to_string_lossy()));
                    m.changed();
                    if let Some(e) = m.export.as_mut() {
                        e.done = m.last_export.clone();
                        e.format = Some(format);
                    }
                    m.overlay = Some(Overlay::Export { sel: 0 });
                    text
                }
                Err(e) => format!("Not exported: {e}"),
            };
        }
    }
}

/// A free path for `name` in `folder`: the name itself, or with " (2)", " (3)" and so on.
pub fn free_path(folder: &Path, name: &str) -> PathBuf {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, "wav"));
    let mut p = folder.join(name);
    let mut k = 2;
    while p.exists() {
        p = folder.join(format!("{stem} ({k}).{ext}"));
        k += 1;
    }
    p
}

fn put(path: &Path, frames: &[[f32; 2]], rate: u32, float: bool) -> Result<Format, String> {
    let r = if float { wav::write_export_float(path, frames, rate) } else { wav::write_export(path, frames, rate) };
    r.map_err(|e| format!("writing {}: {e}", path.display()))
}

fn folder_name(m: &Model) -> String {
    let d = m.export.as_ref().map(|d| d.folder.clone()).unwrap_or_default();
    d.file_name().map_or_else(|| d.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// A path as shown: the home folder as ~.
pub fn pretty(p: &Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.components().count() > 1);
    match home.as_deref().and_then(|h| p.strip_prefix(h).ok()) {
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => p.display().to_string(),
    }
}

fn write(m: &mut Model, d: &ExportDialog) -> Result<(String, Format), String> {
    std::fs::create_dir_all(&d.folder).map_err(|e| format!("cannot make {}: {e}", d.folder.display()))?;
    let mut written = Vec::new();
    let how = match &d.what {
        What::Mixdown(src) => {
            let bytes = std::fs::read(src).map_err(|e| format!("reading {}: {e}", src.display()))?;
            let data = wav::read(&bytes)?;
            let p = free_path(&d.folder, &files(d)[0]);
            let how = put(&p, &data.frames, data.rate, false)?;
            written.push(p);
            how
        }
        What::Bounce => {
            let rate = m.host.output_rate().unwrap_or(48_000);
            if reel_core::bounce::tape_end(&m.tape.tape) <= 0 {
                return Err("the tape is empty: record something first".into());
            }
            let frames = reel_core::bounce::mixdown(&m.tape.tape, &m.mixer.mix, m.tempo.bpm, rate);
            let p = free_path(&d.folder, &files(d)[0]);
            let how = put(&p, &frames, rate, false)?;
            written.push(p);
            how
        }
        What::Tracks => {
            let end = reel_core::bounce::tape_end(&m.tape.tape);
            if end <= 0 {
                return Err("the tape is empty: record something first".into());
            }
            for (t, name) in files(d).iter().enumerate() {
                let done = reel_core::bounce::track(&m.tape.tape, t, end).and_then(|frames| {
                    let p = free_path(&d.folder, name);
                    put(&p, &frames, reel_tape::RATE, true).map(|_| p)
                });
                match done {
                    Ok(p) => written.push(p),
                    Err(e) if written.is_empty() => return Err(e),
                    Err(e) => {
                        m.last_export = written.clone();
                        let names: Vec<String> = written.iter().map(|p| pretty(p)).collect();
                        return Err(format!("{e}; written before it: {}", names.join(", ")));
                    }
                }
            }
            Format::Float
        }
    };
    let kind = match how {
        Format::Pcm24 => "24-bit WAV",
        Format::Float => "32-bit float WAV",
    };
    m.last_export = written.clone();
    let text = match written.as_slice() {
        [one] => format!("Exported {} ({kind})", one.file_name().unwrap_or_default().to_string_lossy()),
        many => format!("Exported {} files ({kind})", many.len()),
    };
    Ok((text, how))
}

/// The name typed for the export.
pub fn named(m: &mut Model, name: String) {
    let clean = clean(&name);
    if clean.is_empty() {
        m.status = "A file name needs at least one letter or digit; the old name is kept".into();
        return;
    }
    if let Some(d) = m.export.as_mut() {
        d.name = clean;
        m.overlay = Some(Overlay::Export { sel: 1 });
        m.status = format!("Name: {}; tap Export here", d.name);
    }
}

/// A file name from what was typed: no path separators or characters other systems refuse.
pub fn clean(name: &str) -> String {
    let s = reel_core::plain_name(name);
    let s = match s.len().checked_sub(4) {
        Some(i) if s.is_char_boundary(i) && s[i..].eq_ignore_ascii_case(".wav") => s[..i].trim_end(),
        _ => s.as_str(),
    };
    s.chars().take(80).collect()
}

/// Renames the last single export to `name` in its folder; never over another file.
pub fn rename_last(m: &mut Model, name: String) {
    let Some(old) = m.last_export.first().cloned().filter(|_| m.last_export.len() == 1) else {
        m.status = "Only a single exported file can be renamed here".into();
        return;
    };
    let clean = clean(&name);
    if clean.is_empty() {
        m.status = "A file name needs at least one letter or digit; the old name is kept".into();
        return;
    }
    let folder = old.parent().unwrap_or(Path::new("")).to_path_buf();
    let new = folder.join(format!("{clean}.wav"));
    if new == old {
        m.status = format!("It is already called {clean}.wav");
        return;
    }
    let same_but_case = new.to_string_lossy().to_lowercase() == old.to_string_lossy().to_lowercase();
    if new.exists() && !same_but_case {
        m.status = format!("{} is already there; the export keeps its name", new.display());
        return;
    }
    m.status = match std::fs::rename(&old, &new) {
        Ok(()) => {
            m.last_export = vec![new.clone()];
            if let Some(d) = m.export.as_mut().filter(|d| !d.done.is_empty()) {
                d.done = vec![new.clone()];
                m.overlay = Some(Overlay::Export { sel: 0 });
            }
            format!("Renamed to {}", new.file_name().unwrap_or_default().to_string_lossy())
        }
        Err(e) => format!("Not renamed: {e}"),
    };
}
