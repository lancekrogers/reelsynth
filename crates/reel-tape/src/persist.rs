use crate::error::TapeError;
use crate::history::History;
use crate::manifest::Manifest;
use crate::pass::{PassFile, pass_files};
use crate::store::{ChunkId, ChunkStore, DiskStore, atomic_write};
use crate::tape::Tape;
use crate::track::Take;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MANIFEST_FILE: &str = "tape.manifest";
pub const BAD_SUFFIX: &str = ".bad";
pub const CHUNKS_DIR: &str = "chunks";

/// What loading a tape folder found besides the tape itself.
#[derive(Debug, Default)]
pub struct LoadReport {
    /// Problems in words, such as a damaged manifest that was moved aside.
    pub problems: Vec<String>,
    /// Chunks the manifest names that are not on disk; they play as silence.
    pub missing: Vec<ChunkId>,
    /// Chunk files the manifest does not name, kept for recovery.
    pub orphans: Vec<ChunkId>,
    /// Chunk files whose writing never finished.
    pub leftovers: Vec<PathBuf>,
    /// Recordings that were still being made when the app stopped; `Tape::recover` keeps them.
    pub passes: Vec<PathBuf>,
}

impl Tape {
    /// Makes a new, empty tape in `folder` and saves its manifest.
    pub fn create(folder: &Path, name: &str) -> Result<Tape, TapeError> {
        if folder.join(MANIFEST_FILE).exists() {
            return Err(TapeError::io(
                format!("creating a tape in {}", folder.display()),
                io::Error::new(io::ErrorKind::AlreadyExists, "a tape is already there"),
            ));
        }
        let store = open_store(folder)?;
        let mut tape = Tape::with_store(Tape::default().capacity, Arc::new(store));
        tape.folder = Some(folder.to_path_buf());
        tape.name = name.to_string();
        tape.save()?;
        Ok(tape)
    }

    /// Loads the tape in `folder`: the manifest now, audio when it is played. A damaged
    /// manifest is renamed with `.bad` and an empty tape is returned with the problem reported.
    pub fn open(folder: &Path) -> Result<(Tape, LoadReport), TapeError> {
        let store = Arc::new(open_store(folder)?);
        let mut report = LoadReport::default();
        let path = folder.join(MANIFEST_FILE);
        let parsed = match fs::read_to_string(&path) {
            Ok(text) => {
                Manifest::parse(&text).map_err(|(line, reason)| TapeError::Corrupt { path: path.clone(), line, reason })
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                report.problems.push(format!("{} is missing; the tape starts empty", path.display()));
                Err(TapeError::NoSuchTape(String::new()))
            }
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                Err(TapeError::Corrupt { path: path.clone(), line: 0, reason: "not text".into() })
            }
            Err(e) => return Err(TapeError::io(format!("reading {}", path.display()), e)),
        };
        let mut tape = Tape::with_store(Tape::default().capacity, store.clone());
        tape.folder = Some(folder.to_path_buf());
        tape.name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match parsed {
            Ok(m) => tape.apply(m),
            Err(e @ TapeError::Corrupt { .. }) => {
                let bad = (0..)
                    .map(|k| match k {
                        0 => folder.join(format!("{MANIFEST_FILE}{BAD_SUFFIX}")),
                        k => folder.join(format!("{MANIFEST_FILE}{BAD_SUFFIX}.{k}")),
                    })
                    .find(|p| !p.exists())
                    .unwrap_or_else(|| folder.join(format!("{MANIFEST_FILE}{BAD_SUFFIX}")));
                fs::rename(&path, &bad).map_err(|e| TapeError::io(format!("moving {} aside", path.display()), e))?;
                report.problems.push(format!("{e}; moved to {} and the tape starts empty", bad.display()));
            }
            Err(_) => {}
        }
        let referenced: HashSet<ChunkId> = tape.to_manifest().chunks().into_iter().collect();
        if let Some(max) = referenced.iter().max() {
            store.reserve(*max);
        }
        let present: HashSet<ChunkId> =
            store.ids().map_err(|e| TapeError::io("listing chunks", e))?.into_iter().collect();
        report.missing = sorted(referenced.difference(&present));
        report.orphans = sorted(present.difference(&referenced));
        report.leftovers = store.leftovers().map_err(|e| TapeError::io("listing chunks", e))?;
        report.passes = pass_files(folder).map_err(|e| TapeError::io("listing recordings", e))?;
        Ok((tape, report))
    }

    /// Writes the manifest atomically, then deletes chunks nothing refers to any more.
    pub fn save(&mut self) -> Result<(), TapeError> {
        let folder = self.folder.clone().ok_or(TapeError::NotOnDisk)?;
        let path = folder.join(MANIFEST_FILE);
        atomic_write(&path, self.to_manifest().to_text().as_bytes())
            .map_err(|e| TapeError::io(format!("saving {}", path.display()), e))?;
        let doomed = std::mem::take(&mut self.doomed);
        for id in doomed {
            if let Err(e) = self.store.remove(id) {
                self.fault(Some(id), e.to_string());
                self.doomed.push(id);
            }
        }
        Ok(())
    }

    /// Puts a recording that a crash interrupted onto its track (summed with what is there, as
    /// recording does), saves, and deletes the pass file. Returns the track and range, or None
    /// if nothing had been written.
    pub fn recover(&mut self, path: &Path) -> Result<Option<(usize, i64, i64)>, TapeError> {
        let what = || format!("recovering {}", path.display());
        let mut pass = PassFile::open(path).map_err(|e| TapeError::io(what(), e))?;
        if pass.is_empty() {
            pass.remove().map_err(|e| TapeError::io(what(), e))?;
            return Ok(None);
        }
        let (track, (start, end)) = (pass.track(), pass.range());
        let end = end.min(self.capacity);
        let Some(old) = self.tracks.get(track).cloned() else {
            return Err(TapeError::io(what(), io::Error::new(io::ErrorKind::InvalidData, "no such track")));
        };
        if start >= end {
            pass.remove().map_err(|e| TapeError::io(what(), e))?;
            return Ok(None);
        }
        let named = |id: ChunkId| self.to_manifest().chunks().contains(&id);
        let whole = |id: ChunkId| self.store.frames(id).is_ok_and(|n| n == (pass.range().1 - start) as u64);
        let chunk = match pass.stored() {
            Some(id) if named(id) => {
                pass.remove().map_err(|e| TapeError::io(what(), e))?;
                return Ok(None);
            }
            Some(id) if whole(id) => id,
            _ => {
                let (chunk, unread) = pass.commit(&*self.store, &old).map_err(|e| TapeError::io(what(), e))?;
                for (id, e) in unread {
                    self.fault(Some(id), e.to_string());
                }
                chunk
            }
        };
        let before = self.tracks.clone();
        let tr = &mut self.tracks[track];
        tr.cut_range(start, end);
        tr.insert(Take { start, len: end - start, chunk, offset: 0 });
        self.changed(format!("recover track {}", track + 1), before, Vec::new());
        self.save()?;
        pass.remove().map_err(|e| TapeError::io(what(), e))?;
        Ok(Some((track, start, end)))
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// After the recordings a crash left have been recovered: deletes chunk files nothing on
    /// the tape refers to (its tracks, the lift buffer, undo and redo) and unfinished chunk
    /// writes. Does nothing when the manifest did not load cleanly or a recording is still
    /// waiting to be recovered. Returns how many files went and their bytes.
    pub fn remove_unused(&self, report: &LoadReport) -> Result<(usize, u64), TapeError> {
        let Some(folder) = self.folder.clone() else { return Ok((0, 0)) };
        let listing = |e| TapeError::io("listing chunks", e);
        if !report.problems.is_empty() || !pass_files(&folder).map_err(listing)?.is_empty() || damaged(&folder) {
            return Ok((0, 0));
        }
        let referenced: HashSet<ChunkId> = self.to_manifest().chunks().into_iter().collect();
        let disk = open_store(&folder)?;
        let (mut n, mut bytes) = (0, 0);
        for id in self.store.ids().map_err(listing)?.into_iter().filter(|id| !referenced.contains(id)) {
            let len = fs::metadata(disk.path(id)).map(|m| m.len()).unwrap_or(0);
            match self.store.remove(id) {
                Ok(()) => (n, bytes) = (n + 1, bytes + len),
                Err(e) => self.fault(Some(id), e.to_string()),
            }
        }
        for p in disk.leftovers().map_err(listing)? {
            let len = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            match fs::remove_file(&p) {
                Ok(()) => (n, bytes) = (n + 1, bytes + len),
                Err(e) => self.fault(None, format!("removing {}: {e}", p.display())),
            }
        }
        Ok((n, bytes))
    }

    /// Whether a damaged manifest was ever put aside in `folder`.
    pub fn damaged_manifest(&self) -> bool {
        self.folder.as_deref().is_some_and(damaged)
    }

    pub fn to_manifest(&self) -> Manifest {
        Manifest {
            name: self.name.clone(),
            capacity: self.capacity,
            style: self.style,
            interp: self.interp,
            head: self.head,
            tracks: self.tracks.clone(),
            lifted: self.clipboard.clone(),
            undo: self.history.undo.clone(),
            redo: self.history.redo.clone(),
        }
    }

    fn apply(&mut self, m: Manifest) {
        self.name = m.name;
        self.capacity = m.capacity;
        self.style = m.style;
        self.interp = m.interp;
        self.head = m.head;
        self.tracks = m.tracks;
        self.clipboard = m.lifted;
        self.history = History { undo: m.undo, redo: m.redo, ..History::default() };
    }
}

fn open_store(folder: &Path) -> Result<DiskStore, TapeError> {
    let dir = folder.join(CHUNKS_DIR);
    DiskStore::open(&dir).map_err(|e| TapeError::io(format!("opening {}", dir.display()), e))
}

fn sorted<'a>(it: impl Iterator<Item = &'a ChunkId>) -> Vec<ChunkId> {
    let mut v: Vec<ChunkId> = it.copied().collect();
    v.sort();
    v
}

/// Tape folders under one root, `tape-1` to `tape-8`.
pub struct Tapes {
    root: PathBuf,
}

pub const MAX_TAPES: usize = 8;
const NAME_LIMIT: usize = 40;

/// A tape as the browser lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct TapeInfo {
    pub id: String,
    pub name: String,
    /// Frames up to the end of the last take on any track.
    pub used: i64,
    pub style: &'static str,
    pub damaged: bool,
}

/// Trims a tape name to one line of at most 40 characters.
pub fn clean_name(name: &str) -> Result<String, TapeError> {
    let s: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let s = s.trim();
    if s.is_empty() {
        return Err(TapeError::BadName("is empty".into()));
    }
    Ok(s.chars().take(NAME_LIMIT).collect())
}

impl Tapes {
    pub fn open(root: &Path) -> Result<Tapes, TapeError> {
        fs::create_dir_all(root).map_err(|e| TapeError::io(format!("creating {}", root.display()), e))?;
        Ok(Tapes { root: root.to_path_buf() })
    }

    fn folder(&self, id: &str) -> Result<PathBuf, TapeError> {
        let slot: usize = id.strip_prefix("tape-").and_then(|n| n.parse().ok()).unwrap_or(0);
        let folder = self.root.join(format!("tape-{slot}"));
        if !(1..=MAX_TAPES).contains(&slot) || id != format!("tape-{slot}") || !folder.is_dir() {
            return Err(TapeError::NoSuchTape(id.to_string()));
        }
        Ok(folder)
    }

    /// Tapes in slot order.
    pub fn list(&self) -> Result<Vec<TapeInfo>, TapeError> {
        let mut v = Vec::new();
        for slot in 1..=MAX_TAPES {
            let id = format!("tape-{slot}");
            let Ok(folder) = self.folder(&id) else { continue };
            let text = fs::read_to_string(folder.join(MANIFEST_FILE)).unwrap_or_default();
            v.push(match Manifest::parse(&text) {
                Ok(m) => TapeInfo {
                    id,
                    used: m.tracks.iter().filter_map(|t| t.takes.last()).map(|t| t.end()).max().unwrap_or(0),
                    name: m.name,
                    style: m.style.name,
                    damaged: false,
                },
                Err(_) => TapeInfo { name: id.clone(), id, used: 0, style: "", damaged: true },
            });
        }
        Ok(v)
    }

    /// A new empty tape in the first free slot, named `name` or "tape N".
    pub fn create(&self, name: Option<&str>) -> Result<(String, Tape), TapeError> {
        let slot = (1..=MAX_TAPES)
            .find(|s| !self.root.join(format!("tape-{s}")).exists())
            .ok_or(TapeError::AllSlotsUsed(MAX_TAPES))?;
        let name = match name {
            Some(n) => clean_name(n)?,
            None => format!("tape {slot}"),
        };
        let id = format!("tape-{slot}");
        let tape = Tape::create(&self.root.join(&id), &name)?;
        Ok((id, tape))
    }

    pub fn load(&self, id: &str) -> Result<(Tape, LoadReport), TapeError> {
        Tape::open(&self.folder(id)?)
    }

    /// Renames a tape that is not loaded; a loaded tape is renamed by setting its name and saving.
    pub fn rename(&self, id: &str, name: &str) -> Result<(), TapeError> {
        let name = clean_name(name)?;
        let (mut tape, _) = Tape::open(&self.folder(id)?)?;
        tape.name = name;
        tape.save()
    }

    /// Deletes the tape's folder and all its audio. The caller has asked the user first.
    pub fn erase(&self, id: &str) -> Result<(), TapeError> {
        let folder = self.folder(id)?;
        fs::remove_dir_all(&folder).map_err(|e| TapeError::io(format!("erasing {}", folder.display()), e))
    }
}

/// A manifest put aside as damaged may name audio the current one does not: while one is in the
/// folder nothing is cleared.
fn damaged(folder: &Path) -> bool {
    fs::read_dir(folder).is_ok_and(|rd| {
        rd.flatten().any(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.starts_with(MANIFEST_FILE) && n.contains(BAD_SUFFIX)
        })
    })
}
