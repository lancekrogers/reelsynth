use crate::cache::{CacheConfig, Fault, note_fault};
use crate::deck::Deck;
use crate::error::TapeError;
use crate::history::{History, Step, chunks_of};
use crate::interp::Interp;
use crate::recorder::{Pass, Recorder, WriteModel};
use crate::store::{ChunkId, ChunkStore, FRAME_BYTES, MemStore};
use crate::style::Style;
use crate::track::{Take, Track};
use reel_dsp::Frame;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const TRACKS: usize = 4;
pub const RATE: u32 = 44_100;
pub const MINUTES: i64 = 6;
const WRITE_BLOCK: usize = 1024;

pub struct Tape {
    pub tracks: Vec<Track>,
    pub capacity: i64,
    pub interp: Interp,
    pub style: Style,
    pub name: String,
    pub head: f64,
    pub(crate) history: History,
    pub(crate) clipboard: Option<Take>,
    pub(crate) store: Arc<dyn ChunkStore>,
    pub(crate) folder: Option<PathBuf>,
    pub(crate) doomed: Vec<ChunkId>,
    slid: Option<(usize, i64)>,
    faults: Mutex<Vec<Fault>>,
}

impl Default for Tape {
    fn default() -> Self {
        Self::new(MINUTES * 60 * RATE as i64)
    }
}

impl Tape {
    /// A tape whose audio is kept in memory.
    pub fn new(capacity: i64) -> Self {
        Self::with_store(capacity, Arc::new(MemStore::new()))
    }

    pub fn with_store(capacity: i64, store: Arc<dyn ChunkStore>) -> Self {
        Tape {
            tracks: vec![Track::default(); TRACKS],
            capacity,
            interp: Interp::BandLimited,
            style: Style::CLEAN,
            name: String::new(),
            head: 0.0,
            history: History::default(),
            clipboard: None,
            store,
            folder: None,
            doomed: Vec::new(),
            slid: None,
            faults: Mutex::new(Vec::new()),
        }
    }

    pub fn store(&self) -> &dyn ChunkStore {
        &*self.store
    }

    /// A copy of the take lists for a playing deck.
    pub fn snapshot(&self) -> Arc<Vec<Track>> {
        Arc::new(self.tracks.clone())
    }

    pub fn deck(&self, config: CacheConfig) -> Deck {
        let mut d = Deck::new(config, self.snapshot(), self.capacity);
        d.interp = self.interp;
        d.style = self.style;
        d
    }

    /// Problems met while reading or writing audio since the tape was made or loaded.
    pub fn faults(&self) -> Vec<Fault> {
        self.faults.lock().map(|f| f.clone()).unwrap_or_default()
    }

    pub(crate) fn fault(&self, chunk: Option<ChunkId>, message: String) {
        if let Ok(mut f) = self.faults.lock() {
            note_fault(&mut f, chunk, message);
        }
    }

    pub fn absorb(&self, faults: Vec<Fault>) {
        for f in faults {
            self.fault(f.chunk, f.message);
        }
    }

    /// Records `input` onto `track` starting at `head`, with the head moving `speed(n)` tape frames
    /// per input frame. Always overdubs. Returns the head position after the last input frame;
    /// if the audio could not be stored the tape is unchanged and the problem is in `faults`.
    pub fn record(
        &mut self,
        track: usize,
        head: f64,
        input: &[Frame],
        speed: impl Fn(usize) -> f64,
        model: WriteModel,
    ) -> f64 {
        let (h, r) = self.record_pass(track, head, input, speed, model);
        if let Err(e) = r {
            self.fault(None, e.to_string());
        }
        h
    }

    /// As `record`, returning the error instead of noting it.
    pub fn try_record(
        &mut self,
        track: usize,
        head: f64,
        input: &[Frame],
        speed: impl Fn(usize) -> f64,
        model: WriteModel,
    ) -> Result<f64, TapeError> {
        let (h, r) = self.record_pass(track, head, input, speed, model);
        r.map(|_| h)
    }

    fn record_pass(
        &mut self,
        track: usize,
        head: f64,
        input: &[Frame],
        speed: impl Fn(usize) -> f64,
        model: WriteModel,
    ) -> (f64, Result<(), TapeError>) {
        let mut rec = Recorder::new(model);
        rec.limit(0, self.capacity);
        rec.start(head);
        let mut pass = Pass::default();
        let cap = self.capacity;
        let mut put = |p: i64, f: Frame| {
            if p >= 0 && p < cap {
                pass.put(p, f);
            }
        };
        for (i, block) in input.chunks(WRITE_BLOCK).enumerate() {
            rec.write_block(block, |k| speed(i * WRITE_BLOCK + k), &mut put);
        }
        rec.finish(&mut put);
        (rec.head(), self.commit_pass(track, &pass))
    }

    /// Adds a finished pass to what is on `track` and stores the sum as one new take.
    pub fn commit_pass(&mut self, track: usize, pass: &Pass) -> Result<(), TapeError> {
        if track >= self.tracks.len() {
            return Err(TapeError::io("recording", std::io::Error::other(format!("there is no track {}", track + 1))));
        }
        if pass.is_empty() {
            return Ok(());
        }
        let (a, b) = pass.range();
        let mut buf = vec![[0.0f32; 2]; (b - a) as usize];
        if let Err((id, e)) = self.tracks[track].read_range(&*self.store, a, &mut buf) {
            self.fault(Some(id), e.to_string());
        }
        for (o, f) in buf.iter_mut().zip(pass.frames()) {
            if let Some(f) = f {
                o[0] += f[0];
                o[1] += f[1];
            }
        }
        let what = format!("record track {}", track + 1);
        let id = self.store.create(&buf).map_err(|e| TapeError::io(what.clone(), e))?;
        let before = self.tracks.clone();
        let tr = &mut self.tracks[track];
        tr.cut_range(a, b);
        tr.insert(Take { start: a, len: b - a, chunk: id, offset: 0 });
        self.changed(what, before, Vec::new());
        Ok(())
    }

    /// Puts a recording the writer stored as `chunk` on `track` over `start..end`, replacing
    /// what was there (the chunk already holds it summed in), as one undoable step.
    pub fn adopt(&mut self, track: usize, start: i64, end: i64, chunk: ChunkId) -> bool {
        if track >= self.tracks.len() || end <= start || start < 0 || end > self.capacity {
            return false;
        }
        let before = self.tracks.clone();
        let tr = &mut self.tracks[track];
        tr.cut_range(start, end);
        tr.insert(Take { start, len: end - start, chunk, offset: 0 });
        self.changed(format!("record track {}", track + 1), before, Vec::new());
        true
    }

    /// The store the tape's audio lives in, for the loader and writer threads.
    pub fn shared_store(&self) -> Arc<dyn ChunkStore> {
        self.store.clone()
    }

    /// Plays all tracks from `head` for `frames` output frames, the head moving `speed(n)` per frame.
    pub fn play(&self, head: f64, frames: usize, speed: impl Fn(usize) -> f64) -> Vec<Frame> {
        let mut deck = self.deck(CacheConfig::default());
        let mut out = vec![[0.0; 2]; frames];
        deck.read_block_loading(&*self.store, head, speed, &mut out);
        self.absorb(deck.take_faults());
        out
    }

    pub fn frame_at(&self, track: usize, p: i64) -> Frame {
        let mut f = [[0.0; 2]];
        if let Some(tr) = self.tracks.get(track)
            && let Err((id, e)) = tr.read_range(&*self.store, p, &mut f)
        {
            self.fault(Some(id), e.to_string());
        }
        f[0]
    }

    /// Lifts the take under `pos` into the lift buffer and removes it from the tape.
    pub fn lift(&mut self, track: usize, pos: i64) -> bool {
        let Some(i) = self.tracks.get(track).and_then(|t| t.index_at(pos)) else { return false };
        let before = self.tracks.clone();
        let take = self.tracks[track].takes.remove(i);
        let old = self.clipboard.replace(take);
        self.changed(format!("lift on track {}", track + 1), before, old.map(|t| t.chunk).into_iter().collect());
        true
    }

    /// The take in the lift buffer.
    pub fn lifted(&self) -> Option<&Take> {
        self.clipboard.as_ref()
    }

    /// Drops the lifted take at `pos`, replacing what lies under it. Returns the new head (end of the drop).
    pub fn drop_at(&mut self, track: usize, pos: i64) -> Option<i64> {
        let take = self.clipboard?;
        let end = pos.saturating_add(take.len).min(self.capacity);
        if track >= self.tracks.len() || pos < 0 || end <= pos {
            return None;
        }
        let before = self.tracks.clone();
        let tr = &mut self.tracks[track];
        tr.cut_range(pos, end);
        tr.insert(Take { start: pos, len: end - pos, ..take });
        self.changed(format!("drop on track {}", track + 1), before, Vec::new());
        Some(end)
    }

    pub fn split(&mut self, track: usize, pos: i64) -> bool {
        let Some(i) = self.tracks.get(track).and_then(|t| t.index_at(pos)) else { return false };
        let t = self.tracks[track].takes[i];
        if pos == t.start {
            return false;
        }
        let before = self.tracks.clone();
        let tr = &mut self.tracks[track];
        tr.takes[i] = t.slice(t.start, pos);
        tr.takes.insert(i + 1, t.slice(pos, t.end()));
        self.changed(format!("split on track {}", track + 1), before, Vec::new());
        true
    }

    /// Joins the take under `pos` with the next take to its right, filling any gap with silence.
    pub fn join(&mut self, track: usize, pos: i64) -> bool {
        let Some(i) = self.tracks.get(track).and_then(|t| t.index_at(pos)) else { return false };
        if i + 1 >= self.tracks[track].takes.len() {
            return false;
        }
        let (a, b) = (self.tracks[track].takes[i], self.tracks[track].takes[i + 1]);
        let joined = if a.chunk == b.chunk && b.start == a.end() && b.offset == a.offset + a.len {
            Take { len: a.len + b.len, ..a }
        } else {
            let mut buf = vec![[0.0f32; 2]; (b.end() - a.start) as usize];
            if let Err((id, e)) = self.tracks[track].read_range(&*self.store, a.start, &mut buf) {
                self.fault(Some(id), e.to_string());
            }
            match self.store.create(&buf) {
                Ok(id) => Take { start: a.start, len: b.end() - a.start, chunk: id, offset: 0 },
                Err(e) => {
                    self.fault(None, format!("join: {e}"));
                    return false;
                }
            }
        };
        let before = self.tracks.clone();
        self.tracks[track].takes.splice(i..=i + 1, [joined]);
        self.changed(format!("join on track {}", track + 1), before, Vec::new());
        true
    }

    /// Moves the take under `pos` on `track` by up to `by` frames, stopping where it meets the
    /// next take or an end of the tape. Returns how far it moved. Slides of the same take one
    /// after another are one undo step.
    pub fn slide(&mut self, track: usize, pos: i64, by: i64) -> i64 {
        let Some(i) = self.tracks.get(track).and_then(|t| t.index_at(pos)) else { return 0 };
        let takes = &self.tracks[track].takes;
        let t = takes[i];
        let lo = if i > 0 { takes[i - 1].end() } else { 0 };
        let hi = takes.get(i + 1).map_or(self.capacity, |n| n.start);
        let d = by.clamp(lo - t.start, hi - t.end());
        if d == 0 {
            return 0;
        }
        let again = self.slid == Some((track, t.start)) && !self.history.undo.is_empty();
        let before = self.tracks.clone();
        self.tracks[track].takes[i].start += d;
        if !again {
            self.changed(format!("slide on track {}", track + 1), before, Vec::new());
        }
        self.slid = Some((track, t.start + d));
        d
    }

    /// Removes every take of `track`. Undoable.
    pub fn erase(&mut self, track: usize) -> bool {
        if self.tracks.get(track).is_none_or(|t| t.takes.is_empty()) {
            return false;
        }
        let before = self.tracks.clone();
        self.tracks[track].takes.clear();
        self.changed(format!("erase track {}", track + 1), before, Vec::new());
        true
    }

    pub fn undo(&mut self) -> bool {
        self.slid = None;
        let Some(step) = self.history.undo.pop() else { return false };
        let current = std::mem::replace(&mut self.tracks, step.tracks);
        self.history.redo.push(Step { name: step.name, tracks: current });
        self.settle(Vec::new());
        true
    }

    pub fn redo(&mut self) -> bool {
        self.slid = None;
        let Some(step) = self.history.redo.pop() else { return false };
        let current = std::mem::replace(&mut self.tracks, step.tracks);
        self.history.undo.push(Step { name: step.name, tracks: current });
        self.settle(Vec::new());
        true
    }

    pub fn history_len(&self) -> usize {
        self.history.undo.len()
    }

    /// Undo steps, oldest first; the last is undone next.
    pub fn undo_steps(&self) -> &[Step] {
        &self.history.undo
    }

    /// Redo steps; the last is redone next.
    pub fn redo_steps(&self) -> &[Step] {
        &self.history.redo
    }

    /// Caps history at `steps` undo and redo steps and `bytes` of audio that only history
    /// keeps; drops the oldest steps now if needed.
    pub fn set_history_caps(&mut self, steps: usize, bytes: u64) {
        self.history.max_steps = steps;
        self.history.max_bytes = bytes;
        self.settle(Vec::new());
    }

    pub(crate) fn changed(&mut self, name: String, before: Vec<Track>, mut candidates: Vec<ChunkId>) {
        self.slid = None;
        self.history.undo.push(Step { name, tracks: before });
        for s in self.history.redo.drain(..) {
            candidates.extend(chunks_of(&s.tracks));
        }
        self.settle(candidates);
    }

    fn live(&self) -> HashSet<ChunkId> {
        chunks_of(&self.tracks).chain(self.clipboard.map(|t| t.chunk)).collect()
    }

    fn bytes_of(&self, id: ChunkId) -> u64 {
        self.store.frames(id).unwrap_or(0) * FRAME_BYTES as u64
    }

    /// Bytes of audio that only undo and redo keep alive.
    pub fn history_bytes(&self) -> u64 {
        let live = self.live();
        self.history.chunks().iter().filter(|id| !live.contains(id)).map(|&id| self.bytes_of(id)).sum()
    }

    fn settle(&mut self, mut candidates: Vec<ChunkId>) {
        let live = self.live();
        let sizes: HashMap<ChunkId, u64> =
            self.history.chunks().into_iter().map(|id| (id, self.bytes_of(id))).collect();
        let dropped =
            self.history.enforce(|h| h.chunks().iter().filter(|id| !live.contains(id)).map(|id| sizes[id]).sum());
        for s in &dropped {
            candidates.extend(chunks_of(&s.tracks));
        }
        self.collect(candidates);
    }

    /// Deletes candidate chunks nothing refers to any more. A tape in a folder deletes them
    /// only after its next save, so the manifest on disk never names a missing chunk.
    fn collect(&mut self, candidates: Vec<ChunkId>) {
        if candidates.is_empty() {
            return;
        }
        let mut referenced = self.live();
        referenced.extend(self.history.chunks());
        let mut seen = HashSet::new();
        for id in candidates {
            if referenced.contains(&id) || self.doomed.contains(&id) || !seen.insert(id) {
                continue;
            }
            if self.folder.is_some() {
                self.doomed.push(id);
            } else if let Err(e) = self.store.remove(id) {
                self.fault(Some(id), e.to_string());
            }
        }
    }

    /// Chunks waiting to be deleted at the next save.
    pub fn doomed(&self) -> &[ChunkId] {
        &self.doomed
    }

    pub fn last_end(&self, track: usize) -> i64 {
        self.tracks.get(track).and_then(|t| t.takes.last()).map(|t| t.end()).unwrap_or(0)
    }

    /// Bytes of audio referenced by (live takes, live + history + lift buffer).
    pub fn memory(&self) -> (usize, usize) {
        let live: HashSet<ChunkId> = chunks_of(&self.tracks).collect();
        let mut all = live.clone();
        all.extend(self.history.chunks());
        all.extend(self.clipboard.map(|t| t.chunk));
        let sum = |s: &HashSet<ChunkId>| s.iter().map(|&id| self.bytes_of(id) as usize).sum();
        (sum(&live), sum(&all))
    }

    /// Bytes of audio the store keeps in memory.
    pub fn resident_bytes(&self) -> usize {
        self.store.resident_bytes()
    }
}
