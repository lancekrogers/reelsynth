//! The devices behind the panel: audio output, device lists and MIDI input. The panel talks to
//! them only through [`Host`]; the app uses [`DeviceHost`], tests use [`FakeHost`].

use reel_audio::{DeviceEntry, MidiEvent, NullBackend, OutputInfo, OutputOptions, Sender, Senders};
use reel_core::samples::{SampleLink, sample_link};
use reel_core::seq::{SeqCmd, SeqShared};
use reel_core::{Command, Machine};
use reel_dsp::Frame;
use reel_dsp::sample::Sample;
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
    pub midi_outputs: Vec<DeviceEntry>,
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
    /// The open output's rate, if one is open.
    fn output_rate(&self) -> Option<u32>;
    /// Opens sound input `id` (never another), reading channels from `first`; returns its rate.
    fn open_input(&mut self, id: &str, first: u16) -> Result<u32, String>;
    fn close_input(&mut self);
    /// Frames from the open input since the last call.
    fn read_input(&mut self, out: &mut Vec<Frame>);
    /// Gives the samplers a new recording; false when no output is open or its queue is full.
    fn send_sample(&mut self, sample: Option<Arc<Sample>>) -> bool;
    /// Starts or stops hearing the output back for resampling.
    fn set_tapping(&mut self, on: bool);
    /// Output frames heard back since the last call.
    fn read_tap(&mut self, out: &mut Vec<Frame>);
    /// What went wrong with the sound being recorded since sampling opened: the input stopped,
    /// or frames were lost.
    fn input_trouble(&mut self) -> Option<String>;
    /// What the open output's sequencer and clock report.
    fn seq_shared(&self) -> Option<Arc<SeqShared>>;
    /// Sends the notes played on to MIDI output `id` (from now, and with each output opened);
    /// returns its name.
    fn open_midi_out(&mut self, id: &str) -> Result<String, String>;
    fn close_midi_out(&mut self);
}

/// Room for notes on their way to a MIDI output.
const MIDI_OUT_RING: usize = 512;

/// Whether a message is on the chosen channel (every channel when none is chosen).
pub fn on_channel(e: &MidiEvent, channel: Option<u8>) -> bool {
    let c = match e {
        MidiEvent::NoteOn { channel, .. }
        | MidiEvent::NoteOff { channel, .. }
        | MidiEvent::ControlChange { channel, .. }
        | MidiEvent::PitchBend { channel, .. } => *channel,
        MidiEvent::Clock | MidiEvent::Start | MidiEvent::Continue | MidiEvent::Stop => return true,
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
        MidiEvent::Clock => Some(Command::Seq(SeqCmd::Pulse)),
        MidiEvent::Start => Some(Command::Seq(SeqCmd::ClockStart)),
        MidiEvent::Continue => Some(Command::Seq(SeqCmd::ClockContinue)),
        MidiEvent::Stop => Some(Command::Seq(SeqCmd::ClockStop)),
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
    samples: Option<SampleLink>,
    last_sample: Option<Arc<Sample>>,
    input: Option<reel_audio::Input>,
    rate: Option<u32>,
    shared: Option<Arc<SeqShared>>,
    midi_out: Option<reel_audio::MidiOut>,
    midi_from: Option<rtrb::Consumer<[u8; 3]>>,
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
        match reel_audio::list_midi_outputs() {
            Ok(v) => lists.midi_outputs = v,
            Err(e) => lists.problems.push(format!("MIDI out: {e}")),
        }
        lists
    }

    fn open_output(&mut self, opts: &OutputOptions) -> Result<OutputInfo, String> {
        self.close_output();
        let mut made = None;
        let (senders, output) = reel_audio::start_output(
            &mut |rate| {
                let (panel, audio, workers) = link(LiveConfig::default());
                let (samples, feed) = sample_link(rate);
                let (to_midi, from) = rtrb::RingBuffer::new(MIDI_OUT_RING);
                let machine = Machine::new(rate as f32, audio).with_samples(feed).with_midi_out(to_midi);
                made = Some((panel, workers, samples, machine.seq_shared(), from));
                machine
            },
            opts,
        )
        .map_err(|e| e.to_string())?;
        let Some((panel, workers, mut samples, shared, from)) = made else {
            return Err("the output started without a tape".into());
        };
        self.shared = Some(shared);
        self.midi_from = Some(from);
        samples.send(self.last_sample.clone());
        self.samples = Some(samples);
        self.rate = Some(output.info.sample_rate);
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
        self.samples = None;
        self.rate = None;
        self.shared = None;
        self.midi_out = None;
        self.midi_from = None;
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
            if !matches!(e, MidiEvent::Clock | MidiEvent::Start | MidiEvent::Continue | MidiEvent::Stop) {
                let _ = tx.push(e);
            }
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

    fn output_rate(&self) -> Option<u32> {
        self.rate
    }

    fn open_input(&mut self, id: &str, first: u16) -> Result<u32, String> {
        self.close_input();
        let input = reel_audio::start_input(id, first)?;
        let rate = input.rate;
        self.input = Some(input);
        Ok(rate)
    }

    fn close_input(&mut self) {
        self.input = None;
    }

    fn seq_shared(&self) -> Option<Arc<SeqShared>> {
        self.shared.clone()
    }

    fn open_midi_out(&mut self, id: &str) -> Result<String, String> {
        if let Some(out) = self.midi_out.take() {
            let old = out.close();
            if self.midi_from.is_none() {
                self.midi_from = old;
            }
        }
        let Some(from) = self.midi_from.take() else {
            return Err("it opens with the sound output".into());
        };
        match reel_audio::open_midi_output(id, from) {
            Ok(out) => {
                let label = out.label.clone();
                self.midi_out = Some(out);
                Ok(label)
            }
            Err((why, from)) => {
                self.midi_from = Some(from);
                Err(why)
            }
        }
    }

    fn close_midi_out(&mut self) {
        if let Some(out) = self.midi_out.take() {
            let old = out.close();
            if self.midi_from.is_none() {
                self.midi_from = old;
            }
        }
    }

    fn input_trouble(&mut self) -> Option<String> {
        if let Some(i) = self.input.as_ref() {
            if i.failed() {
                return Some("the input stopped while recording".into());
            }
            if i.dropped() > 0 {
                return Some(format!("{} input frames were lost", i.dropped()));
            }
        }
        let lost = self.samples.as_ref().map_or(0, |s| s.tap_dropped());
        (lost > 0).then(|| format!("{lost} output frames were lost"))
    }

    fn read_input(&mut self, out: &mut Vec<Frame>) {
        if let Some(i) = self.input.as_mut() {
            while let Ok(f) = i.frames.pop() {
                out.push(f);
            }
        }
    }

    fn send_sample(&mut self, sample: Option<Arc<Sample>>) -> bool {
        self.last_sample = sample.clone();
        self.samples.as_mut().is_some_and(|s| s.send(sample))
    }

    fn set_tapping(&mut self, on: bool) {
        if let Some(s) = self.samples.as_mut() {
            s.set_tapping(on);
        }
    }

    fn read_tap(&mut self, out: &mut Vec<Frame>) {
        if let Some(s) = self.samples.as_mut() {
            s.read_tap(out);
        }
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
    samples: Option<SampleLink>,
    last_sample: Option<Arc<Sample>>,
    /// What the fake sound input delivers, at `input_rate`, from when it opens.
    pub input_script: Vec<Frame>,
    pub input_rate: u32,
    /// The input open now, and how far into the script it has delivered.
    pub input_open: Option<String>,
    input_pos: f64,
    input_buf: Vec<Frame>,
    pub inputs_opened: Vec<String>,
    /// What `input_trouble` reports.
    pub input_trouble: Option<String>,
    shared: Option<Arc<SeqShared>>,
    midi_from: Option<rtrb::Consumer<[u8; 3]>>,
    pub midi_out_open: Option<String>,
    /// What reached the open MIDI output.
    pub midi_sent: Vec<[u8; 3]>,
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
        let open = f.midi_out_open.is_some();
        let mut sent = Vec::new();
        if let Some(from) = f.midi_from.as_mut() {
            while let Ok(m) = from.pop() {
                if open {
                    sent.push(m);
                }
            }
        }
        f.midi_sent.extend(sent);
        if f.input_open.is_some() {
            let rate = if f.rate == 0 { 48_000 } else { f.rate };
            let from = f.input_pos as usize;
            let input_rate = if f.input_rate == 0 { 48_000 } else { f.input_rate };
            f.input_pos += frames as f64 * input_rate as f64 / rate as f64;
            let to = (f.input_pos as usize).min(f.input_script.len());
            let more: Vec<Frame> = f.input_script.get(from..to).map(<[Frame]>::to_vec).unwrap_or_default();
            let silent = (f.input_pos as usize).saturating_sub(from.max(to)).min(1 << 20);
            f.input_buf.extend(more);
            f.input_buf.extend(std::iter::repeat_n([0.0; 2], silent));
        }
        out
    }

    /// The recording the samplers play now, as sent.
    pub fn sample(&self) -> Option<Arc<Sample>> {
        self.0.borrow().last_sample.clone()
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
        if !matches!(e, MidiEvent::Clock | MidiEvent::Start | MidiEvent::Continue | MidiEvent::Stop) {
            f.midi_queue.push(e);
        }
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
        let (mut samples, feed) = sample_link(rate);
        samples.send(f.last_sample.clone());
        f.samples = Some(samples);
        let (to_midi, from) = rtrb::RingBuffer::new(MIDI_OUT_RING);
        let machine = Machine::new(rate as f32, audio).with_samples(feed).with_midi_out(to_midi);
        f.shared = Some(machine.seq_shared());
        f.midi_from = Some(from);
        let (mut senders, backend) = NullBackend::new(machine, 2, rate);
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
        f.samples = None;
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

    fn seq_shared(&self) -> Option<Arc<SeqShared>> {
        self.0.borrow().shared.clone()
    }

    fn open_midi_out(&mut self, id: &str) -> Result<String, String> {
        let mut f = self.0.borrow_mut();
        match f.lists.midi_outputs.iter().find(|d| d.id == id).cloned() {
            Some(d) => {
                f.midi_out_open = Some(d.id);
                Ok(d.label)
            }
            None => {
                f.midi_out_open = None;
                Err("the chosen MIDI output is not connected".into())
            }
        }
    }

    fn close_midi_out(&mut self) {
        self.0.borrow_mut().midi_out_open = None;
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

    fn output_rate(&self) -> Option<u32> {
        let f = self.0.borrow();
        f.backend.is_some().then_some(if f.rate == 0 { 48_000 } else { f.rate })
    }

    fn open_input(&mut self, id: &str, _first: u16) -> Result<u32, String> {
        let mut f = self.0.borrow_mut();
        f.input_open = None;
        if !f.lists.inputs.iter().any(|d| d.id == id) {
            return Err("the chosen input is not connected".into());
        }
        f.inputs_opened.push(id.to_string());
        f.input_open = Some(id.to_string());
        f.input_pos = 0.0;
        f.input_buf.clear();
        Ok(if f.input_rate == 0 { 48_000 } else { f.input_rate })
    }

    fn close_input(&mut self) {
        self.0.borrow_mut().input_open = None;
    }

    fn read_input(&mut self, out: &mut Vec<Frame>) {
        out.append(&mut self.0.borrow_mut().input_buf);
    }

    fn input_trouble(&mut self) -> Option<String> {
        self.0.borrow().input_trouble.clone()
    }

    fn send_sample(&mut self, sample: Option<Arc<Sample>>) -> bool {
        let mut f = self.0.borrow_mut();
        f.last_sample = sample.clone();
        f.samples.as_mut().is_some_and(|s| s.send(sample))
    }

    fn set_tapping(&mut self, on: bool) {
        if let Some(s) = self.0.borrow_mut().samples.as_mut() {
            s.set_tapping(on);
        }
    }

    fn read_tap(&mut self, out: &mut Vec<Frame>) {
        if let Some(s) = self.0.borrow_mut().samples.as_mut() {
            s.read_tap(out);
        }
    }
}
