use crate::devices::DeviceEntry;

/// One parsed message. Channels are 0-15; data values are 0-127.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiEvent {
    NoteOn {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    /// Also a Note On with velocity 0, as the MIDI standard defines it.
    NoteOff {
        channel: u8,
        note: u8,
    },
    ControlChange {
        channel: u8,
        controller: u8,
        value: u8,
    },
    /// 14 bits, centre 8192.
    PitchBend {
        channel: u8,
        value: u16,
    },
    /// Clock pulse, 24 to the beat.
    Clock,
    Start,
    Continue,
    Stop,
    /// Sixteenth steps from the song's start.
    SongPosition(u16),
    Program {
        channel: u8,
        program: u8,
    },
    /// How hard the keys of a channel are pressed.
    Pressure {
        channel: u8,
        value: u8,
    },
    /// How hard one key is pressed.
    KeyPressure {
        channel: u8,
        note: u8,
        value: u8,
    },
}

impl MidiEvent {
    /// Pitch bend as -1 to 1, centre 0.
    pub fn bend_amount(value: u16) -> f32 {
        ((value.min(16383) as f32 - 8192.0) / 8191.0).clamp(-1.0, 1.0)
    }
}

/// Streaming parser: running status, real-time bytes inside messages, and SysEx and system
/// common messages but the song position skipped. Any byte sequence is accepted; nothing panics.
#[derive(Debug, Clone, Default)]
pub struct Parser {
    status: Option<u8>,
    data: [u8; 2],
    len: u8,
    in_sysex: bool,
}

fn data_len(status: u8) -> u8 {
    match status & 0xF0 {
        0xC0 | 0xD0 => 1,
        _ => 2,
    }
}

impl Parser {
    pub fn push(&mut self, byte: u8) -> Option<MidiEvent> {
        if byte >= 0xF8 {
            return match byte {
                0xF8 => Some(MidiEvent::Clock),
                0xFA => Some(MidiEvent::Start),
                0xFB => Some(MidiEvent::Continue),
                0xFC => Some(MidiEvent::Stop),
                0xFF => {
                    *self = Parser::default();
                    None
                }
                _ => None,
            };
        }
        if byte >= 0xF0 {
            self.status = (byte == 0xF2).then_some(byte);
            self.len = 0;
            self.in_sysex = byte == 0xF0;
            return None;
        }
        if byte >= 0x80 {
            self.status = Some(byte);
            self.len = 0;
            self.in_sysex = false;
            return None;
        }
        if self.in_sysex {
            return None;
        }
        let status = self.status?;
        self.data[self.len as usize] = byte;
        self.len += 1;
        if self.len < data_len(status) {
            return None;
        }
        self.len = 0;
        let channel = status & 0x0F;
        let [a, b] = self.data;
        if status == 0xF2 {
            self.status = None;
            return Some(MidiEvent::SongPosition(a as u16 | (b as u16) << 7));
        }
        Some(match status & 0xF0 {
            0x80 => MidiEvent::NoteOff { channel, note: a },
            0x90 if b == 0 => MidiEvent::NoteOff { channel, note: a },
            0x90 => MidiEvent::NoteOn { channel, note: a, velocity: b },
            0xB0 => MidiEvent::ControlChange { channel, controller: a, value: b },
            0xE0 => MidiEvent::PitchBend { channel, value: a as u16 | (b as u16) << 7 },
            0xC0 => MidiEvent::Program { channel, program: a },
            0xD0 => MidiEvent::Pressure { channel, value: a },
            _ => MidiEvent::KeyPressure { channel, note: a, value: b },
        })
    }

    /// Feeds a run of bytes, calling `f` for each complete message in order.
    pub fn feed(&mut self, bytes: &[u8], mut f: impl FnMut(MidiEvent)) {
        for &b in bytes {
            if let Some(e) = self.push(b) {
                f(e);
            }
        }
    }
}

const CLIENT: &str = "reelsynth";

fn client() -> Result<midir::MidiInput, String> {
    let mut input = midir::MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
    input.ignore(midir::Ignore::Sysex | midir::Ignore::ActiveSense);
    Ok(input)
}

/// The MIDI input ports, with their stable ids. Lists only; opens nothing.
pub fn list_midi_inputs() -> Result<Vec<DeviceEntry>, String> {
    let input = client()?;
    let mut out: Vec<DeviceEntry> = input
        .ports()
        .iter()
        .filter_map(|p| {
            let name = input.port_name(p).ok()?;
            Some(DeviceEntry { id: p.id(), label: name, detail: String::new(), channels: 0 })
        })
        .collect();
    crate::devices::disambiguate(&mut out);
    Ok(out)
}

/// An open MIDI input; closed when dropped.
pub struct MidiIn {
    _conn: midir::MidiInputConnection<()>,
    pub label: String,
}

/// Opens the port with `id` and calls `on_event` on the MIDI thread for every message, with the
/// microseconds the system stamps it with.
pub fn open_midi_input(id: &str, mut on_event: impl FnMut(u64, MidiEvent) + Send + 'static) -> Result<MidiIn, String> {
    let input = client()?;
    let port = input.find_port_by_id(id).ok_or_else(|| "the chosen MIDI input is not connected".to_string())?;
    let label = input.port_name(&port).unwrap_or_else(|_| id.to_string());
    let mut parser = Parser::default();
    let conn = input
        .connect(&port, "reelsynth-in", move |at, bytes, _| parser.feed(bytes, |e| on_event(at, e)), ())
        .map_err(|e| e.kind().to_string())?;
    Ok(MidiIn { _conn: conn, label })
}
