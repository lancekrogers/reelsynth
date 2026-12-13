use crate::deck::READ_AHEAD;
use crate::interp::Reader;
use crate::live::{FromAudio, LiveStatus, ToAudio, ToWorkers};
use crate::store::{ChunkId, ChunkStore};
use crate::track::Track;
use reel_dsp::Frame;
use std::sync::{Arc, mpsc};

/// Reads the blocks the head needs next and hands them to the callback with the slot each
/// goes in. It keeps its own copy of which block each callback slot holds, so the callback
/// only swaps buffers. New take lists reach the callback after their blocks near the head do.
pub struct Loader {
    rx: mpsc::Receiver<ToWorkers>,
    tx: rtrb::Producer<ToAudio>,
    back: rtrb::Consumer<FromAudio>,
    status: Arc<LiveStatus>,
    store: Option<Arc<dyn ChunkStore>>,
    tracks: Arc<Vec<Track>>,
    pending: Option<Arc<Vec<Track>>>,
    seek: Option<f64>,
    capacity: i64,
    keys: Vec<Option<(ChunkId, u64)>>,
    stamps: Vec<u64>,
    round: u64,
    block: usize,
    spare: Vec<Box<[Frame]>>,
    clear: bool,
    alive: bool,
    margin: i64,
}

enum Want {
    Ready,
    Loaded,
    NoRoom,
    Busy,
}

impl Loader {
    pub(crate) fn new(
        rx: mpsc::Receiver<ToWorkers>,
        tx: rtrb::Producer<ToAudio>,
        back: rtrb::Consumer<FromAudio>,
        status: Arc<LiveStatus>,
        slots: usize,
        block: usize,
        spare: Vec<Box<[Frame]>>,
    ) -> Loader {
        Loader {
            rx,
            tx,
            back,
            status,
            store: None,
            tracks: Arc::new(Vec::new()),
            pending: None,
            seek: None,
            capacity: 0,
            keys: vec![None; slots],
            stamps: vec![0; slots],
            round: 0,
            block,
            spare,
            clear: false,
            alive: true,
            margin: Reader::new().reach() + 2,
        }
    }

    /// False once the panel's end of the link is gone.
    pub fn alive(&self) -> bool {
        self.alive
    }

    /// Blocks the callback will hold once it has taken what was sent.
    pub fn resident(&self) -> usize {
        self.keys.iter().filter(|k| k.is_some()).count()
    }

    /// One round: take back freed buffers, read messages, load what the head needs, forward
    /// new take lists and seeks. Returns whether anything was done.
    pub fn step(&mut self) -> bool {
        let mut work = false;
        while let Ok(m) = self.back.pop() {
            work = true;
            if let FromAudio::Buf(b) = m {
                self.spare.push(b);
            }
        }
        loop {
            match self.rx.try_recv() {
                Ok(ToWorkers::Tape { store, tracks, capacity, .. }) => {
                    self.store = Some(store);
                    self.capacity = capacity;
                    self.pending = Some(tracks);
                    self.keys.fill(None);
                    self.tracks = Arc::new(Vec::new());
                    self.clear = true;
                }
                Ok(ToWorkers::Tracks(t)) => self.pending = Some(t),
                Ok(ToWorkers::Seek(p)) => self.seek = Some(p),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.alive = false;
                    break;
                }
            }
            work = true;
        }
        if self.clear {
            if self.tx.slots() < 2 {
                return true;
            }
            let _ = self.tx.push(ToAudio::Tracks { tracks: self.tracks.clone(), capacity: self.capacity });
            let _ = self.tx.push(ToAudio::Clear);
            self.clear = false;
        }
        let complete = self.plan();
        if let Some(p) = self.seek
            && complete
            && self.tx.push(ToAudio::Seek(p)).is_ok()
        {
            self.seek = None;
            work = true;
        }
        if complete && let Some(t) = self.pending.take() {
            match self.tx.push(ToAudio::Tracks { tracks: t.clone(), capacity: self.capacity }) {
                Ok(()) => {
                    self.tracks = t;
                    work = true;
                }
                Err(_) => self.pending = Some(t),
            }
        }
        work
    }

    /// Tape ranges to keep loaded: around the head (ahead in the direction of travel, both
    /// ways when still), around a pending seek, and the start of the loop.
    fn windows(&self) -> [(i64, i64); 3] {
        let (m, ra) = (self.margin, READ_AHEAD);
        let h = self.status.head().clamp(-2.0, self.capacity as f64).floor() as i64;
        let v = self.status.motion();
        let around = |h: i64, v: f64| {
            if v > 1e-3 {
                (h - m, h + ra + m)
            } else if v < -1e-3 {
                (h - ra - m, h + m)
            } else {
                (h - ra / 2 - m, h + ra / 2 + m)
            }
        };
        let seek = self.seek.map_or((0, 0), |p| around(p.floor() as i64, 0.0));
        let lp = match self.status.loop_points() {
            (Some(a), Some(b), true) if a < b && v >= 0.0 => (a - m, a + ra + m),
            (Some(a), Some(b), true) if a < b => (b - ra - m, b + m),
            _ => (0, 0),
        };
        [around(h, v), seek, lp]
    }

    /// Loads the blocks around the head and a pending seek, then the loop start with what
    /// room is left. False only while the ring to the callback is full; blocks that do not fit
    /// in the cache are skipped (they play as misses) rather than holding everything up.
    fn plan(&mut self) -> bool {
        let Some(store) = self.store.clone() else { return true };
        self.round += 1;
        let lists: Vec<Arc<Vec<Track>>> = self.pending.iter().cloned().chain([self.tracks.clone()]).collect();
        for (lo, hi) in self.windows() {
            if lo >= hi {
                continue;
            }
            for list in &lists {
                for tr in list.iter() {
                    if !self.want_range(&*store, tr, lo, hi) {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn want_range(&mut self, store: &dyn ChunkStore, track: &Track, lo: i64, hi: i64) -> bool {
        let b = self.block as i64;
        let mut ok = true;
        track.pieces(lo, hi, |t, a, e| {
            if !ok {
                return;
            }
            let (o0, o1) = (t.offset + a - t.start, t.offset + e - t.start - 1);
            for idx in o0.max(0) / b..=o1.max(0) / b {
                match self.want(store, t.chunk, idx as u64) {
                    Want::Ready | Want::Loaded | Want::NoRoom => {}
                    Want::Busy => {
                        ok = false;
                        return;
                    }
                }
            }
        });
        ok
    }

    fn want(&mut self, store: &dyn ChunkStore, chunk: ChunkId, index: u64) -> Want {
        let key = (chunk, index);
        if let Some(i) = self.keys.iter().position(|k| *k == Some(key)) {
            self.stamps[i] = self.round;
            return Want::Ready;
        }
        let victim = (0..self.keys.len())
            .filter(|&i| self.keys[i].is_none() || self.stamps[i] < self.round)
            .min_by_key(|&i| (self.keys[i].is_some(), self.stamps[i]));
        let Some(slot) = victim else { return Want::NoRoom };
        let Some(mut buf) = self.spare.pop() else { return Want::Busy };
        self.read(store, chunk, index, &mut buf);
        match self.tx.push(ToAudio::Install { slot, key, buf }) {
            Ok(()) => {
                self.keys[slot] = Some(key);
                self.stamps[slot] = self.round;
                self.status.loads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                Want::Loaded
            }
            Err(rtrb::PushError::Full(ToAudio::Install { buf, .. })) => {
                self.spare.push(buf);
                Want::Busy
            }
            Err(_) => Want::Busy,
        }
    }

    fn read(&self, store: &dyn ChunkStore, chunk: ChunkId, index: u64, buf: &mut [Frame]) {
        let start = index * self.block as u64;
        match store.frames(chunk) {
            Err(e) => {
                buf.fill([0.0; 2]);
                self.status.fault(Some(chunk), e.to_string());
            }
            Ok(declared) => {
                let want = declared.saturating_sub(start).min(self.block as u64) as usize;
                match store.read(chunk, start, buf) {
                    Err(e) => {
                        buf.fill([0.0; 2]);
                        self.status.fault(Some(chunk), e.to_string());
                    }
                    Ok(n) if n < want || want == 0 => {
                        let msg =
                            format!("chunk {} holds fewer frames than its takes use (block at frame {start})", chunk.0);
                        self.status.fault(Some(chunk), msg);
                    }
                    Ok(_) => {}
                }
            }
        }
    }
}
