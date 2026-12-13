//! Sound model, sequencers, mixer and commands of the instrument.

mod instrument;
mod machine;
pub mod modulation;
pub mod preset;
pub mod samples;
mod slots;
mod sound;
mod stamp;

pub use instrument::{Command, Instrument, MAX_BLOCK, MOD_BLOCK, Render, Voice};
pub use machine::Machine;
pub use preset::{FORMAT_VERSION, PresetError, Presets, Unreadable};
pub use slots::{Bank, SLOTS, Slot, Sounds};
pub use sound::{
    EffectKind, MAX_TIME, ModKind, Module, NAME_LIMIT, Sound, Starting, clean_name, default_params, engine_from_id,
    engine_id,
};
pub use stamp::Stamp;
