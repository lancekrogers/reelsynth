//! The devices behind the panel: audio output, device lists and MIDI input. The panel talks to
//! them only through [`Host`]; the app uses [`DeviceHost`], tests use [`FakeHost`].

use reel_audio::{DeviceEntry, MidiEvent, NullBackend, OutputInfo, OutputOptions, Sender, Senders};
use reel_core::{Command, Machine};
use reel_tape::WriterNote;
use reel_tape::live::{LiveConfig, LivePanel, Threads, Workers, link};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceLists {
    pub outputs: Vec<DeviceEntry>,
    pub inputs: Vec<DeviceEntry>,
    pub midi: Vec<DeviceEntry>,
    /// Why a list could not be read, if one could not.
    pub problems: Vec<String>,
}

pub trait Host {
    fn list(&mut self) -> DeviceLists;
    /// Opens the output, closing any open one first.
    fn open_output(&mut self, opts: &OutputOptions) -> Result<OutputInfo, String>;
    fn close_output(&mut self);
    /// Opens the MIDI input with `id`, closing any open one first; returns its name. With a
    /// channel (0 to 15), messages on other channels are ignored.
    fn open_midi(&mut self, id: &str, channel: Option<u8>) -> Result<String, String>;
    fn close_midi(&mut self);
    /// Sends a command to the instrument; false when no output is open or the queue is full.
    fn send(&mut self, cmd: Command) -> bool;
    /// MIDI messages that arrived since the last call. Notes and bend have already been
    /// played; the panel shows them and takes controllers.
    fn take_midi(&mut self) -> Vec<MidiEvent>;
    /// The loudest output sample since the last call.
    fn peak(&mut self) -> f32;
    /// The panel's end of the tape link of the open output.
    fn tape(&self) -> Option<Rc<LivePanel>>;
    /// What the tape writer finished while the last output closed.
    fn leftover_notes(&mut self) -> Vec<WriterNote>;
}

/// Whether a message is on the chosen channel (every channel when none is chosen).
pub fn on_channel(e: &MidiEvent, channel: Option<u8>) -> bool {
    let c = match e {
        MidiEvent::NoteOn { channel, .. }
        | MidiEvent::NoteOff { channel, .. }
        | MidiEvent::ControlChange { channel, .. }
        | MidiEvent::PitchBend { channel, .. } => *channel,
        MidiEvent::Other => return false,
    };
    channel.is_none_or(|want| want == c)
}

/// What the MIDI thread plays at once, without waiting for the panel.
pub fn midi_command(e: MidiEvent) -> Option<Command> {
    match e {
        MidiEvent::NoteOn { note, velocity, .. } => {
            Some(Command::NoteOn { note: note.min(127), velocity: velocity as f32 / 127.0 })
        }
        MidiEvent::NoteOff { note, .. } => Some(Command::NoteOff { note }),
        MidiEvent::PitchBend { value, .. } => Some(Command::Bend(MidiEvent::bend_amount(value))),
        _ => None,
    }
}

/// The computer's audio and MIDI devices.
#[derive(Default)]
pub struct DeviceHost {
    output: Option<reel_audio::Output>,
    ui: Option<Sender<Command>>,
    aux: Arc<Mutex<Option<Sender<Command>>>>,
    midi: Option<reel_audio::MidiIn>,
    seen: Option<rtrb::Consumer<MidiEvent>>,
    live: Option<Rc<LivePanel>>,
    threads: Option<Threads>,
    leftover: Vec<WriterNote>,
    /// The sound playing, sent again to a newly opened output.
    pub last_sound: Option<Command>,
}

impl Host for DeviceHost {
    fn list(&mut self) -> DeviceLists {
        let mut lists = DeviceLists::default();
        match reel_audio::list_outputs() {
            Ok(v) => lists.outputs = v,
            Err(e) => lists.problems.push(format!("outputs: {e}")),
        }
        match reel_audio::list_inputs() {
            Ok(v) => lists.inputs = v,
            Err(e) => lists.problems.push(format!("inputs: {e}")),
        }
        match reel_audio::list_midi_inputs() {
            Ok(v) => lists.midi = v,
            Err(e) => lists.problems.push(format!("MIDI: {e}")),
        }
        lists
    }

    fn open_output(&mut self, opts: &OutputOptions) -> Result<OutputInfo, String> {
        self.close_output();
        let mut made = None;
        let (senders, output) = reel_audio::start_output(
            &mut |rate| {
                let (panel, audio, workers) = link(LiveConfig::default());
                made = Some((panel, workers));
                Machine::new(rate as f32, audio)
            },
            opts,
        )
        .map_err(|e| e.to_string())?;
        let Some((panel, workers)) = made else { return Err("the output started without a tape".into()) };
        self.threads = Some(workers.spawn().map_err(|e| format!("starting the tape threads: {e}"))?);
        self.live = Some(Rc::new(panel));
        let Senders { mut ui, aux } = senders;
        if let Some(s) = self.last_sound {
            ui.send(s);
        }
        let info = output.info.clone();
        self.ui = Some(ui);
        if let Ok(mut slot) = self.aux.lock() {
            *slot = Some(aux);
        }
        self.output = Some(output);
        Ok(info)
    }

    fn close_output(&mut self) {
        self.ui = None;
        if let Ok(mut slot) = self.aux.lock() {
            *slot = None;
        }
        self.output = None;
        self.threads = None;
        if let Some(l) = self.live.take() {
            self.leftover.extend(l.notes());
        }
    }

    fn open_midi(&mut self, id: &str, channel: Option<u8>) -> Result<String, String> {
        self.close_midi();
        let (mut tx, rx) = rtrb::RingBuffer::new(1024);
        let aux = self.aux.clone();
        let conn = reel_audio::open_midi_input(id, move |e| {
            if !on_channel(&e, channel) {
                return;
            }
            if let Some(c) = midi_command(e)
                && let Ok(mut slot) = aux.lock()
                && let Some(s) = slot.as_mut()
            {
                s.send(c);
            }
            let _ = tx.push(e);
        })?;
        let label = conn.label.clone();
        self.midi = Some(conn);
        self.seen = Some(rx);
        Ok(label)
    }

    fn close_midi(&mut self) {
        self.midi = None;
        self.seen = None;
    }

    fn send(&mut self, cmd: Command) -> bool {
        if matches!(cmd, Command::Sound { .. }) {
            self.last_sound = Some(cmd);
        }
        self.ui.as_mut().is_some_and(|s| s.send(cmd))
    }

    fn take_midi(&mut self) -> Vec<MidiEvent> {
        let mut out = Vec::new();
        if let Some(rx) = self.seen.as_mut() {
            while let Ok(e) = rx.pop() {
                out.push(e);
            }
        }
        out
    }

    fn peak(&mut self) -> f32 {
        self.output.as_ref().map_or(0.0, |o| o.status.take_peak())
    }

    fn tape(&self) -> Option<Rc<LivePanel>> {
        self.live.clone()
    }

    fn leftover_notes(&mut self) -> Vec<WriterNote> {
        std::mem::take(&mut self.leftover)
    }
}

/// Devices for tests: fixed lists, and an output that renders through the null backend (at
/// 48 kHz unless `rate` is set) when the test pulls audio, running the tape's loader and writer
/// before each block. Clones share one state.
#[derive(Clone, Default)]
pub struct FakeHost(pub Rc<RefCell<Fake>>);

#[derive(Default)]
pub struct Fake {
    pub lists: DeviceLists,
    pub backend: Option<NullBackend<Machine>>,
    senders: Option<Senders<Command>>,
    pub workers: Option<Workers>,
    live: Option<Rc<LivePanel>>,
    /// Output rate; 0 means 48 kHz.
    pub rate: u32,
    pub opened: Vec<OutputOptions>,
    pub midi_open: Option<String>,
    pub midi_channel: Option<u8>,
    pub midi_queue: Vec<MidiEvent>,
    pub sent: Vec<Command>,
    /// Output ids that fail to start.
    pub broken: Vec<String>,
    last_sound: Option<Command>,
    leftover: Vec<WriterNote>,
}

impl FakeHost {
    pub fn with(lists: DeviceLists) -> FakeHost {
        let f = FakeHost::default();
        f.0.borrow_mut().lists = lists;
        f
    }

    /// Renders `frames` frames of the open output, interleaved stereo; silence if none is open.
    pub fn render(&self, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0; frames * 2];
        let mut f = self.0.borrow_mut();
        let Fake { backend, workers, .. } = &mut *f;
        if let Some(b) = backend.as_mut() {
            for chunk in out.chunks_mut(256 * 2) {
                if let Some(w) = workers.as_mut() {
                    w.pump();
                }
                b.pull_into(chunk);
            }
        }
        out
    }

    /// Runs the tape's loader and writer until they have nothing left to do.
    pub fn settle(&self) {
        if let Some(w) = self.0.borrow_mut().workers.as_mut() {
            while w.pump() {}
        }
    }

    /// A message from the MIDI keyboard: played at once, as the MIDI thread does, and queued
    /// for the panel.
    pub fn midi_in(&self, e: MidiEvent) {
        let mut f = self.0.borrow_mut();
        if f.midi_open.is_none() || !on_channel(&e, f.midi_channel) {
            return;
        }
        if let (Some(c), Some(s)) = (midi_command(e), f.senders.as_mut()) {
            s.aux.send(c);
        }
        f.midi_queue.push(e);
    }

    pub fn is_open(&self) -> bool {
        self.0.borrow().backend.is_some()
    }
}

impl Host for FakeHost {
    fn list(&mut self) -> DeviceLists {
        self.0.borrow().lists.clone()
    }

    fn open_output(&mut self, opts: &OutputOptions) -> Result<OutputInfo, String> {
        let mut f = self.0.borrow_mut();
        f.opened.push(opts.clone());
        f.backend = None;
        f.senders = None;
        let device = match &opts.device {
            Some(id) => f.lists.outputs.iter().find(|d| &d.id == id).cloned(),
            None => f.lists.outputs.first().cloned(),
        };
        let Some(device) = device else {
            return Err(match &opts.device {
                Some(id) => format!("the chosen output is not connected ({id})"),
                None => "no output device found".into(),
            });
        };
        if f.broken.contains(&device.id) {
            return Err(format!("{} did not start", device.label));
        }
        let rate = if f.rate == 0 { 48_000 } else { f.rate };
        let (panel, audio, workers) = link(LiveConfig::default());
        let (mut senders, backend) = NullBackend::new(Machine::new(rate as f32, audio), 2, rate);
        f.workers = Some(workers);
        f.live = Some(Rc::new(panel));
        if let Some(s) = f.last_sound {
            senders.ui.send(s);
        }
        f.backend = Some(backend);
        f.senders = Some(senders);
        Ok(OutputInfo {
            host: "fake".into(),
            id: device.id.clone(),
            device: device.label.clone(),
            sample_rate: rate,
            channels: 2,
            format: "f32".into(),
            requested_buffer: opts.buffer_frames.map_or("default".into(), |b| b.to_string()),
            buffer_frames: Some(opts.buffer_frames.unwrap_or(512)),
            fallback: None,
        })
    }

    fn close_output(&mut self) {
        let mut f = self.0.borrow_mut();
        f.backend = None;
        f.senders = None;
        let live = f.live.take();
        if let Some(mut w) = f.workers.take() {
            while w.pump() {}
            w.writer.close();
        }
        if let Some(l) = live {
            f.leftover.extend(l.notes());
        }
    }

    fn open_midi(&mut self, id: &str, channel: Option<u8>) -> Result<String, String> {
        let mut f = self.0.borrow_mut();
        f.midi_channel = channel;
        let found = f.lists.midi.iter().find(|d| d.id == id).cloned();
        match found {
            Some(d) => {
                f.midi_open = Some(d.id.clone());
                Ok(d.label)
            }
            None => {
                f.midi_open = None;
                Err("the chosen MIDI input is not connected".into())
            }
        }
    }

    fn close_midi(&mut self) {
        self.0.borrow_mut().midi_open = None;
    }

    fn send(&mut self, cmd: Command) -> bool {
        let mut f = self.0.borrow_mut();
        f.sent.push(cmd);
        if matches!(cmd, Command::Sound { .. }) {
            f.last_sound = Some(cmd);
        }
        f.senders.as_mut().is_some_and(|s| s.ui.send(cmd))
    }

    fn take_midi(&mut self) -> Vec<MidiEvent> {
        std::mem::take(&mut self.0.borrow_mut().midi_queue)
    }

    fn peak(&mut self) -> f32 {
        self.0.borrow().backend.as_ref().map_or(0.0, |b| b.engine().status().take_peak())
    }

    fn tape(&self) -> Option<Rc<LivePanel>> {
        self.0.borrow().live.clone()
    }

    fn leftover_notes(&mut self) -> Vec<WriterNote> {
        std::mem::take(&mut self.0.borrow_mut().leftover)
    }
}
