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

/// An open MIDI output fed from the audio callback's ring; closed when dropped.
pub struct MidiOut {
    pub label: String,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for MidiOut {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Opens the port with `id` and sends what arrives on `from` about every millisecond.
pub fn open_midi_output(id: &str, mut from: rtrb::Consumer<[u8; 3]>) -> Result<MidiOut, String> {
    let output = midir::MidiOutput::new(CLIENT).map_err(|e| e.to_string())?;
    let port = output.find_port_by_id(id).ok_or_else(|| "the chosen MIDI output is not connected".to_string())?;
    let label = output.port_name(&port).unwrap_or_else(|_| id.to_string());
    let mut conn = output.connect(&port, "reelsynth-out").map_err(|e| e.kind().to_string())?;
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
        })
        .map_err(|e| e.to_string())?;
    Ok(MidiOut { label, stop, thread: Some(thread) })
}
