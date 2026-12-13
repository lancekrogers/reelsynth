use crate::store::{ChunkId, ChunkStore, FRAME_BYTES};
use crate::track::Track;
use reel_dsp::Frame;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheConfig {
    /// Frames per block.
    pub block_frames: usize,
    pub slots: usize,
}

impl Default for CacheConfig {
    /// 96 blocks of 4096 frames: 3 MB, enough for four tracks reading ahead at speed 4.
    fn default() -> Self {
        CacheConfig { block_frames: 4096, slots: 96 }
    }
}

impl CacheConfig {
    pub fn bytes(&self) -> usize {
        self.block_frames * self.slots * FRAME_BYTES
    }
}

/// Something that went wrong with stored audio. Reported once per chunk (or per message
/// when no chunk is involved).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub chunk: Option<ChunkId>,
    pub message: String,
}

pub(crate) fn note_fault(faults: &mut Vec<Fault>, chunk: Option<ChunkId>, message: String) {
    let seen = faults.iter().any(|f| match chunk {
        Some(_) => f.chunk == chunk,
        None => f.chunk.is_none() && f.message == message,
    });
    if !seen {
        faults.push(Fault { chunk, message });
    }
}

/// A zeroed block buffer.
pub fn block_buf(frames: usize) -> Box<[Frame]> {
    vec![[0.0; 2]; frames].into_boxed_slice()
}

/// Fixed-size blocks of chunk audio. Blocks are loaded only by `want` (which does I/O and is
/// meant for a thread other than the audio callback); `copy` only reads what is resident and
/// plays silence for anything else, counting a miss.
pub struct BlockCache {
    block: usize,
    keys: Vec<Option<(ChunkId, u64)>>,
    stamps: Vec<u64>,
    data: Vec<Box<[Frame]>>,
    round: u64,
    hint: Cell<usize>,
    misses: Cell<u64>,
    loads: u64,
    faults: Vec<Fault>,
}

impl BlockCache {
    pub fn new(config: CacheConfig) -> Self {
        let (block, slots) = (config.block_frames.max(1), config.slots.max(1));
        BlockCache {
            block,
            keys: vec![None; slots],
            stamps: vec![0; slots],
            data: (0..slots).map(|_| block_buf(block)).collect(),
            round: 0,
            hint: Cell::new(0),
            misses: Cell::new(0),
            loads: 0,
            faults: Vec::new(),
        }
    }

    pub fn capacity_bytes(&self) -> usize {
        self.data.len() * self.block * FRAME_BYTES
    }

    pub fn slots(&self) -> usize {
        self.keys.len()
    }

    pub fn block_frames(&self) -> usize {
        self.block
    }

    /// Puts a block loaded elsewhere into `slot` and hands back the buffer it replaces, so
    /// nothing is freed by the caller. A buffer of the wrong size is handed straight back.
    pub fn install(&mut self, slot: usize, key: (ChunkId, u64), buf: Box<[Frame]>) -> Box<[Frame]> {
        if slot >= self.keys.len() || buf.len() != self.block {
            return buf;
        }
        self.keys[slot] = Some(key);
        self.hint.set(slot);
        std::mem::replace(&mut self.data[slot], buf)
    }

    /// Forgets every block (another tape's chunk ids may mean other audio).
    pub fn clear(&mut self) {
        self.keys.fill(None);
        self.stamps.fill(0);
    }

    pub fn resident_bytes(&self) -> usize {
        self.keys.iter().filter(|k| k.is_some()).count() * self.block * FRAME_BYTES
    }

    pub fn misses(&self) -> u64 {
        self.misses.get()
    }

    pub fn loads(&self) -> u64 {
        self.loads
    }

    pub fn faults(&self) -> &[Fault] {
        &self.faults
    }

    pub(crate) fn note(&mut self, chunk: Option<ChunkId>, message: &str) {
        note_fault(&mut self.faults, chunk, message.to_string());
    }

    pub fn take_faults(&mut self) -> Vec<Fault> {
        std::mem::take(&mut self.faults)
    }

    /// Starts a new prefetch pass: blocks wanted in this pass are not evicted by it.
    pub fn begin(&mut self) {
        self.round += 1;
    }

    fn find(&self, key: (ChunkId, u64)) -> Option<usize> {
        let h = self.hint.get();
        if self.keys.get(h) == Some(&Some(key)) {
            return Some(h);
        }
        let i = self.keys.iter().position(|k| *k == Some(key))?;
        self.hint.set(i);
        Some(i)
    }

    /// Makes block `index` of `chunk` resident. Returns false when every slot is already
    /// wanted in this pass.
    pub fn want(&mut self, store: &dyn ChunkStore, chunk: ChunkId, index: u64) -> bool {
        let key = (chunk, index);
        if let Some(i) = self.find(key) {
            self.stamps[i] = self.round;
            return true;
        }
        let victim = (0..self.keys.len())
            .filter(|&i| self.keys[i].is_none() || self.stamps[i] < self.round)
            .min_by_key(|&i| (self.keys[i].is_some(), self.stamps[i]));
        let Some(i) = victim else { return false };
        let start = index * self.block as u64;
        let buf = &mut self.data[i][..];
        match store.frames(chunk) {
            Err(e) => {
                buf.fill([0.0; 2]);
                note_fault(&mut self.faults, Some(chunk), e.to_string());
            }
            Ok(declared) => {
                let want = declared.saturating_sub(start).min(self.block as u64) as usize;
                match store.read(chunk, start, buf) {
                    Err(e) => {
                        buf.fill([0.0; 2]);
                        note_fault(&mut self.faults, Some(chunk), e.to_string());
                    }
                    Ok(n) if n < want || want == 0 => {
                        let msg =
                            format!("chunk {} holds fewer frames than its takes use (block at frame {start})", chunk.0);
                        note_fault(&mut self.faults, Some(chunk), msg);
                    }
                    Ok(_) => {}
                }
            }
        }
        self.keys[i] = Some(key);
        self.stamps[i] = self.round;
        self.loads += 1;
        true
    }

    /// Wants every block that the takes of `track` use inside `lo..hi`, in the direction of
    /// travel. Returns false if some block found no slot.
    pub fn want_range(&mut self, store: &dyn ChunkStore, track: &Track, lo: i64, hi: i64, forward: bool) -> bool {
        let i0 = track.first_after(lo);
        let i1 = track.takes.partition_point(|t| t.start < hi).max(i0);
        let b = self.block as i64;
        let mut ok = true;
        for k in 0..i1 - i0 {
            let t = track.takes[if forward { i0 + k } else { i1 - 1 - k }];
            let (a, e) = (t.start.max(lo), t.end().min(hi));
            if a >= e {
                continue;
            }
            let (o0, o1) = (t.offset + a - t.start, t.offset + e - t.start - 1);
            let (b0, b1) = (o0.max(0) / b, o1.max(0) / b);
            for j in 0..=(b1 - b0) {
                let idx = if forward { b0 + j } else { b1 - j };
                ok &= self.want(store, t.chunk, idx as u64);
            }
        }
        ok
    }

    /// Copies resident frames of `chunk` from `offset`; silence (and a miss) where a block is
    /// not resident.
    pub fn copy(&self, chunk: ChunkId, offset: i64, out: &mut [Frame]) {
        let b = self.block as i64;
        let mut done = 0usize;
        while done < out.len() {
            let pos = offset + done as i64;
            if pos < 0 {
                let n = ((-pos) as usize).min(out.len() - done);
                out[done..done + n].fill([0.0; 2]);
                done += n;
                continue;
            }
            let (index, within) = (pos / b, (pos % b) as usize);
            let n = (self.block - within).min(out.len() - done);
            match self.find((chunk, index as u64)) {
                Some(i) => out[done..done + n].copy_from_slice(&self.data[i][within..within + n]),
                None => {
                    out[done..done + n].fill([0.0; 2]);
                    self.misses.set(self.misses.get() + 1);
                }
            }
            done += n;
        }
    }
}
