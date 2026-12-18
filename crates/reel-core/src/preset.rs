use crate::sound::{EffectKind, MAX_TIME, ModKind, Module, Sound, clean_name, engine_from_id, engine_id};
use reel_dsp::sampler::{DrumSlice, SLICE_TUNE, SLICES, SliceMode};
use reel_dsp::{Env, Play, PlayMode};
use reel_tape::store::atomic_write;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const FORMAT_VERSION: u32 = 1;
pub const EXTENSION: &str = "sound";
const MAGIC: &str = "reelsynth sound";
const KNOWN: [&str; 8] = ["name", "engine", "params", "envelope", "effect", "modulator", "play", "end"];
/// Lines a file may leave out: the SHIFT rows of the effect, the modulator and the engine.
const OPTIONAL: [&str; 3] = ["effect-shifted", "modulator-shifted", "engine-shifted"];

#[derive(Debug)]
pub enum PresetError {
    Io {
        what: String,
        source: io::Error,
    },
    /// The file cannot be read by this version; it is left exactly as it is.
    Unreadable {
        path: PathBuf,
        line: usize,
        reason: String,
    },
    BadName,
    NoSuchSlot(usize),
}

impl fmt::Display for PresetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PresetError::Io { what, source } => write!(f, "{what}: {source}"),
            PresetError::Unreadable { path, line, reason } => {
                write!(f, "{} line {line}: {reason}; the file was left as it is", path.display())
            }
            PresetError::BadName => write!(f, "a sound needs a name"),
            PresetError::NoSuchSlot(i) => write!(f, "there is no sound slot {}", i + 1),
        }
    }
}

impl std::error::Error for PresetError {}

fn io_err(what: impl Into<String>) -> impl FnOnce(io::Error) -> PresetError {
    let what = what.into();
    move |source| PresetError::Io { what, source }
}

fn num(x: f32) -> String {
    if x.is_finite() { format!("{x}") } else { "0".into() }
}

fn module_line<K>(key: &str, id: &str, m: &Module<K>) -> String {
    let p = m.params.map(num);
    format!("{key} {id} {} {} {} {} {}", if m.on { "on" } else { "off" }, p[0], p[1], p[2], p[3])
}

/// The text of a sound file. Values out of range are written clamped, so every file written
/// can be read back.
pub fn to_text(s: &Sound) -> String {
    let s = &s.clamped();
    let name: String = s.name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let p = s.params.map(num);
    let e = s.env;
    let pl = s.play;
    let mut out = vec![
        MAGIC.to_string(),
        format!("version {FORMAT_VERSION}"),
        format!("name {name}"),
        format!("engine {}", engine_id(s.engine)),
        format!("params {} {} {} {}", p[0], p[1], p[2], p[3]),
        format!("envelope {} {} {} {}", num(e.attack), num(e.decay), num(e.sustain), num(e.release)),
        module_line("effect", s.effect.kind.id(), &s.effect),
        module_line("modulator", s.modulator.kind.id(), &s.modulator),
        format!("effect-shifted {}", s.effect.shifted.map(num).join(" ")),
        format!("modulator-shifted {}", s.modulator.shifted.map(num).join(" ")),
        format!("engine-shifted {}", s.engine_shifted.map(num).join(" ")),
        format!(
            "play {} {} {} {} {}",
            pl.mode.name(),
            num(pl.portamento),
            num(pl.bend_range),
            num(pl.volume),
            num(pl.spread)
        ),
    ];
    if let Some(file) = &s.sample {
        out.push(format!("sample {file}"));
    }
    for (i, sl) in s.slices.iter().enumerate().filter(|(_, sl)| **sl != DrumSlice::default()) {
        out.push(format!(
            "slice {i} {} {} {} {} {} {}",
            num(sl.start),
            num(sl.end),
            num(sl.semis),
            sl.mode.name().replace(' ', "-"),
            if sl.reverse { "reverse" } else { "forward" },
            num(sl.level)
        ));
    }
    out.extend(s.extra.iter().cloned());
    out.push("end".into());
    out.join("\n") + "\n"
}

fn floats<const N: usize>(words: &[&str], lo: f32, hi: f32) -> Result<[f32; N], String> {
    if words.len() != N {
        return Err(format!("expected {N} numbers, found {}", words.len()));
    }
    let mut out = [0.0; N];
    for (o, w) in out.iter_mut().zip(words) {
        let v: f32 = w.parse().map_err(|_| format!("`{w}` is not a number"))?;
        if !v.is_finite() || v < lo || v > hi {
            return Err(format!("{w} is outside {lo} to {hi}"));
        }
        *o = v;
    }
    Ok(out)
}

fn module<K: Copy>(words: &[&str], all: &[K], id: fn(K) -> &'static str) -> Result<Module<K>, String> {
    let (kind, rest) = words.split_first().ok_or("missing kind")?;
    let kind = all.iter().copied().find(|k| id(*k) == *kind).ok_or_else(|| format!("unknown kind `{kind}`"))?;
    let (on, rest) = rest.split_first().ok_or("missing on or off")?;
    let on = match *on {
        "on" => true,
        "off" => false,
        w => return Err(format!("`{w}` is neither on nor off")),
    };
    Ok(Module { kind, params: floats::<4>(rest, 0.0, 1.0)?, shifted: [0.0; 4], on })
}

/// A sample file name kept with a sound: one plain `.wav` name, no folders.
pub fn sample_name(name: &str) -> Option<String> {
    let n = name.trim();
    let plain = !n.is_empty() && !n.contains(['/', '\\', ':']) && !n.starts_with('.') && n.ends_with(".wav");
    plain.then(|| n.to_string())
}

fn slice(words: &[&str]) -> Result<(usize, DrumSlice), String> {
    let [i, start, end, semis, mode, dir, level] = words else {
        return Err("a slice needs seven values".into());
    };
    let i: usize = i.parse().ok().filter(|i| *i < SLICES).ok_or_else(|| format!("`{i}` is not a slice number"))?;
    let [start, end] = floats::<2>(&[start, end], 0.0, 1.0)?;
    let [semis] = floats::<1>(&[semis], -SLICE_TUNE, SLICE_TUNE)?;
    let [level] = floats::<1>(&[level], 0.0, 1.0)?;
    let mode = SliceMode::ALL
        .into_iter()
        .find(|m| m.name().replace(' ', "-") == *mode)
        .ok_or_else(|| format!("unknown play mode `{mode}`"))?;
    let reverse = match *dir {
        "forward" => false,
        "reverse" => true,
        w => return Err(format!("`{w}` is neither forward nor reverse")),
    };
    Ok((i, DrumSlice { start, end: end.max(start), semis, mode, reverse, level }))
}

fn next<'a>(lines: &mut impl Iterator<Item = (usize, &'a str)>) -> Result<(usize, &'a str), (usize, String)> {
    lines.next().ok_or((0, "the file ends early".to_string()))
}

/// Reads a sound file. `Err((line, reason))` for anything this version cannot read.
pub fn parse(text: &str) -> Result<Sound, (usize, String)> {
    let mut lines = text.lines().enumerate().map(|(i, l)| (i + 1, l));
    let (n, l) = next(&mut lines)?;
    if l != MAGIC {
        return Err((n, "not a sound file".into()));
    }
    let (n, l) = next(&mut lines)?;
    let version: u32 =
        l.strip_prefix("version ").and_then(|v| v.parse().ok()).ok_or((n, "missing version".to_string()))?;
    if version > FORMAT_VERSION {
        return Err((n, format!("made by a newer version (format {version}; this one reads {FORMAT_VERSION})")));
    }
    let mut s =
        Sound::new("", reel_dsp::Kind::Fm, [0.0; 4], Env { attack: 0.0, decay: 0.0, sustain: 0.0, release: 0.0 });
    let mut seen = [false; 7];
    let mut shifted: [Option<[f32; 4]>; 3] = [None; 3];
    let mut sliced = [false; SLICES];
    loop {
        let (n, l) = next(&mut lines)?;
        let (key, rest) = l.split_once(' ').unwrap_or((l, ""));
        let words: Vec<&str> = rest.split_whitespace().collect();
        if key == "sample" {
            if s.sample.is_some() {
                return Err((n, "`sample` given twice".into()));
            }
            s.sample = Some(sample_name(rest).ok_or((n, "the sample name is not a plain file name".to_string()))?);
            continue;
        }
        if key == "slice" {
            let (i, sl) = slice(&words).map_err(|e| (n, e))?;
            if std::mem::replace(&mut sliced[i], true) {
                return Err((n, format!("slice {i} given twice")));
            }
            s.slices[i] = sl;
            continue;
        }
        if let Some(k) = OPTIONAL.iter().position(|w| *w == key) {
            if shifted[k].is_some() {
                return Err((n, format!("`{key}` given twice")));
            }
            shifted[k] = Some(floats::<4>(&words, 0.0, 1.0).map_err(|e| (n, e))?);
            continue;
        }
        let Some(k) = KNOWN.iter().position(|w| *w == key) else {
            s.extra.push(l.to_string());
            continue;
        };
        if k == 7 {
            if !rest.is_empty() {
                return Err((n, "text after `end`".into()));
            }
            if let Some((n, _)) = lines.find(|(_, l)| !l.trim().is_empty()) {
                return Err((n, "text after `end`".into()));
            }
            break;
        }
        if seen[k] {
            return Err((n, format!("`{key}` given twice")));
        }
        seen[k] = true;
        let r: Result<(), String> = (|| {
            match k {
                0 => s.name = clean_name(rest).ok_or("empty name")?,
                1 => s.engine = engine_from_id(rest).ok_or_else(|| format!("unknown engine `{rest}`"))?,
                2 => s.params = floats::<4>(&words, 0.0, 1.0)?,
                3 => {
                    let [attack, decay, sustain, release] = floats::<4>(&words, 0.0, MAX_TIME)?;
                    if sustain > 1.0 {
                        return Err("sustain above 1".into());
                    }
                    s.env = Env { attack, decay, sustain, release };
                }
                4 => s.effect = module(&words, &EffectKind::ALL, EffectKind::id)?,
                5 => s.modulator = module(&words, &ModKind::ALL, ModKind::id)?,
                _ => {
                    let (mode, rest) = words.split_first().ok_or("missing play mode")?;
                    let mode = PlayMode::from_name(mode).ok_or_else(|| format!("unknown play mode `{mode}`"))?;
                    let [portamento, bend_range, volume, spread] = floats::<4>(rest, 0.0, Play::MAX_SPREAD)?;
                    let play = Play { mode, portamento, bend_range, volume, spread };
                    if play.clamped() != play {
                        return Err("a play setting is out of range".into());
                    }
                    s.play = play;
                }
            }
            Ok(())
        })();
        r.map_err(|e| (n, e))?;
    }
    if let Some(k) = seen.iter().position(|s| !s) {
        return Err((0, format!("`{}` is missing", KNOWN[k])));
    }
    s.effect.shifted = shifted[0].unwrap_or(s.effect.shifted);
    s.modulator.shifted = shifted[1].unwrap_or(s.modulator.shifted);
    s.engine_shifted = shifted[2].unwrap_or(s.engine.starting_shifted());
    Ok(s)
}

/// A folder of sound files, one sound per file.
pub struct Presets {
    dir: PathBuf,
}

/// Readable sounds with their files, and the files this version cannot read.
pub type Listing = (Vec<(PathBuf, Sound)>, Vec<Unreadable>);

/// A file in the folder that this version cannot read.
#[derive(Debug)]
pub struct Unreadable {
    pub path: PathBuf,
    pub reason: String,
}

impl Presets {
    pub fn open(dir: &Path) -> Result<Presets, PresetError> {
        fs::create_dir_all(dir).map_err(io_err(format!("creating {}", dir.display())))?;
        Ok(Presets { dir: dir.to_path_buf() })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Sound files by file name, with the ones this version cannot read listed apart.
    pub fn list(&self) -> Result<Listing, PresetError> {
        let mut ok = Vec::new();
        let mut bad = Vec::new();
        for path in self.files()? {
            match self.load(&path) {
                Ok(s) => ok.push((path, s)),
                Err(PresetError::Unreadable { path, line, reason }) => {
                    bad.push(Unreadable { path, reason: format!("line {line}: {reason}") })
                }
                Err(e) => bad.push(Unreadable { path, reason: e.to_string() }),
            }
        }
        Ok((ok, bad))
    }

    fn files(&self) -> Result<Vec<PathBuf>, PresetError> {
        let mut out = Vec::new();
        let rd = fs::read_dir(&self.dir).map_err(io_err(format!("listing {}", self.dir.display())))?;
        for e in rd {
            let path = e.map_err(io_err(format!("listing {}", self.dir.display())))?.path();
            let hidden = path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
            if !hidden && path.extension().is_some_and(|x| x == EXTENSION) {
                out.push(path);
            }
        }
        out.sort();
        Ok(out)
    }

    pub fn load(&self, path: &Path) -> Result<Sound, PresetError> {
        let text = fs::read_to_string(path).map_err(io_err(format!("reading {}", path.display())))?;
        parse(&text).map_err(|(line, reason)| PresetError::Unreadable { path: path.to_path_buf(), line, reason })
    }

    /// Writes `sound` to a new file named after it and returns the path. An existing file is
    /// never replaced: a name already taken (ignoring case) gets a number.
    pub fn save_new(&self, sound: &Sound) -> Result<PathBuf, PresetError> {
        let stem = file_stem(&sound.name);
        let taken: Vec<String> = fs::read_dir(&self.dir)
            .map_err(io_err(format!("listing {}", self.dir.display())))?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_lowercase())
            .collect();
        let path = (1..)
            .map(|k| if k == 1 { format!("{stem}.{EXTENSION}") } else { format!("{stem}-{k}.{EXTENSION}") })
            .find(|f| !taken.contains(&f.to_lowercase()) && !self.dir.join(f).exists())
            .map(|f| self.dir.join(f))
            .ok_or(PresetError::BadName)?;
        self.write(&path, sound)?;
        Ok(path)
    }

    /// Replaces the file at `path` with `sound`, atomically.
    pub fn write(&self, path: &Path, sound: &Sound) -> Result<(), PresetError> {
        atomic_write(path, to_text(sound).as_bytes()).map_err(io_err(format!("writing {}", path.display())))
    }
}

/// A file name for a sound: letters, digits, `-` and `_`; other characters become `-`.
fn file_stem(name: &str) -> String {
    let mut s = String::new();
    for c in name.chars() {
        let c = if c.is_alphanumeric() || c == '_' { c } else { '-' };
        if !(c == '-' && s.ends_with('-')) {
            s.push(c);
        }
    }
    let s = s.trim_matches('-');
    if s.is_empty() { "sound".into() } else { s.chars().take(60).collect() }
}
