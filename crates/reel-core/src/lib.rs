//! Sound model, sequencers, mixer and commands of the instrument.

pub mod bounce;
pub mod click_sync;
pub mod clock;
mod instrument;
pub mod intake;
mod machine;
pub mod midi_out;
pub mod mixdown;
pub mod mixer;
pub mod modulation;
pub mod on_tape;
pub mod outs;
pub mod preset;
pub mod samples;
pub mod seq;
mod slots;
mod sound;
mod stamp;
mod tape_follow;

pub use instrument::{Command, Instrument, MAX_BLOCK, MOD_BLOCK, Render, Voice};
pub use machine::Machine;
pub use preset::{FORMAT_VERSION, Folder, Library, PresetError, Presets, Unreadable, held_in, plain_name};
pub use slots::{Bank, SLOTS, Slot, Sounds};
pub use sound::{
    EffectKind, HIT_ENV, MAX_TIME, ModKind, Module, NAME_LIMIT, Sound, Starting, clean_name, default_params,
    engine_from_id, engine_id,
};
pub use stamp::Stamp;
