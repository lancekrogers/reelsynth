//! The devices behind the panel: audio output, device lists and MIDI input. The panel talks to
//! them only through [`Host`]; the app uses [`DeviceHost`], tests use [`FakeHost`].

use crate::system::System;
use reel_audio::{DeviceEntry, MidiEvent, OutputInfo, OutputOptions, Sender, Senders};
use reel_core::intake::{IntakeLink, IntakeShared, Live, intake_link};
use reel_core::mixdown::{MixdownPanel, mixdown_link};
use reel_core::mixer::MixShared;
use reel_core::samples::{SampleLink, sample_link};
use reel_core::seq::{SeqCmd, SeqShared};
use reel_core::{Command, Machine};
use reel_dsp::Frame;
use reel_dsp::sample::Sample;
use reel_tape::WriterNote;
use reel_tape::live::{LiveConfig, LivePanel, Threads, link};

mod fake;
mod gate;
pub use fake::{Fake, FakeHost};
pub use gate::{Arrived, Ear, Gate, HEARD_ROOM, Heard, Kinds};
use reel_core::midi_out::{Message, MidiCmd};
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
    /// The MIDI inputs there are now. Lists nothing else, so it is cheap enough to call often.
    fn list_midi(&mut self) -> Result<Vec<DeviceEntry>, String>;
    /// The channel (0 to 15) of the last note the chosen channel kept out since the last call.
    fn take_ignored(&mut self) -> Option<u8>;
    /// Which kinds of message the MIDI input lets in, now and when it is opened next.
    fn let_in(&mut self, kinds: Kinds);
    /// What the MIDI input heard since the last call, kept out or not.
    fn take_heard(&mut self) -> Arrived;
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
    /// Lets the engines hear the open input (true) or stop hearing it; false when no input or no
    /// output is open.
    fn play_input(&mut self, on: bool) -> bool;
    /// What the open output's input engines report.
    fn intake(&self) -> Option<Arc<IntakeShared>>;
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
    /// Closes the MIDI output; what still sounds there is let go first.
    fn close_midi_out(&mut self);
    /// The MIDI outputs there are now.
    fn list_midi_outputs(&mut self) -> Result<Vec<DeviceEntry>, String>;
    /// The open output's mixdown recorder and player, and its levels.
    fn mixdown(&self) -> Option<Rc<MixdownPanel>>;
    /// The number the instrument draws this machine's bit patterns from.
    fn machine(&self) -> u64 {
        reel_dsp::bits::DEFAULT_MACHINE
    }
    /// The newest output frames, oldest first; silence when no output is open.
    fn scope(&mut self, out: &mut [Frame; reel_audio::SCOPE_FRAMES]) {
        out.fill([0.0; 2]);
    }
    /// The tablet the panel runs on; None on a computer.
    fn system(&self) -> Option<Rc<dyn System>> {
        None
    }
    /// The system took the open output away; it stays silent until opened again.
    fn output_lost(&self) -> bool {
        false
    }
    /// How the open output's callbacks keep time.
    fn timing(&self) -> Option<reel_audio::Timing> {
        None
    }
}

/// Room for notes on their way to a MIDI output.
pub(crate) const MIDI_OUT_RING: usize = 512;

/// Whether a message is on the chosen channel (every channel when none is chosen).
pub fn on_channel(e: &MidiEvent, channel: Option<u8>) -> bool {
    let c = match e {
        MidiEvent::NoteOn { channel, .. }
        | MidiEvent::NoteOff { channel, .. }
        | MidiEvent::ControlChange { channel, .. }
        | MidiEvent::PitchBend { channel, .. }
        | MidiEvent::Program { channel, .. }
        | MidiEvent::Pressure { channel, .. }
        | MidiEvent::KeyPressure { channel, .. } => *channel,
        MidiEvent::Clock | MidiEvent::Start | MidiEvent::Continue | MidiEvent::Stop | MidiEvent::SongPosition(_) => {
            return true;
        }
    };
    channel.is_none_or(|want| want == c)
}

/// The channel of a note kept out by the chosen channel, worth telling the player about.
pub fn ignored_note(e: &MidiEvent) -> Option<u8> {
    match e {
        MidiEvent::NoteOn { channel, .. } => Some(*channel),
        _ => None,
    }
}

/// What the MIDI thread plays at once, without waiting for the panel.
pub fn midi_command(e: MidiEvent) -> Option<Command> {
    match e {
        MidiEvent::NoteOn { note, velocity, .. } => {
            Some(Command::NoteOn { note: note.min(127), velocity: velocity as f32 / 127.0 })
        }
        MidiEvent::NoteOff { note, .. } => Some(Command::NoteOff { note }),
        MidiEvent::PitchBend { value, .. } => Some(Command::Bend(MidiEvent::bend_amount(value))),
        MidiEvent::ControlChange { controller: number @ 1..=4, value, .. } => {
            Some(Command::Controller { number, value })
        }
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
    ear: Option<Ear>,
    kinds: Kinds,
    live: Option<Rc<LivePanel>>,
    threads: Option<Threads>,
    leftover: Vec<WriterNote>,
    /// The sound playing, sent again to a newly opened output.
    pub last_sound: Option<Command>,
    samples: Option<SampleLink>,
    last_sample: Option<Arc<Sample>>,
    intake: Option<IntakeLink>,
    input: Option<reel_audio::Input>,
    rate: Option<u32>,
    shared: Option<Arc<SeqShared>>,
    midi_out: Option<reel_audio::MidiOut>,
    midi_from: Option<rtrb::Consumer<Message>>,
    /// The mix, sent again to a newly opened output.
    pub last_mix: Option<Command>,
    mixdown: Option<Rc<MixdownPanel>>,
    mixdown_thread: Option<std::thread::JoinHandle<()>>,
    system: Option<Rc<dyn System>>,
}

impl DeviceHost {
    pub fn on_tablet(system: Rc<dyn System>) -> DeviceHost {
        DeviceHost { system: Some(system), ..DeviceHost::default() }
    }
}

impl Host for DeviceHost {
    fn list(&mut self) -> DeviceLists {
        let mut lists = DeviceLists::default();
        match reel_audio::list_outputs() {
            Ok(v) => lists.outputs = v,
            Err(e) => lists.problems.push(format!("outputs: {e}")),
        }
        let inputs = match &self.system {
            Some(s) => Ok(s.inputs()),
            None => reel_audio::list_inputs(),
        };
        match inputs {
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
                let (intake, intake_feed) = intake_link();
                let (to_midi, from) = rtrb::RingBuffer::new(MIDI_OUT_RING);
                let mix_shared = MixShared::new();
                let (mix_panel, mix_audio, mix_worker) = mixdown_link(rate, mix_shared.clone());
                let machine = Machine::new(rate as f32, audio)
                    .with_machine_number(crate::machine_id::machine())
                    .with_samples(feed)
                    .with_intake(intake_feed)
                    .with_midi_out(to_midi)
                    .with_mixdown(mix_audio, mix_shared);
                made = Some((panel, workers, samples, intake, machine.seq_shared(), from, mix_panel, mix_worker));
                machine
            },
            opts,
        )
        .map_err(|e| e.to_string())?;
        let Some((panel, workers, mut samples, intake, shared, from, mix_panel, mix_worker)) = made else {
            return Err("the output started without a tape".into());
        };
        self.mixdown_thread = Some(mix_worker.spawn().map_err(|e| format!("starting the mixdown thread: {e}"))?);
        self.mixdown = Some(Rc::new(mix_panel));
        self.shared = Some(shared);
        self.midi_from = Some(from);
        samples.send(self.last_sample.clone());
        self.samples = Some(samples);
        self.intake = Some(intake);
        self.rate = Some(output.info.sample_rate);
        self.threads = Some(workers.spawn().map_err(|e| format!("starting the tape threads: {e}"))?);
        self.live = Some(Rc::new(panel));
        let Senders { mut ui, aux } = senders;
        for s in [self.last_sound, self.last_mix].into_iter().flatten() {
            ui.send(s);
        }
        ui.send(Command::Midi(MidiCmd::Port(false)));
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
        self.intake = None;
        self.rate = None;
        self.shared = None;
        self.midi_out = None;
        self.midi_from = None;
        self.mixdown = None;
        if let Some(t) = self.mixdown_thread.take() {
            let _ = t.join();
        }
        if let Some(l) = self.live.take() {
            self.leftover.extend(l.notes());
        }
    }

    fn open_midi(&mut self, id: &str, channel: Option<u8>) -> Result<String, String> {
        self.close_midi();
        let (mut tx, rx) = rtrb::RingBuffer::new(1024);
        let aux = self.aux.clone();
        let gate = Arc::new(Gate::default());
        gate.let_in(self.kinds);
        let (mut heard, ear) = Ear::new(gate.clone());
        let conn = reel_audio::open_midi_input(id, move |at, e| {
            let shown = gate.hear(channel, at, e, &mut heard, |c| {
                if let Ok(mut slot) = aux.lock()
                    && let Some(s) = slot.as_mut()
                {
                    s.send(c);
                }
            });
            if shown {
                let _ = tx.push(e);
            }
        })?;
        self.ear = Some(ear);
        let label = conn.label.clone();
        self.midi = Some(conn);
        self.seen = Some(rx);
        Ok(label)
    }

    fn close_midi(&mut self) {
        self.midi = None;
        self.seen = None;
        if let Some(ear) = self.ear.take()
            && let Some(ui) = self.ui.as_mut()
        {
            ear.gate.release(|c| {
                ui.send(c);
            });
        }
    }

    fn let_in(&mut self, kinds: Kinds) {
        self.kinds = kinds;
        if let Some(ear) = &self.ear {
            ear.gate.let_in(kinds);
        }
    }

    fn take_heard(&mut self) -> Arrived {
        self.ear.as_mut().map(Ear::take).unwrap_or_default()
    }

    fn send(&mut self, cmd: Command) -> bool {
        match cmd {
            Command::Sound { .. } => self.last_sound = Some(cmd),
            Command::Mix(_) => self.last_mix = Some(cmd),
            _ => {}
        }
        self.ui.as_mut().is_some_and(|s| s.send(cmd))
    }

    fn list_midi(&mut self) -> Result<Vec<DeviceEntry>, String> {
        reel_audio::list_midi_inputs()
    }

    fn take_ignored(&mut self) -> Option<u8> {
        self.ear.as_ref().and_then(|e| e.gate.take_ignored())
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

    fn system(&self) -> Option<Rc<dyn System>> {
        self.system.clone()
    }

    fn output_lost(&self) -> bool {
        self.output.as_ref().is_some_and(|o| o.lost())
    }

    fn machine(&self) -> u64 {
        crate::machine_id::machine()
    }

    fn peak(&mut self) -> f32 {
        self.output.as_ref().map_or(0.0, |o| o.status.take_peak())
    }

    fn scope(&mut self, out: &mut [Frame; reel_audio::SCOPE_FRAMES]) {
        match self.output.as_ref() {
            Some(o) => o.status.scope(out),
            None => out.fill([0.0; 2]),
        }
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
        if let Some(why) = self.system.as_deref().and_then(|s| crate::panel::tablet::refused(s, true)) {
            return Err(why);
        }
        let input = reel_audio::start_input(id, first)?;
        let rate = input.rate;
        self.input = Some(input);
        Ok(rate)
    }

    fn close_input(&mut self) {
        self.play_input(false);
        self.input = None;
    }

    fn play_input(&mut self, on: bool) -> bool {
        let live = match (&mut self.input, on) {
            (Some(i), true) => i.live.take().map(|frames| Live { frames, rate: i.rate }),
            _ => None,
        };
        let found = live.is_some();
        self.intake.as_mut().is_some_and(|l| l.send(live)) && found
    }

    fn intake(&self) -> Option<Arc<IntakeShared>> {
        self.intake.as_ref().map(|l| l.shared())
    }

    fn seq_shared(&self) -> Option<Arc<SeqShared>> {
        self.shared.clone()
    }

    fn open_midi_out(&mut self, id: &str) -> Result<String, String> {
        self.close_midi_out();
        let Some(from) = self.midi_from.take() else {
            return Err("it opens with the sound output".into());
        };
        match reel_audio::open_midi_output(id, from) {
            Ok(out) => {
                let label = out.label.clone();
                self.midi_out = Some(out);
                self.send(Command::Midi(MidiCmd::Port(true)));
                Ok(label)
            }
            Err((why, from)) => {
                self.midi_from = Some(from);
                Err(why)
            }
        }
    }

    fn close_midi_out(&mut self) {
        let Some(out) = self.midi_out.take() else { return };
        self.send(Command::Midi(MidiCmd::Port(false)));
        let old = out.close();
        if self.midi_from.is_none() {
            self.midi_from = old;
        }
    }

    fn list_midi_outputs(&mut self) -> Result<Vec<DeviceEntry>, String> {
        reel_audio::list_midi_outputs()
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

    fn mixdown(&self) -> Option<Rc<MixdownPanel>> {
        self.mixdown.clone()
    }

    fn timing(&self) -> Option<reel_audio::Timing> {
        self.output.as_ref().map(|o| o.status.timing())
    }
}
