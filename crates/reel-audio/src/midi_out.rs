//! MIDI output: the notes the instrument plays, sent on to a port the user chose.

use crate::DeviceEntry;
use reel_core::midi_out::{CONTINUE, Message, START, STOP, wire};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

const CLIENT: &str = "reelsynth";

/// The MIDI output ports, with their stable ids. Lists only; opens nothing.
pub fn list_midi_outputs() -> Result<Vec<DeviceEntry>, String> {
    let output = midir::MidiOutput::new(CLIENT).map_err(|e| e.to_string())?;
    let mut out: Vec<DeviceEntry> = output
        .ports()
        .iter()
        .filter_map(|p| {
            let name = output.port_name(p).ok()?;
            Some(DeviceEntry { id: p.id(), label: name, detail: String::new(), channels: 0 })
        })
        .collect();
    crate::devices::disambiguate(&mut out);
    Ok(out)
}

type Ring = rtrb::Consumer<Message>;

/// What a port has been sent and not yet been told to end.
#[derive(Default)]
pub struct Sounding {
    notes: [u128; 16],
    used: [bool; 16],
    running: bool,
}

impl Sounding {
    pub fn sent(&mut self, m: &Message) {
        let c = (m[0] & 0x0F) as usize;
        let bit = 1u128 << (m[1] & 0x7F);
        match m[0] {
            START | CONTINUE => self.running = true,
            STOP => self.running = false,
            0x90..=0x9F if m[2] > 0 => {
                self.notes[c] |= bit;
                self.used[c] = true;
            }
            0x80..=0x9F => self.notes[c] &= !bit,
            0xB0..=0xBF if m[1] == 123 => self.notes[c] = 0,
            _ => {}
        }
    }

    /// Ends all of it through `send`, for when the port is about to close.
    pub fn close(&mut self, mut send: impl FnMut(Message)) {
        if std::mem::take(&mut self.running) {
            send([STOP, 0, 0]);
        }
        for (c, notes) in self.notes.iter_mut().enumerate() {
            let mut left = std::mem::take(notes);
            while left != 0 {
                send([0x80 | c as u8, left.trailing_zeros() as u8, 0]);
                left &= left - 1;
            }
        }
        self.used[0] |= !self.used.contains(&true);
        for c in (0..16).filter(|c| self.used[*c]) {
            send([0xB0 | c as u8, 123, 0]);
        }
        self.used = [false; 16];
    }
}

/// An open MIDI output fed from the audio callback's ring; closed when dropped.
pub struct MidiOut {
    pub label: String,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Ring>>,
}

impl MidiOut {
    /// Closes the port and hands back the ring, so another port can be fed from it.
    pub fn close(mut self) -> Option<Ring> {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.take().and_then(|t| t.join().ok())
    }
}

impl Drop for MidiOut {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Opens the port with `id` and sends what arrives on `from` about every millisecond. On
/// failure the ring comes back with the reason.
pub fn open_midi_output(id: &str, mut from: Ring) -> Result<MidiOut, (String, Ring)> {
    let output = match midir::MidiOutput::new(CLIENT) {
        Ok(o) => o,
        Err(e) => return Err((e.to_string(), from)),
    };
    let Some(port) = output.find_port_by_id(id) else {
        return Err(("the chosen MIDI output is not connected".into(), from));
    };
    let label = output.port_name(&port).unwrap_or_else(|_| id.to_string());
    let mut conn = match output.connect(&port, "reelsynth-out") {
        Ok(c) => c,
        Err(e) => return Err((e.kind().to_string(), from)),
    };
    while from.pop().is_ok() {}
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let thread = std::thread::Builder::new()
        .name("reelsynth-midi-out".into())
        .spawn(move || {
            let mut sounding = Sounding::default();
            while !flag.load(Ordering::Relaxed) {
                while let Ok(m) = from.pop() {
                    let _ = conn.send(wire(&m));
                    sounding.sent(&m);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            sounding.close(|m| {
                let _ = conn.send(wire(&m));
            });
            from
        })
        .map_err(|e| e.to_string());
    match thread {
        Ok(t) => Ok(MidiOut { label, stop, thread: Some(t) }),
        Err(e) => Err((e, rtrb::RingBuffer::new(1).1)),
    }
}
