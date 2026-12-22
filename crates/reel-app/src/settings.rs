use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const HEADER: &str = "reelsynth settings";
const VERSION: &str = "version 1";

/// Per-user settings: `key = value` lines. Keys this version does not know are kept and
/// written back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    values: BTreeMap<String, String>,
}

/// What loading found, for the status line.
#[derive(Clone, Debug, PartialEq)]
pub enum Loaded {
    Fresh,
    Read,
    /// The file could not be read; it was moved to `moved` and defaults are used.
    Quarantined {
        moved: PathBuf,
        reason: String,
    },
}

impl Settings {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Sets `key`; None removes it. True when the value changed.
    pub fn set(&mut self, key: &str, value: Option<&str>) -> bool {
        let old = self.values.get(key).cloned();
        match value {
            Some(v) => self.values.insert(key.into(), clean(v)),
            None => self.values.remove(key),
        };
        old.as_deref() != self.values.get(key).map(String::as_str)
    }

    /// Values that are paths at or under `old` become the same paths under `new`.
    pub fn rebase(&mut self, old: &Path, new: &Path) {
        for v in self.values.values_mut() {
            if let Ok(rest) = Path::new(v.as_str()).strip_prefix(old) {
                let to = if rest.as_os_str().is_empty() { new.to_path_buf() } else { new.join(rest) };
                *v = clean(&to.to_string_lossy());
            }
        }
    }

    pub fn number(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(|v| v.parse().ok()).filter(|v: &f64| v.is_finite())
    }

    pub fn to_text(&self) -> String {
        let mut s = format!("{HEADER}\n{VERSION}\n");
        for (k, v) in &self.values {
            s.push_str(&format!("{k} = {v}\n"));
        }
        s
    }

    pub fn parse(text: &str) -> Result<Settings, String> {
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err("not a settings file".into());
        }
        match lines.next() {
            Some(VERSION) => {}
            Some(v) => return Err(format!("unknown {v}")),
            None => return Err("cut short".into()),
        }
        let mut values = BTreeMap::new();
        for (n, line) in lines.enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let (k, v) = line.split_once(" = ").ok_or_else(|| format!("line {}: no value", n + 3))?;
            if k.is_empty() || k.contains(char::is_whitespace) {
                return Err(format!("line {}: bad key", n + 3));
            }
            values.insert(k.to_string(), v.to_string());
        }
        Ok(Settings { values })
    }

    /// Reads `file`. A missing file gives defaults; one that cannot be read is moved aside to
    /// `<file>.bad` (then `.bad.1`, ...) and defaults are used.
    pub fn load(file: &Path) -> (Settings, Loaded) {
        let text = match std::fs::read(file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Settings::default(), Loaded::Fresh),
            Err(e) => return (Settings::default(), quarantine(file, e.to_string())),
            Ok(b) => b,
        };
        let parsed = String::from_utf8(text).map_err(|_| "not text".to_string()).and_then(|t| Settings::parse(&t));
        match parsed {
            Ok(s) => (s, Loaded::Read),
            Err(reason) => (Settings::default(), quarantine(file, reason)),
        }
    }

    /// Writes the file atomically: a temporary file, synced, then renamed over it.
    pub fn save(&self, file: &Path) -> Result<(), String> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
        }
        reel_tape::store::atomic_write(file, self.to_text().as_bytes())
            .map_err(|e| format!("writing {}: {e}", file.display()))
    }
}

fn clean(v: &str) -> String {
    v.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

fn quarantine(file: &Path, reason: String) -> Loaded {
    let mut moved = file.with_extension("bad");
    let mut n = 1;
    while moved.exists() {
        moved = PathBuf::from(format!("{}.bad.{n}", file.with_extension("").display()));
        n += 1;
    }
    match std::fs::rename(file, &moved) {
        Ok(()) => Loaded::Quarantined { moved, reason },
        Err(e) => Loaded::Quarantined { moved: file.to_path_buf(), reason: format!("{reason}; not moved: {e}") },
    }
}
