//! What a tablet's own shell (`reel-mobile`) does for the panel that a computer does by itself
//! or has no need of: asking for the microphone, the system's file picker and its share sheet.

use reel_audio::DeviceEntry;
use std::path::PathBuf;

/// Whether the app may use the microphone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Record {
    #[default]
    Allowed,
    /// The person has not answered yet.
    Asking,
    Refused,
}

pub trait System {
    /// Whether the app may record. With `ask`, the system puts the question if it never has.
    fn may_record(&self, ask: bool) -> Record;
    /// Where the microphone is turned on once it was refused.
    fn where_to_allow(&self) -> &'static str;
    /// The sound inputs there are, the one to use first.
    fn inputs(&self) -> Vec<DeviceEntry>;
    /// Shows the system's file picker for sound files.
    fn pick_audio(&self) -> Result<(), String>;
    /// Copies of the files picked since the last call; they are the panel's to keep or delete.
    fn picked(&self) -> Vec<PathBuf>;
    /// Shows the system's share sheet for `files`.
    fn share(&self, files: &[PathBuf]) -> Result<(), String>;
}
