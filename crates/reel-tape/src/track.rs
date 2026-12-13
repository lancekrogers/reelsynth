use crate::store::{ChunkId, ChunkStore};
use reel_dsp::Frame;

/// A stretch of tape `start..start + len` that plays chunk frames from `offset` on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Take {
    pub start: i64,
    pub len: i64,
    pub chunk: ChunkId,
    pub offset: i64,
}

impl Take {
    pub fn end(&self) -> i64 {
        self.start + self.len
    }

    pub fn contains(&self, p: i64) -> bool {
        p >= self.start && p < self.end()
    }

    pub(crate) fn slice(&self, from: i64, to: i64) -> Take {
        Take { start: from, len: to - from, chunk: self.chunk, offset: self.offset + (from - self.start) }
    }
}

/// Ordered, non-overlapping takes of one track.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Track {
    pub takes: Vec<Take>,
}

impl Track {
    /// Index of the first take that ends after `p`.
    pub fn first_after(&self, p: i64) -> usize {
        self.takes.partition_point(|t| t.end() <= p)
    }

    /// The take that holds position `p`.
    pub fn index_at(&self, p: i64) -> Option<usize> {
        let i = self.first_after(p);
        self.takes.get(i).filter(|t| t.contains(p)).map(|_| i)
    }

    /// Calls `f(take, from, to)` for each part of a take inside `start..end`, in tape order.
    pub fn pieces(&self, start: i64, end: i64, mut f: impl FnMut(&Take, i64, i64)) {
        let mut i = self.first_after(start);
        while let Some(t) = self.takes.get(i).filter(|t| t.start < end) {
            f(t, t.start.max(start), t.end().min(end));
            i += 1;
        }
    }

    pub(crate) fn cut_range(&mut self, a: i64, b: i64) {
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

    pub(crate) fn insert(&mut self, take: Take) {
        let i = self.takes.partition_point(|t| t.start < take.start);
        self.takes.insert(i, take);
    }

    /// Reads frames `start..start + out.len()` straight from the store, silence where there is
    /// no take. The first failing chunk is returned after the rest has been read.
    pub fn read_range(
        &self,
        store: &dyn ChunkStore,
        start: i64,
        out: &mut [Frame],
    ) -> Result<(), (ChunkId, std::io::Error)> {
        out.fill([0.0; 2]);
        let mut first_err = None;
        self.pieces(start, start + out.len() as i64, |t, a, b| {
            let dst = &mut out[(a - start) as usize..(b - start) as usize];
            let err = match store.read(t.chunk, (t.offset + a - t.start) as u64, dst) {
                Ok(n) if n < dst.len() => Some(short(t.chunk, n, dst.len())),
                Err(e) => Some(e),
                Ok(_) => None,
            };
            if let Some(e) = err {
                first_err.get_or_insert((t.chunk, e));
            }
        });
        first_err.map_or(Ok(()), Err)
    }
}

pub(crate) fn short(id: ChunkId, got: usize, want: usize) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::UnexpectedEof,
        format!("chunk {} is short: {got} of {want} frames present", id.0),
    )
}
