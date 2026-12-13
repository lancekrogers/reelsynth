//! The four-track tape: takes on a fixed-rate tape axis, varispeed reading and writing,
//! take edits with undo, and playback styles.

pub mod interp;
mod style;
mod tape;

pub use style::Style;
pub use tape::{Chunk, MINUTES, RATE, TRACKS, Take, Tape, Track, WriteModel};
