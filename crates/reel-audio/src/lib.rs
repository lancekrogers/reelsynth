//! Audio and MIDI device input and output.

mod devices;
mod engine;
mod input;
mod midi;
mod midi_out;
mod null;
mod output;
mod priority;
mod scope;

pub use devices::{DeviceEntry, disambiguate, list_inputs, list_outputs};
pub use engine::{COMMAND_CAPACITY, Engine, Sender, Senders, Status, Timing, engine_pair};
pub use input::{Input, start_input};
pub use midi::{MidiEvent, MidiIn, Parser, list_midi_inputs, open_midi_input};
pub use midi_out::{MidiOut, Sounding, list_midi_outputs, open_midi_output};
pub use null::NullBackend;
pub use output::{AudioError, Output, OutputInfo, OutputOptions, channels_to_open, start_output, write_converted};
pub use priority::{Priority, RT_PRIORITY, raise as raise_priority};
pub use scope::SCOPE_FRAMES;
