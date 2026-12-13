use crate::store::ChunkId;
use crate::track::{Take, Track};
use std::collections::HashSet;

pub const DEFAULT_MAX_STEPS: usize = 64;
pub const DEFAULT_MAX_BYTES: u64 = 1 << 30;

/// The take lists as they were before a change, named after the change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub name: String,
    pub tracks: Vec<Track>,
}

/// Undo and redo stacks of take-list snapshots. No audio is copied: steps hold chunk ids.
/// Both stacks count toward `max_steps`; `max_bytes` caps the audio that only history keeps
/// alive. The oldest undo steps go first, then the farthest redo steps.
#[derive(Clone, Debug)]
pub struct History {
    pub undo: Vec<Step>,
    pub redo: Vec<Step>,
    pub max_steps: usize,
    pub max_bytes: u64,
}

impl Default for History {
    fn default() -> Self {
        History { undo: Vec::new(), redo: Vec::new(), max_steps: DEFAULT_MAX_STEPS, max_bytes: DEFAULT_MAX_BYTES }
    }
}

pub(crate) fn chunks_of<'a>(tracks: &'a [Track]) -> impl Iterator<Item = ChunkId> + 'a {
    tracks.iter().flat_map(|t| t.takes.iter().map(|k: &Take| k.chunk))
}

impl History {
    pub(crate) fn steps(&self) -> impl Iterator<Item = &Step> {
        self.undo.iter().chain(self.redo.iter())
    }

    /// Chunk ids referenced by any step.
    pub(crate) fn chunks(&self) -> HashSet<ChunkId> {
        self.steps().flat_map(|s| chunks_of(&s.tracks)).collect()
    }

    /// Drops steps until both caps hold. `bytes` gives the audio held only by history for
    /// the current stacks. Returns the dropped steps.
    pub(crate) fn enforce(&mut self, mut bytes: impl FnMut(&History) -> u64) -> Vec<Step> {
        let mut dropped = Vec::new();
        loop {
            let over = self.undo.len() + self.redo.len() > self.max_steps || bytes(self) > self.max_bytes;
            if !over {
                break;
            }
            if !self.undo.is_empty() {
                dropped.push(self.undo.remove(0));
            } else if !self.redo.is_empty() {
                dropped.push(self.redo.remove(0));
            } else {
                break;
            }
        }
        dropped
    }
}
