use crate::history::Step;
use crate::interp::Interp;
use crate::lift::{Lifted, Part};
use crate::store::ChunkId;
use crate::style::Style;
use crate::tape::TRACKS;
use crate::track::{Take, Track};
use std::fmt::Write;

const HEADER: &str = "reelsynth tape";
pub const MANIFEST_VERSION: u32 = 2;
/// Bound on every stored position, length and offset, far above a tape's length.
const LIMIT: i64 = 1 << 40;

/// Everything a tape folder's manifest holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub name: String,
    pub capacity: i64,
    pub style: Style,
    pub interp: Interp,
    pub head: f64,
    pub tracks: Vec<Track>,
    pub lifted: Option<Lifted>,
    pub undo: Vec<Step>,
    pub redo: Vec<Step>,
}

fn take_line(out: &mut String, key: &str, t: &Take) {
    let _ = writeln!(out, "{key} {} {} {} {}", t.start, t.len, t.chunk.0, t.offset);
}

fn tracks_block(out: &mut String, tracks: &[Track]) {
    for (i, tr) in tracks.iter().enumerate() {
        let _ = writeln!(out, "track {}", i + 1);
        for t in &tr.takes {
            take_line(out, "take", t);
        }
    }
}

impl Manifest {
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "{HEADER}");
        let _ = writeln!(s, "version {MANIFEST_VERSION}");
        let _ = writeln!(s, "name {}", self.name.replace(|c: char| c.is_control(), " "));
        let _ = writeln!(s, "capacity {}", self.capacity);
        let _ = writeln!(s, "style {}", self.style.name);
        let reader = if self.interp == Interp::Hermite { "hermite" } else { "band-limited" };
        let _ = writeln!(s, "reader {reader}");
        let _ = writeln!(s, "head {}", self.head);
        if let Some(l) = &self.lifted {
            let _ = writeln!(s, "lifted {}", l.len);
            for p in &l.parts {
                take_line(&mut s, &format!("part {}", p.track + 1), &p.take);
            }
        }
        let _ = writeln!(s, "live");
        tracks_block(&mut s, &self.tracks);
        for (key, steps) in [("undo", &self.undo), ("redo", &self.redo)] {
            for step in steps {
                let _ = writeln!(s, "{key} {}", step.name.replace(|c: char| c.is_control(), " "));
                tracks_block(&mut s, &step.tracks);
            }
        }
        let _ = writeln!(s, "end");
        s
    }

    /// Parses a manifest. Errors carry the 1-based line number.
    pub fn parse(text: &str) -> Result<Manifest, (usize, String)> {
        Parser { lines: text.lines().enumerate().peekable() }.manifest()
    }

    /// Chunk ids anything in the manifest refers to.
    pub fn chunks(&self) -> Vec<ChunkId> {
        let mut v: Vec<ChunkId> = self
            .tracks
            .iter()
            .chain(self.undo.iter().chain(&self.redo).flat_map(|s| s.tracks.iter()))
            .flat_map(|t| t.takes.iter().map(|k| k.chunk))
            .chain(self.lifted.iter().flat_map(|l| l.chunks()))
            .collect();
        v.sort();
        v.dedup();
        v
    }
}

struct Parser<'a> {
    lines: std::iter::Peekable<std::iter::Enumerate<std::str::Lines<'a>>>,
}

type Res<T> = Result<T, (usize, String)>;

fn num(word: Option<&str>, line: usize, what: &str) -> Res<i64> {
    let v: i64 = word.and_then(|w| w.parse().ok()).ok_or((line, format!("{what} is not a whole number")))?;
    if !(0..LIMIT).contains(&v) {
        return Err((line, format!("{what} {v} is out of range")));
    }
    Ok(v)
}

fn take(rest: &str, line: usize) -> Res<Take> {
    let mut w = rest.split_whitespace();
    let t = Take {
        start: num(w.next(), line, "take start")?,
        len: num(w.next(), line, "take length")?,
        chunk: ChunkId(num(w.next(), line, "chunk id")? as u64),
        offset: num(w.next(), line, "take offset")?,
    };
    if t.len == 0 || w.next().is_some() {
        return Err((line, "a take needs a start, a length above 0, a chunk and an offset".into()));
    }
    Ok(t)
}

impl Parser<'_> {
    fn next(&mut self) -> Res<(usize, &str)> {
        match self.lines.next() {
            Some((i, l)) => Ok((i + 1, l)),
            None => Err((0, "the manifest ends early".into())),
        }
    }

    fn field(&mut self, key: &str) -> Res<(usize, String)> {
        let (n, l) = self.next()?;
        match l.split_once(' ') {
            Some((k, v)) if k == key => Ok((n, v.to_string())),
            _ if l == key => Ok((n, String::new())),
            _ => Err((n, format!("expected `{key}`"))),
        }
    }

    fn tracks(&mut self, capacity: i64) -> Res<Vec<Track>> {
        let mut tracks = vec![Track::default(); TRACKS];
        for (i, tr) in tracks.iter_mut().enumerate() {
            let (n, v) = self.field("track")?;
            if v != (i + 1).to_string() {
                return Err((n, format!("expected track {}", i + 1)));
            }
            while let Some((_, l)) = self.lines.peek() {
                let Some(rest) = l.strip_prefix("take ") else { break };
                let rest = rest.to_string();
                let (n, _) = self.next()?;
                let t = take(&rest, n)?;
                if t.end() > capacity || tr.takes.last().is_some_and(|p| p.end() > t.start) {
                    return Err((n, "takes overlap, are out of order or run past the tape's end".into()));
                }
                tr.takes.push(t);
            }
        }
        Ok(tracks)
    }

    fn parts(&mut self, len: &str, n: usize) -> Res<Lifted> {
        let len = num(Some(len.trim()), n, "lift length")?;
        let mut parts = Vec::new();
        while let Some((_, l)) = self.lines.peek() {
            let Some(rest) = l.strip_prefix("part ") else { break };
            let rest = rest.to_string();
            let (n, _) = self.next()?;
            let (t, rest) = rest.split_once(' ').ok_or((n, "a part needs a track and a take".to_string()))?;
            let track = num(Some(t), n, "part track")? as usize;
            let take = take(rest, n)?;
            if !(1..=TRACKS).contains(&track) || take.end() > len {
                return Err((n, "a part's track or place is out of range".into()));
            }
            parts.push(Part { track: track - 1, take });
        }
        if parts.is_empty() || len == 0 {
            return Err((n, "the lift buffer has no parts".into()));
        }
        Ok(Lifted { parts, len })
    }

    fn manifest(mut self) -> Res<Manifest> {
        let (n, l) = self.next()?;
        if l != HEADER {
            return Err((n, "not a tape manifest".into()));
        }
        let (n, v) = self.field("version")?;
        let version: u32 = match v.as_str() {
            "1" => 1,
            "2" => 2,
            _ => return Err((n, format!("manifest version {v} is not supported"))),
        };
        let name = self.field("name")?.1;
        let (n, v) = self.field("capacity")?;
        let capacity = num(Some(&v), n, "capacity")?;
        if capacity == 0 {
            return Err((n, "capacity is 0".into()));
        }
        let (n, v) = self.field("style")?;
        let style = Style::ALL.into_iter().find(|s| s.name == v).ok_or((n, format!("unknown style {v}")))?;
        let (n, v) = self.field("reader")?;
        let interp = match v.as_str() {
            "band-limited" => Interp::BandLimited,
            "hermite" => Interp::Hermite,
            _ => return Err((n, format!("unknown reader {v}"))),
        };
        let (n, v) = self.field("head")?;
        let head: f64 =
            v.parse().ok().filter(|h: &f64| h.is_finite()).ok_or((n, "head is not a number".to_string()))?;
        let mut lifted = None;
        if let Some((_, l)) = self.lines.peek()
            && let Some(rest) = l.strip_prefix("lifted ")
        {
            let rest = rest.to_string();
            let (n, _) = self.next()?;
            lifted = Some(if version == 1 {
                let t = take(&rest, n)?;
                Lifted { len: t.len, parts: vec![Part { track: 0, take: Take { start: 0, ..t } }] }
            } else {
                self.parts(&rest, n)?
            });
        }
        self.field("live")?;
        let tracks = self.tracks(capacity)?;
        let (mut undo, mut redo) = (Vec::new(), Vec::new());
        loop {
            let (n, l) = self.next()?;
            let (key, name) = l.split_once(' ').unwrap_or((l, ""));
            let list = match key {
                "end" if name.is_empty() => break,
                "undo" if redo.is_empty() => &mut undo,
                "redo" => &mut redo,
                _ => return Err((n, "expected `undo`, `redo` or `end`".into())),
            };
            list.push(Step { name: name.to_string(), tracks: self.tracks(capacity)? });
        }
        if let Some((i, _)) = self.lines.find(|(_, l)| !l.trim().is_empty()) {
            return Err((i + 1, "text after `end`".into()));
        }
        Ok(Manifest { name, capacity, style, interp, head, tracks, lifted, undo, redo })
    }
}
