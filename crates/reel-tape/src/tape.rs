use crate::interp::{Interp, Reader, Slice, Source};
use crate::style::Style;
use reel_dsp::Frame;
use std::collections::HashSet;
use std::sync::Arc;

pub const TRACKS: usize = 4;
pub const RATE: u32 = 44_100;
pub const MINUTES: i64 = 6;

pub type Chunk = Arc<Vec<Frame>>;

#[derive(Clone, Debug)]
pub struct Take {
    pub start: i64,
    pub len: i64,
    pub chunk: Chunk,
    pub offset: i64,
}

impl PartialEq for Take {
    fn eq(&self, o: &Self) -> bool {
        self.start == o.start && self.len == o.len && self.offset == o.offset && Arc::ptr_eq(&self.chunk, &o.chunk)
    }
}

impl Take {
    pub fn end(&self) -> i64 {
        self.start + self.len
    }

    fn contains(&self, p: i64) -> bool {
        p >= self.start && p < self.end()
    }

    fn slice(&self, from: i64, to: i64) -> Take {
        Take { start: from, len: to - from, chunk: self.chunk.clone(), offset: self.offset + (from - self.start) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteModel {
    /// Fixed tape rate; each tape frame the head crosses is interpolated from the input
    /// with a band-limit of |speed| x Nyquist when the tape moves slower than 1.
    Resampled,
    /// Each input frame is written to the nearest tape frame under the head. Folds high
    /// frequencies and leaves holes above speed 1; kept only for comparison.
    Nearest,
}

#[derive(Clone, Debug, Default)]
pub struct Track {
    pub takes: Vec<Take>,
}

impl Track {
    pub fn frame_at(&self, p: i64) -> Frame {
        let i = self.takes.partition_point(|t| t.start <= p);
        if i == 0 {
            return [0.0; 2];
        }
        let t = &self.takes[i - 1];
        if p < t.end() { t.chunk[(t.offset + p - t.start) as usize] } else { [0.0; 2] }
    }

    fn fill_frames(&self, start: i64, out: &mut [Frame]) {
        out.fill([0.0; 2]);
        let end = start + out.len() as i64;
        let mut i = self.takes.partition_point(|t| t.end() <= start);
        while let Some(t) = self.takes.get(i).filter(|t| t.start < end) {
            let (a, b) = (t.start.max(start), t.end().min(end));
            let from = (t.offset + a - t.start) as usize;
            out[(a - start) as usize..(b - start) as usize].copy_from_slice(&t.chunk[from..from + (b - a) as usize]);
            i += 1;
        }
    }

    fn index_at(&self, p: i64) -> Option<usize> {
        self.takes.iter().position(|t| t.contains(p))
    }

    fn cut_range(&mut self, a: i64, b: i64) {
        let mut out = Vec::with_capacity(self.takes.len() + 1);
        for t in self.takes.drain(..) {
            if t.end() <= a || t.start >= b {
                out.push(t);
                continue;
            }
            if t.start < a {
                out.push(t.slice(t.start, a));
            }
            if t.end() > b {
                out.push(t.slice(b, t.end()));
            }
        }
        self.takes = out;
    }

    fn insert(&mut self, take: Take) {
        let i = self.takes.partition_point(|t| t.start < take.start);
        self.takes.insert(i, take);
    }
}

impl Source for Track {
    fn frame(&self, i: i64) -> Frame {
        self.frame_at(i)
    }

    fn fill(&self, start: i64, out: &mut [Frame]) {
        self.fill_frames(start, out);
    }
}

pub struct Tape {
    pub tracks: Vec<Track>,
    pub capacity: i64,
    pub interp: Interp,
    pub style: Style,
    history: Vec<Vec<Track>>,
    clipboard: Option<Take>,
}

impl Default for Tape {
    fn default() -> Self {
        Self::new(MINUTES * 60 * RATE as i64)
    }
}

impl Tape {
    pub fn new(capacity: i64) -> Self {
        Tape {
            tracks: vec![Track::default(); TRACKS],
            capacity,
            interp: Interp::BandLimited,
            style: Style::CLEAN,
            history: Vec::new(),
            clipboard: None,
        }
    }

    fn checkpoint(&mut self) {
        self.history.push(self.tracks.clone());
    }

    pub fn undo(&mut self) -> bool {
        match self.history.pop() {
            Some(t) => {
                self.tracks = t;
                true
            }
            None => false,
        }
    }

    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    /// Records `input` onto `track` starting at `head`, with the head moving `speed(n)` tape frames
    /// per input frame. Always overdubs. Returns the head position after the last input frame.
    pub fn record(
        &mut self,
        track: usize,
        head: f64,
        input: &[Frame],
        speed: impl Fn(usize) -> f64,
        model: WriteModel,
    ) -> f64 {
        let mut heads = Vec::with_capacity(input.len() + 1);
        let mut h = head;
        heads.push(h);
        for n in 0..input.len() {
            h += speed(n);
            heads.push(h);
        }
        let mut written: Vec<(i64, Frame)> = Vec::new();
        let src = Slice(input);
        let mut reader = Reader::new();
        match model {
            WriteModel::Resampled => {
                for n in 0..input.len() {
                    let (h0, h1) = (heads[n], heads[n + 1]);
                    let s = h1 - h0;
                    if s == 0.0 {
                        continue;
                    }
                    let stretch = (1.0 / s.abs()).max(1.0);
                    let (lo, hi) = if s > 0.0 {
                        (h0.ceil() as i64, h1.ceil() as i64 - 1)
                    } else {
                        (h1.floor() as i64 + 1, h0.floor() as i64)
                    };
                    for k in 0..=(hi - lo).max(-1) {
                        let p = if s > 0.0 { lo + k } else { hi - k };
                        let t = n as f64 + (p as f64 - h0) / s;
                        written.push((p, reader.read(&src, t, stretch)));
                    }
                }
            }
            WriteModel::Nearest => {
                for (n, f) in input.iter().enumerate() {
                    written.push((heads[n].round() as i64, *f));
                }
            }
        }
        written.retain(|(p, _)| *p >= 0 && *p < self.capacity);
        if written.is_empty() {
            return h;
        }
        let a = written.iter().map(|w| w.0).min().unwrap();
        let b = written.iter().map(|w| w.0).max().unwrap() + 1;
        let tr = &self.tracks[track];
        let mut buf: Vec<Frame> = (a..b).map(|p| tr.frame_at(p)).collect();
        let mut fresh: Vec<Option<Frame>> = vec![None; (b - a) as usize];
        for (p, f) in written {
            fresh[(p - a) as usize] = Some(f);
        }
        for (o, f) in buf.iter_mut().zip(fresh) {
            if let Some(f) = f {
                o[0] += f[0];
                o[1] += f[1];
            }
        }
        self.checkpoint();
        let tr = &mut self.tracks[track];
        tr.cut_range(a, b);
        tr.insert(Take { start: a, len: b - a, chunk: Arc::new(buf), offset: 0 });
        h
    }

    /// Plays all tracks from `head` for `frames` output frames, the head moving `speed(n)` per frame.
    pub fn play(&self, head: f64, frames: usize, speed: impl Fn(usize) -> f64) -> Vec<Frame> {
        let st = self.style;
        let mut out = Vec::with_capacity(frames);
        let mut reader = Reader::new();
        let mut h = head;
        let mut rng: u32 = 0x1234_5678;
        let lp = 1.0 - (-std::f32::consts::TAU * st.bandwidth_hz / RATE as f32).exp();
        let mut z = [[0.0f32; 2]; 2];
        for n in 0..frames {
            let t = n as f64 / RATE as f64;
            let wobble = st.wow_depth * (std::f64::consts::TAU * st.wow_hz * t).sin()
                + st.flutter_depth * (std::f64::consts::TAU * st.flutter_hz * t).sin();
            let s = speed(n) * (1.0 + wobble);
            let mut f = [0.0f32; 2];
            if h >= -1.0 && h < self.capacity as f64 {
                for tr in &self.tracks {
                    let v = reader.read_with(tr, h, s, self.interp);
                    f[0] += v[0];
                    f[1] += v[1];
                }
            }
            for c in 0..2 {
                let mut v = f[c];
                if st.bandwidth_hz > 0.0 {
                    z[0][c] += lp * (v - z[0][c]);
                    z[1][c] += lp * (z[0][c] - z[1][c]);
                    v = z[1][c];
                }
                if st.drive > 0.0 {
                    v = (v * (1.0 + st.drive)).tanh() / (1.0 + st.drive);
                }
                if st.hiss > 0.0 {
                    rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    v += st.hiss * ((rng >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0);
                }
                f[c] = v;
            }
            out.push(f);
            h += s;
        }
        out
    }

    /// Lifts the take under `pos` into the clipboard and removes it from the tape.
    pub fn lift(&mut self, track: usize, pos: i64) -> bool {
        let Some(i) = self.tracks[track].index_at(pos) else { return false };
        self.checkpoint();
        self.clipboard = Some(self.tracks[track].takes.remove(i));
        true
    }

    /// Drops the clipboard take at `pos`, replacing what lies under it. Returns the new head (end of the drop).
    pub fn drop_at(&mut self, track: usize, pos: i64) -> Option<i64> {
        let take = self.clipboard.clone()?;
        let end = (pos + take.len).min(self.capacity);
        if pos < 0 || end <= pos {
            return None;
        }
        self.checkpoint();
        let tr = &mut self.tracks[track];
        tr.cut_range(pos, end);
        tr.insert(Take { start: pos, len: end - pos, ..take });
        Some(end)
    }

    pub fn split(&mut self, track: usize, pos: i64) -> bool {
        let Some(i) = self.tracks[track].index_at(pos) else { return false };
        let t = self.tracks[track].takes[i].clone();
        if pos == t.start {
            return false;
        }
        self.checkpoint();
        let tr = &mut self.tracks[track];
        tr.takes[i] = t.slice(t.start, pos);
        tr.takes.insert(i + 1, t.slice(pos, t.end()));
        true
    }

    /// Joins the take under `pos` with the next take to its right, filling any gap with silence.
    pub fn join(&mut self, track: usize, pos: i64) -> bool {
        let Some(i) = self.tracks[track].index_at(pos) else { return false };
        if i + 1 >= self.tracks[track].takes.len() {
            return false;
        }
        self.checkpoint();
        let tr = &mut self.tracks[track];
        let (a, b) = (tr.takes[i].clone(), tr.takes[i + 1].clone());
        let joined = if Arc::ptr_eq(&a.chunk, &b.chunk) && b.start == a.end() && b.offset == a.offset + a.len {
            Take { len: a.len + b.len, ..a }
        } else {
            let buf: Vec<Frame> = (a.start..b.end()).map(|p| tr.frame_at(p)).collect();
            Take { start: a.start, len: b.end() - a.start, chunk: Arc::new(buf), offset: 0 }
        };
        tr.takes.splice(i..=i + 1, [joined]);
        true
    }

    pub fn last_end(&self, track: usize) -> i64 {
        self.tracks[track].takes.last().map(|t| t.end()).unwrap_or(0)
    }

    /// Bytes of audio referenced by (live takes, live + history + clipboard).
    pub fn memory(&self) -> (usize, usize) {
        fn add(seen: &mut HashSet<usize>, t: &Take) -> usize {
            if seen.insert(Arc::as_ptr(&t.chunk) as usize) { t.chunk.len() * std::mem::size_of::<Frame>() } else { 0 }
        }
        let mut seen = HashSet::new();
        let live: usize = self.tracks.iter().flat_map(|tr| &tr.takes).map(|t| add(&mut seen, t)).sum();
        let mut all = live;
        for snap in &self.history {
            all += snap.iter().flat_map(|tr| &tr.takes).map(|t| add(&mut seen, t)).sum::<usize>();
        }
        if let Some(t) = &self.clipboard {
            all += add(&mut seen, t);
        }
        (live, all)
    }
}
