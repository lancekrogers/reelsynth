use crate::store::ChunkId;
use crate::tape::Tape;
use crate::track::Take;

/// One piece of the lift buffer: a take from `track`, its start counted from the buffer's start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub track: usize,
    pub take: Take,
}

/// What LIFT took off the tape: one take, the takes under the head on all four tracks, or the
/// stretch between the loop points on one or all tracks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lifted {
    pub parts: Vec<Part>,
    pub len: i64,
}

impl Lifted {
    /// Tracks the parts came from, in order, without repeats.
    pub fn tracks(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.parts.iter().map(|p| p.track).collect();
        v.dedup();
        v
    }

    /// Whether a drop puts each part back on its own track rather than on the chosen one.
    pub fn several_tracks(&self) -> bool {
        self.tracks().len() > 1
    }

    pub fn chunks(&self) -> impl Iterator<Item = ChunkId> + '_ {
        self.parts.iter().map(|p| p.take.chunk)
    }
}

fn track_name(tracks: &[usize]) -> String {
    match tracks {
        [t] => format!("track {}", t + 1),
        _ => "all tracks".into(),
    }
}

impl Tape {
    /// Lifts the take under `pos` into the lift buffer and removes it from the tape.
    pub fn lift(&mut self, track: usize, pos: i64) -> bool {
        let Some(i) = self.tracks.get(track).and_then(|t| t.index_at(pos)) else { return false };
        let before = self.tracks.clone();
        let take = self.tracks[track].takes.remove(i);
        let lifted = Lifted { len: take.len, parts: vec![Part { track, take: Take { start: 0, ..take } }] };
        let old = self.clipboard.replace(lifted);
        let freed = old.iter().flat_map(|l| l.chunks()).collect();
        self.changed(format!("lift on track {}", track + 1), before, freed);
        true
    }

    /// Lifts the take under `pos` on every track that has one, keeping their places relative
    /// to each other. Returns how many tracks gave a take.
    pub fn lift_all(&mut self, pos: i64) -> usize {
        let found: Vec<(usize, usize)> =
            (0..self.tracks.len()).filter_map(|t| self.tracks[t].index_at(pos).map(|i| (t, i))).collect();
        let Some(first) = found.iter().map(|&(t, i)| self.tracks[t].takes[i].start).min() else { return 0 };
        let before = self.tracks.clone();
        let mut parts = Vec::new();
        let mut end = first;
        for &(t, i) in &found {
            let take = self.tracks[t].takes.remove(i);
            end = end.max(take.end());
            parts.push(Part { track: t, take: Take { start: take.start - first, ..take } });
        }
        let old = self.clipboard.replace(Lifted { parts, len: end - first });
        let freed = old.iter().flat_map(|l| l.chunks()).collect();
        self.changed("lift on all tracks".into(), before, freed);
        found.len()
    }

    /// Lifts everything between `a` and `b` on `tracks`, cutting takes at the edges.
    pub fn lift_region(&mut self, tracks: &[usize], a: i64, b: i64) -> bool {
        let (a, b) = (a.min(b).max(0), b.max(a).min(self.capacity));
        if a >= b {
            return false;
        }
        let n = self.tracks.len();
        let tracks: Vec<usize> = tracks.iter().copied().filter(|&t| t < n).collect();
        let mut parts = Vec::new();
        for &t in &tracks {
            self.tracks[t].pieces(a, b, |take, from, to| {
                let s = take.slice(from, to);
                parts.push(Part { track: t, take: Take { start: s.start - a, ..s } });
            });
        }
        if parts.is_empty() {
            return false;
        }
        let before = self.tracks.clone();
        for &t in &tracks {
            self.tracks[t].cut_range(a, b);
        }
        let old = self.clipboard.replace(Lifted { parts, len: b - a });
        let freed = old.iter().flat_map(|l| l.chunks()).collect();
        self.changed(format!("region lift on {}", track_name(&tracks)), before, freed);
        true
    }

    /// What LIFT holds.
    pub fn lifted(&self) -> Option<&Lifted> {
        self.clipboard.as_ref()
    }

    /// Drops the lift buffer at `pos`, replacing what lies under it: a buffer from one track
    /// goes onto `track`, one from several tracks back onto its own tracks. Returns the end of
    /// the drop, where the head goes, so dropping again puts the next copy after it.
    pub fn drop_at(&mut self, track: usize, pos: i64) -> Option<i64> {
        let lifted = self.clipboard.clone()?;
        let end = pos.saturating_add(lifted.len).min(self.capacity);
        if track >= self.tracks.len() || pos < 0 || end <= pos {
            return None;
        }
        let several = lifted.several_tracks();
        let tracks: Vec<usize> = if several { lifted.tracks() } else { vec![track] };
        let before = self.tracks.clone();
        for &t in &tracks {
            self.tracks[t].cut_range(pos, end);
        }
        for p in &lifted.parts {
            let t = if several { p.track } else { track };
            let start = pos + p.take.start;
            let stop = (start + p.take.len).min(end);
            if stop > start {
                let k = Take { start, len: stop - start, ..p.take };
                self.tracks[t].insert(k);
            }
        }
        self.changed(format!("drop on {}", track_name(&tracks)), before, Vec::new());
        Some(end)
    }
}
