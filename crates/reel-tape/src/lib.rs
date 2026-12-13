//! The four-track tape: takes on a fixed-rate tape axis, varispeed reading and writing,
//! take edits with undo and redo, playback styles, and chunk files on disk.

mod cache;
mod deck;
mod error;
mod history;
pub mod interp;
mod manifest;
mod persist;
mod recorder;
pub mod store;
mod style;
mod tape;
mod track;

pub use cache::{BlockCache, CacheConfig, Fault};
pub use deck::{DECK_BLOCK, Deck, READ_AHEAD};
pub use error::TapeError;
pub use history::{DEFAULT_MAX_BYTES, DEFAULT_MAX_STEPS, Step};
pub use manifest::Manifest;
pub use persist::{LoadReport, MANIFEST_FILE, MAX_TAPES, TapeInfo, Tapes, clean_name};
pub use recorder::{Pass, Recorder, WRITE_LATENCY, WriteModel};
pub use store::{ChunkId, ChunkStore, DiskStore, MemStore};
pub use style::Style;
pub use tape::{MINUTES, RATE, TRACKS, Tape};
pub use track::{Take, Track};
