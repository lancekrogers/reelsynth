//! The instrument's surface as a model: state, actions, the coach line, the MENU sheet and the
//! lists. Nothing here draws or opens a device.

pub mod browser;
mod coach;
mod controllers;
pub mod ease;
pub mod export;
mod hardware;
pub mod intake;
pub mod learn;
mod lists;
mod menu;
mod midi;
pub mod mixdown;
pub mod mixer;
mod model;
pub mod modulators;
mod modules;
pub mod naming;
mod oscillators;
mod params;
pub mod record;
mod sampler;
mod sampling;
mod screens;
pub mod sequencer;
pub mod settings_page;
mod takeover;
pub mod tape;
mod tape_keys;
pub mod tempo;
mod types;
mod view;
mod wave;

pub use coach::line as coach_line;
pub use lists::ListRow;
pub use menu::{Cmd, entries as menu_entries, run as run_cmd};
pub use model::{ENCODER_CCS, Model, OCTAVES, SAVE_DELAY, SAVE_HOLD, SOFTEST, TouchVelocity, note_name};
pub use params::{Param, fm_ratio};
pub use screens::{Encoder, Slot};
pub use sequencer::SeqView;
pub use takeover::{Knob, Takeover};
pub use tempo::TempoView;
pub use types::{Action, Chooser, Control, EXTRA, Hue, Mode, Overlay, RowAction, Skin, Source, TRANSPORT, VOLUME};
pub use view::{Light, ListView, View};
pub use wave::WaveView;
