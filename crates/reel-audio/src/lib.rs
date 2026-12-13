//! Audio and MIDI device input and output.

mod devices;
mod engine;
mod input;
mod midi;
mod midi_out;
mod null;
mod output;

pub use devices::{DeviceEntry, disambiguate, list_inputs, list_outputs};
pub use engine::{COMMAND_CAPACITY, Engine, Sender, Senders, Status, engine_pair};
pub use input::{Input, start_input};
pub use midi::{MidiEvent, MidiIn, Parser, list_midi_inputs, open_midi_input};
pub use midi_out::{MidiOut, list_midi_outputs, open_midi_output};
pub use null::NullBackend;
pub use output::{AudioError, Output, OutputInfo, OutputOptions, start_output, write_converted};
