//! The four-track tape: takes on a fixed-rate tape axis, varispeed reading and writing,
//! take edits with undo and redo, playback styles, and chunk files on disk.

mod bend;
mod cache;
mod chop;
mod deck;
mod error;
mod held;
mod history;
pub use reel_dsp::interp;
mod lift;
pub mod live;
mod loader;
mod manifest;
pub mod pass;
mod persist;
mod recorder;
mod stems;
pub mod store;
mod style;
mod tape;
mod track;
mod transport;
mod writer;

pub use cache::{BlockCache, CacheConfig, Fault};
pub use deck::{DECK_BLOCK, Deck, READ_AHEAD};
pub use error::TapeError;
pub use history::{DEFAULT_MAX_BYTES, DEFAULT_MAX_STEPS, Step};
pub use lift::{Lifted, Part};
pub use manifest::Manifest;
pub use persist::{LoadReport, MANIFEST_FILE, MAX_TAPES, TapeInfo, Tapes, clean_name};
pub use recorder::{Pass, Recorder, Sink, WRITE_LATENCY, WriteModel};
pub use stems::Stems;
pub use store::{ChunkId, ChunkStore, DiskStore, MemStore};
pub use style::Style;
pub use tape::{MINUTES, RATE, TRACKS, Tape};
pub use track::{Take, Track};
pub use transport::{
    GLIDE, MAX_FRAMES, MAX_SCRUB, MAX_SPEED, MIN_LOOP, MIN_SCRUB, MIN_SPEED, SCRUB_TIME, TapeCmd, Transport, WIND,
    glide, glide_coef,
};
pub use writer::WriterNote;
