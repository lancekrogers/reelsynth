use super::{Arrived, DeviceLists, Ear, Gate, Heard, Host, Kinds, MIDI_OUT_RING};
use crate::system::System;
use reel_audio::{DeviceEntry, MidiEvent, NullBackend, OutputInfo, OutputOptions, Senders, Sounding, channels_to_open};
use reel_core::intake::{IntakeLink, IntakeShared, Live, intake_link};
use reel_core::midi_out::{Message, MidiCmd};
use reel_core::mixdown::{MixdownPanel, MixdownWorker, mixdown_link};
use reel_core::mixer::MixShared;
use reel_core::samples::{SampleLink, sample_link};
use reel_core::seq::SeqShared;
use reel_core::{Command, Machine};
use reel_dsp::Frame;
use reel_dsp::sample::Sample;
use reel_tape::WriterNote;
use reel_tape::live::{LiveConfig, LivePanel, Threads, Workers, link};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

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
    gate: Arc<Gate>,
    ear: Option<(rtrb::Producer<Heard>, Ear)>,
    /// How many times the MIDI outputs were listed on their own.
    pub midi_out_lists: usize,
    /// How many times the MIDI inputs were listed.
    pub midi_lists: usize,
    pub sent: Vec<Command>,
    /// The most channels outputs offer, by id, where that is more than they open with.
    pub widest: HashMap<String, u16>,
    /// Output ids that fail to start.
    pub broken: Vec<String>,
    last_sound: Option<Command>,
    leftover: Vec<WriterNote>,
    samples: Option<SampleLink>,
    last_sample: Option<Arc<Sample>>,
    /// What the fake sound input delivers, at `input_rate`, from when it opens.
    pub input_script: Vec<Frame>,
    pub input_rate: u32,
    /// The input opens but delivers nothing, as while the system asks to allow it.
    pub input_stalled: bool,
    /// The input open now, and how far into the script it has delivered.
    pub input_open: Option<String>,
    /// Output frames rendered since it opened.
    input_frames: u64,
    /// Where the open input's frames go while the engines hear it.
    to_engines: Option<rtrb::Producer<Frame>>,
    intake: Option<IntakeLink>,
    input_buf: Vec<Frame>,
    pub inputs_opened: Vec<String>,
    /// What `input_trouble` reports.
    pub input_trouble: Option<String>,
    shared: Option<Arc<SeqShared>>,
    midi_from: Option<rtrb::Consumer<Message>>,
    pub midi_out_open: Option<String>,
    /// What reached the open MIDI output.
    pub midi_sent: Vec<Message>,
    sounding: Sounding,
    last_mix: Option<Command>,
    mixdown: Option<Rc<MixdownPanel>>,
    pub mix_worker: Option<MixdownWorker>,
    /// The tape's loader and writer and the mixdown run on their own threads, as on a device.
    pub threaded: bool,
    threads: Option<Threads>,
    mix_thread: Option<std::thread::JoinHandle<()>>,
    /// The tablet the panel thinks it runs on.
    pub system: Option<Rc<dyn System>>,
    pub lost: bool,
}

impl FakeHost {
    pub fn with(lists: DeviceLists) -> FakeHost {
        let f = FakeHost::default();
        f.0.borrow_mut().lists = lists;
        f
    }

    /// Renders `frames` frames of the open output and returns its first two channels,
    /// interleaved; silence if none is open.
    pub fn render(&self, frames: usize) -> Vec<f32> {
        let channels = self.channels();
        let all = self.render_all(frames);
        if channels == 2 { all } else { all.chunks(channels).flat_map(|f| [f[0], f[1 % channels]]).collect() }
    }

    /// The channels of the open output; 2 if none is open.
    pub fn channels(&self) -> usize {
        self.0.borrow().backend.as_ref().map_or(2, NullBackend::channels)
    }

    /// As `render`, with every channel of the output.
    pub fn render_all(&self, frames: usize) -> Vec<f32> {
        let channels = self.channels();
        let mut out = vec![0.0; frames * channels];
        let mut f = self.0.borrow_mut();
        for chunk in out.chunks_mut(256 * channels) {
            f.input_arrives(chunk.len() / channels);
            let Fake { backend, workers, mix_worker, .. } = &mut *f;
            if let Some(b) = backend.as_mut() {
                if let Some(w) = workers.as_mut() {
                    w.pump();
                }
                if let Some(m) = mix_worker.as_mut() {
                    m.step();
                }
                b.pull_into(chunk);
            }
        }
        f.midi_leaves();
        out
    }

    /// The recording the samplers play now, as sent.
    pub fn sample(&self) -> Option<Arc<Sample>> {
        self.0.borrow().last_sample.clone()
    }

    /// Runs the tape's loader and writer, and the mixdown's, until they have nothing left to do.
    pub fn settle(&self) {
        let mut f = self.0.borrow_mut();
        if let Some(w) = f.workers.as_mut() {
            while w.pump() {}
        }
        if let Some(m) = f.mix_worker.as_mut() {
            while m.step() {}
        }
    }

    /// A message from the MIDI keyboard: played at once, as the MIDI thread does, and queued
    /// for the panel.
    pub fn midi_in(&self, e: MidiEvent) {
        self.midi_in_at(0, e);
    }

    /// As `midi_in`, stamped `micros` by the system.
    pub fn midi_in_at(&self, micros: u64, e: MidiEvent) {
        let mut f = self.0.borrow_mut();
        if f.midi_open.is_none() {
            return;
        }
        let Fake { gate, ear, senders, midi_channel, .. } = &mut *f;
        let (heard, _) = ear.get_or_insert_with(|| Ear::new(gate.clone()));
        let shown = gate.hear(*midi_channel, micros, e, heard, |c| {
            if let Some(s) = senders.as_mut() {
                s.aux.send(c);
            }
        });
        if shown {
            f.midi_queue.push(e);
        }
    }

    pub fn is_open(&self) -> bool {
        self.0.borrow().backend.is_some()
    }
}

impl Fake {
    /// What the instrument has sent reaches the MIDI output, if one is open.
    fn midi_leaves(&mut self) {
        let open = self.midi_out_open.is_some();
        while let Some(m) = self.midi_from.as_mut().and_then(|from| from.pop().ok()) {
            if open {
                self.sounding.sent(&m);
                self.midi_sent.push(m);
            }
        }
    }

    fn close_port(&mut self) {
        if self.midi_out_open.take().is_some() {
            self.tell_port(false);
            self.sounding.close(|m| self.midi_sent.push(m));
        }
    }

    fn tell_port(&mut self, open: bool) {
        if let Some(s) = self.senders.as_mut() {
            s.ui.send(Command::Midi(MidiCmd::Port(open)));
        }
    }

    fn close_input_port(&mut self) {
        self.midi_open = None;
        let Fake { gate, senders, .. } = self;
        gate.release(|c| {
            if let Some(s) = senders.as_mut() {
                s.ui.send(c);
            }
        });
        self.ear = None;
    }

    /// The open input delivers what it heard while the output played `frames` frames.
    fn input_arrives(&mut self, frames: usize) {
        if self.input_open.is_none() {
            return;
        }
        let or_default = |r: u32| if r == 0 { 48_000 } else { r } as u64;
        let at = |n: u64| (n * or_default(self.input_rate) / or_default(self.rate)) as usize;
        let (from, to) = (at(self.input_frames), at(self.input_frames + frames as u64));
        self.input_frames += frames as u64;
        if self.input_stalled {
            return;
        }
        for i in from..to {
            let x = self.input_script.get(i).copied().unwrap_or([0.0; 2]);
            self.input_buf.push(x);
            if let Some(tx) = &mut self.to_engines {
                let _ = tx.push(x);
            }
        }
    }

    fn stop_threads(&mut self) {
        self.threads = None;
        if let Some(t) = self.mix_thread.take() {
            let _ = t.join();
        }
    }
}

impl Host for FakeHost {
    fn list(&mut self) -> DeviceLists {
        self.0.borrow().lists.clone()
    }

    fn open_output(&mut self, opts: &OutputOptions) -> Result<OutputInfo, String> {
        let mut f = self.0.borrow_mut();
        f.opened.push(opts.clone());
        f.close_port();
        f.backend = None;
        f.senders = None;
        f.mixdown = None;
        f.stop_threads();
        if let Some(mut w) = f.mix_worker.take() {
            while !w.done() {
                w.step();
            }
        }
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
        let widest = f.widest.get(&device.id).copied().unwrap_or(device.channels);
        let channels = channels_to_open(device.channels, opts.channels, &[widest]);
        let (panel, audio, workers) = link(LiveConfig::default());
        let (mut samples, feed) = sample_link(rate);
        samples.send(f.last_sample.clone());
        f.samples = Some(samples);
        let (intake, intake_feed) = intake_link();
        f.intake = Some(intake);
        f.to_engines = None;
        let (to_midi, from) = rtrb::RingBuffer::new(MIDI_OUT_RING);
        let mix_shared = MixShared::new();
        let (mix_panel, mix_audio, mix_worker) = mixdown_link(rate, mix_shared.clone());
        let machine = Machine::new(rate as f32, audio)
            .with_samples(feed)
            .with_intake(intake_feed)
            .with_midi_out(to_midi)
            .with_mixdown(mix_audio, mix_shared);
        f.mixdown = Some(Rc::new(mix_panel));
        if f.threaded {
            f.mix_thread = Some(mix_worker.spawn().map_err(|e| format!("starting the mixdown thread: {e}"))?);
        } else {
            f.mix_worker = Some(mix_worker);
        }
        f.shared = Some(machine.seq_shared());
        f.midi_from = Some(from);
        let (mut senders, backend) = NullBackend::new(machine, channels as usize, rate);
        if f.threaded {
            f.threads = Some(workers.spawn().map_err(|e| format!("starting the tape threads: {e}"))?);
        } else {
            f.workers = Some(workers);
        }
        f.live = Some(Rc::new(panel));
        for s in [f.last_sound, f.last_mix].into_iter().flatten() {
            senders.ui.send(s);
        }
        senders.ui.send(Command::Midi(MidiCmd::Port(false)));
        f.backend = Some(backend);
        f.senders = Some(senders);
        Ok(OutputInfo {
            host: "fake".into(),
            id: device.id.clone(),
            device: device.label.clone(),
            sample_rate: rate,
            channels,
            widened: channels != device.channels,
            widest,
            format: "f32".into(),
            requested_buffer: opts.buffer_frames.map_or("default".into(), |b| b.to_string()),
            buffer_frames: Some(opts.buffer_frames.unwrap_or(512)),
            fallback: None,
        })
    }

    fn close_output(&mut self) {
        let mut f = self.0.borrow_mut();
        f.close_port();
        f.backend = None;
        f.senders = None;
        f.samples = None;
        f.intake = None;
        f.mixdown = None;
        f.stop_threads();
        if let Some(mut m) = f.mix_worker.take() {
            while !m.done() {
                m.step();
            }
        }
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
        f.close_input_port();
        f.midi_channel = channel;
        f.gate.take_ignored();
        let found = f.lists.midi.iter().find(|d| d.id == id).cloned();
        match found {
            Some(d) => {
                f.midi_open = Some(d.id.clone());
                Ok(d.label)
            }
            None => Err("the chosen MIDI input is not connected".into()),
        }
    }

    fn close_midi(&mut self) {
        self.0.borrow_mut().close_input_port();
    }

    fn let_in(&mut self, kinds: Kinds) {
        self.0.borrow().gate.let_in(kinds);
    }

    fn take_heard(&mut self) -> Arrived {
        self.0.borrow_mut().ear.as_mut().map(|(_, e)| e.take()).unwrap_or_default()
    }

    fn seq_shared(&self) -> Option<Arc<SeqShared>> {
        self.0.borrow().shared.clone()
    }

    fn open_midi_out(&mut self, id: &str) -> Result<String, String> {
        let mut f = self.0.borrow_mut();
        f.close_port();
        match f.lists.midi_outputs.iter().find(|d| d.id == id).cloned() {
            Some(d) => {
                if let Some(from) = f.midi_from.as_mut() {
                    while from.pop().is_ok() {}
                }
                f.midi_out_open = Some(d.id);
                f.tell_port(true);
                Ok(d.label)
            }
            None => Err("the chosen MIDI output is not connected".into()),
        }
    }

    fn close_midi_out(&mut self) {
        self.0.borrow_mut().close_port();
    }

    fn list_midi_outputs(&mut self) -> Result<Vec<DeviceEntry>, String> {
        let mut f = self.0.borrow_mut();
        f.midi_out_lists += 1;
        Ok(f.lists.midi_outputs.clone())
    }

    fn send(&mut self, cmd: Command) -> bool {
        let mut f = self.0.borrow_mut();
        f.sent.push(cmd);
        match cmd {
            Command::Sound { .. } => f.last_sound = Some(cmd),
            Command::Mix(_) => f.last_mix = Some(cmd),
            _ => {}
        }
        f.senders.as_mut().is_some_and(|s| s.ui.send(cmd))
    }

    fn list_midi(&mut self) -> Result<Vec<DeviceEntry>, String> {
        let mut f = self.0.borrow_mut();
        f.midi_lists += 1;
        Ok(f.lists.midi.clone())
    }

    fn take_ignored(&mut self) -> Option<u8> {
        self.0.borrow().gate.take_ignored()
    }

    fn take_midi(&mut self) -> Vec<MidiEvent> {
        std::mem::take(&mut self.0.borrow_mut().midi_queue)
    }

    fn peak(&mut self) -> f32 {
        self.0.borrow().backend.as_ref().map_or(0.0, |b| b.engine().status().take_peak())
    }

    fn scope(&mut self, out: &mut [Frame; reel_audio::SCOPE_FRAMES]) {
        match self.0.borrow().backend.as_ref() {
            Some(b) => b.engine().status().scope(out),
            None => out.fill([0.0; 2]),
        }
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
        if let Some(why) = f.system.as_deref().and_then(|s| crate::panel::tablet::refused(s, true)) {
            return Err(why);
        }
        f.input_open = Some(id.to_string());
        f.input_frames = 0;
        f.input_buf.clear();
        Ok(if f.input_rate == 0 { 48_000 } else { f.input_rate })
    }

    fn close_input(&mut self) {
        self.play_input(false);
        self.0.borrow_mut().input_open = None;
    }

    fn play_input(&mut self, on: bool) -> bool {
        let mut f = self.0.borrow_mut();
        f.to_engines = None;
        let mut sent = None;
        if on && f.input_open.is_some() {
            let rate = if f.input_rate == 0 { 48_000 } else { f.input_rate };
            let (tx, frames) = rtrb::RingBuffer::new(rate as usize * 2);
            f.to_engines = Some(tx);
            sent = Some(Live { frames, rate });
        }
        let found = sent.is_some();
        f.intake.as_mut().is_some_and(|l| l.send(sent)) && found
    }

    fn intake(&self) -> Option<Arc<IntakeShared>> {
        self.0.borrow().intake.as_ref().map(|l| l.shared())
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

    fn mixdown(&self) -> Option<Rc<MixdownPanel>> {
        self.0.borrow().mixdown.clone()
    }

    fn system(&self) -> Option<Rc<dyn System>> {
        self.0.borrow().system.clone()
    }

    fn output_lost(&self) -> bool {
        self.0.borrow().lost
    }

    fn timing(&self) -> Option<reel_audio::Timing> {
        self.0.borrow().backend.as_ref().map(|b| b.engine().status().timing())
    }
}
