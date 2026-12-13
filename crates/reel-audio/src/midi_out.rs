//! MIDI output: the notes the instrument plays, sent on to a port the user chose.

use crate::DeviceEntry;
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

type Ring = rtrb::Consumer<[u8; 3]>;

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
            while !flag.load(Ordering::Relaxed) {
                while let Ok(m) = from.pop() {
                    let _ = conn.send(&m);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            let _ = conn.send(&[0xB0, 123, 0]);
            from
        })
        .map_err(|e| e.to_string());
    match thread {
        Ok(t) => Ok(MidiOut { label, stop, thread: Some(t) }),
        Err(e) => Err((e, rtrb::RingBuffer::new(1).1)),
    }
}
