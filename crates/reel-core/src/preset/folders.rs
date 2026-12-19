//! The user's own folders of sounds: plain folders inside the one saved sounds go to. Nothing
//! here replaces a file or removes a folder that holds anything.

use super::{EXTENSION, PresetError, Presets, file_stem, io_err};
use crate::sound::{NAME_LIMIT, Sound, clean_name};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Names some systems keep for devices, which cannot be folders there.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// A folder the user made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    pub dir: PathBuf,
}

/// The folder of saved sounds with the user's folders in it.
pub struct Library {
    root: PathBuf,
}

/// What was typed as one plain file name: no characters that a file system refuses, spaces
/// single, no dot in front. May be empty.
pub fn plain_name(typed: &str) -> String {
    let s: String = typed.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").trim_start_matches('.').trim_start().to_string()
}

fn folder_name(typed: &str) -> Result<String, PresetError> {
    let short: String = plain_name(typed).chars().take(NAME_LIMIT).collect();
    let name = short.trim_end_matches(['.', ' ']);
    if !name.chars().any(char::is_alphanumeric) {
        return Err(PresetError::BadFolderName("a folder's name needs at least one letter or digit".into()));
    }
    let word = name.split('.').next().unwrap_or(name).trim_end().to_lowercase();
    let numbered = |p: &str| word.strip_prefix(p).is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']));
    if DEVICES.contains(&word.as_str()) || numbered("com") || numbered("lpt") {
        return Err(PresetError::BadFolderName(format!("some computers do not allow a folder called {name}")));
    }
    Ok(name.to_string())
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn entries(dir: &Path) -> Result<Vec<PathBuf>, PresetError> {
    let what = || format!("listing {}", dir.display());
    fs::read_dir(dir).map_err(io_err(what()))?.map(|e| e.map(|e| e.path()).map_err(io_err(what()))).collect()
}

/// The file the Mac's file browser leaves in a folder it has shown.
const BROWSED: &str = ".DS_Store";

/// Whether `path` is that file itself, not a folder or a link of its name.
fn left_by_browsing(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n == BROWSED) && path.symlink_metadata().is_ok_and(|m| m.is_file())
}

/// What the folder `dir` holds, in words, unless it is empty: its sounds, or else one of its
/// other files by name. The file the Mac's file browser leaves does not count.
pub fn held_in(dir: &Path) -> Result<Option<String>, PresetError> {
    present(dir)?;
    let all: Vec<PathBuf> = entries(dir)?.into_iter().filter(|p| !left_by_browsing(p)).collect();
    let ours = |p: &&PathBuf| p.extension().is_some_and(|x| x == EXTENSION) && p.is_file();
    let sounds = all.iter().filter(ours).count();
    let other = all.iter().find(|p| !ours(p)).map(|p| {
        let name = name_of(p);
        if name.starts_with('.') { format!("the hidden file {name}") } else { name }
    });
    Ok(Some(match (sounds, other) {
        (0, Some(o)) if all.len() > 1 => format!("{o} and {} more", all.len() - 1),
        (0, Some(o)) => o,
        (0, None) => return Ok(None),
        (1, _) => "1 sound".into(),
        (n, _) => format!("{n} sounds"),
    }))
}

impl Library {
    pub fn open(root: &Path) -> Result<Library, PresetError> {
        Presets::open(root).map(|p| Library { root: p.dir })
    }

    /// The folders by name, hidden ones left out.
    pub fn folders(&self) -> Result<Vec<Folder>, PresetError> {
        let mut out: Vec<Folder> = entries(&self.root)?
            .into_iter()
            .filter(|p| p.is_dir())
            .map(|dir| Folder { name: name_of(&dir), dir })
            .filter(|f| !f.name.starts_with('.'))
            .collect();
        out.sort_by_key(|f| (f.name.to_lowercase(), f.name.clone()));
        Ok(out)
    }

    /// Fails when a file or folder other than `but` has the name, whatever its capitals.
    fn free(&self, name: &str, but: Option<&Path>) -> Result<(), PresetError> {
        let others = entries(&self.root)?;
        match others.iter().filter(|p| Some(p.as_path()) != but).map(|p| name_of(p)).find(|n| same(n, name)) {
            Some(n) => Err(PresetError::Taken(n)),
            None => Ok(()),
        }
    }

    pub fn create(&self, typed: &str) -> Result<Folder, PresetError> {
        let name = folder_name(typed)?;
        self.free(&name, None)?;
        let dir = self.root.join(&name);
        match fs::create_dir(&dir) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(PresetError::Taken(name)),
            Err(e) => Err(io_err(format!("making {}", dir.display()))(e)),
            Ok(()) => Ok(Folder { name, dir }),
        }
    }

    pub fn rename(&self, dir: &Path, typed: &str) -> Result<Folder, PresetError> {
        let name = folder_name(typed)?;
        present(dir)?;
        self.free(&name, Some(dir))?;
        let to = self.root.join(&name);
        if to.exists() && !same(&name, &name_of(dir)) {
            return Err(PresetError::Taken(name));
        }
        fs::rename(dir, &to).map_err(io_err(format!("renaming {}", dir.display())))?;
        Ok(Folder { name, dir: to })
    }

    /// Removes an empty folder, with the file the Mac's file browser may have left in it; one that
    /// holds anything else stays, whole.
    pub fn delete(&self, dir: &Path) -> Result<(), PresetError> {
        if let Some(what) = held_in(dir)? {
            return Err(PresetError::NotEmpty(what));
        }
        let browsed = dir.join(BROWSED);
        if left_by_browsing(&browsed) {
            fs::remove_file(&browsed).map_err(io_err(format!("deleting {}", browsed.display())))?;
        }
        fs::remove_dir(dir).map_err(io_err(format!("deleting {}", dir.display())))
    }
}

fn present(dir: &Path) -> Result<(), PresetError> {
    let gone = || io::Error::from(io::ErrorKind::NotFound);
    if dir.is_dir() { Ok(()) } else { Err(io_err(format!("opening {}", dir.display()))(gone())) }
}

/// `name`, or the first of `name 2`, `name 3` and so on that is not among `taken` (in lower case).
fn free_name(name: &str, taken: &HashSet<String>) -> String {
    if !taken.contains(&name.to_lowercase()) {
        return name.to_string();
    }
    let counted = name.rsplit_once(' ').filter(|(b, n)| !b.trim().is_empty() && n.len() <= 2);
    let counted = counted.and_then(|(b, n)| n.parse::<u32>().ok().map(|n| (b, n + 1)));
    let (base, from) = counted.unwrap_or((name, 2));
    (from..)
        .map(|k| {
            let end = format!(" {k}");
            let room = NAME_LIMIT.saturating_sub(end.chars().count());
            base.chars().take(room).collect::<String>().trim_end().to_string() + &end
        })
        .find(|n| !taken.contains(&n.to_lowercase()))
        .unwrap_or_else(|| name.to_string())
}

impl Presets {
    /// The sounds in a folder that is there already; one that is gone is not made again.
    pub fn at(dir: &Path) -> Result<Presets, PresetError> {
        present(dir)?;
        Ok(Presets { dir: dir.to_path_buf() })
    }

    /// The names of the sounds here but for the one in `but`, in lower case.
    fn names(&self, but: Option<&Path>) -> Result<HashSet<String>, PresetError> {
        let (ok, _) = self.list()?;
        Ok(ok.into_iter().filter(|(p, _)| Some(p.as_path()) != but).map(|(_, s)| s.name.to_lowercase()).collect())
    }

    /// Writes a copy of `sound` to a file of its own, under its name or, where a sound here has
    /// that already, the next free one. Returns the file and the name.
    pub fn copy_in(&self, sound: &Sound) -> Result<(PathBuf, String), PresetError> {
        let name = clean_name(&sound.name).unwrap_or_else(|| "untitled".into());
        let copy = Sound { name: free_name(&name, &self.names(None)?), ..sound.clone() };
        Ok((self.save_new(&copy)?, copy.name))
    }

    /// Gives the sound in `path` another name, and its file one to match. Returns the file, which
    /// is never one that was there before, and the name.
    pub fn rename(&self, path: &Path, typed: &str) -> Result<(PathBuf, String), PresetError> {
        let name = clean_name(typed).ok_or(PresetError::BadName)?;
        let mut sound = self.load(path)?;
        if self.names(Some(path))?.contains(&name.to_lowercase()) {
            return Err(PresetError::Taken(name));
        }
        sound.name = name.clone();
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if same(&stem, &file_stem(&name)) {
            self.write(path, &sound)?;
            return Ok((path.to_path_buf(), name));
        }
        let new = self.save_new(&sound)?;
        if let Err(e) = fs::remove_file(path) {
            let _ = fs::remove_file(&new);
            return Err(io_err(format!("renaming {}", path.display()))(e));
        }
        Ok((new, name))
    }

    /// Deletes the sound in `path`, and nothing else: a recording it plays stays.
    pub fn delete(&self, path: &Path) -> Result<(), PresetError> {
        fs::remove_file(path).map_err(io_err(format!("deleting {}", path.display())))
    }
}
