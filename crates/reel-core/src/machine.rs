use crate::click_sync::ClickSync;
use crate::clock::Clock;
use crate::instrument::{Command, Instrument, MAX_BLOCK, Render};
use crate::intake::IntakeFeed;
use crate::midi_out::{MidiOut, Origin};
use crate::mixdown::MixdownAudio;
use crate::mixer::{Master, Mix, MixShared};
use crate::outs::Router;
use crate::samples::SampleFeed;
use crate::seq::{PULSES_PER_STEP, STEPS_PER_BEAT, SeqCmd, SeqShared, Sequencer};
use crate::tape_follow::TapeFollow;
use reel_dsp::Frame;
use reel_tape::live::LiveAudio;
use reel_tape::{TapeCmd, Transport};
use rtrb::Producer;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// Seconds without a pulse after which a MIDI clock no longer moves the tape's speed.
const CLOCK_GONE: f64 = 0.5;

/// The instrument played into the tape: the keys' sound is recorded when a track records and
/// heard with the tape's playback.
pub struct Machine {
    rate: f64,
    instrument: Instrument,
    tape: Transport,
    live: Vec<f32>,
    keys: Vec<Frame>,
    mixed: Vec<Frame>,
    samples: Option<SampleFeed>,
    clicks: Vec<Frame>,
    seq: Sequencer,
    clock: Clock,
    tempo_sent: f64,
    seq_was_playing: bool,
    /// The beat count when a MIDI stop paused the sequence.
    paused_steps: Option<f64>,
    shared: Arc<SeqShared>,
    midi_out: MidiOut,
    mix: Mix,
    master: Master,
    mix_shared: Arc<MixShared>,
    mixdown: Option<MixdownAudio>,
    click: ClickSync,
    outs: Router,
    /// The tape's speed follows the MIDI clock.
    leads_tape: bool,
    follow: TapeFollow,
}

/// Plays `c` and passes notes to the MIDI output.
fn emit(instrument: &mut Instrument, midi: &mut MidiOut, c: Command) {
    if midi.pass(&c) {
        instrument.apply(c);
    }
}

impl Machine {
    pub fn new(rate: f32, tape: LiveAudio) -> Machine {
        Machine {
            rate: rate.max(1.0) as f64,
            instrument: Instrument::new(rate),
            tape: Transport::new(rate, tape),
            live: vec![0.0; MAX_BLOCK * 2],
            keys: vec![[0.0; 2]; MAX_BLOCK],
            mixed: vec![[0.0; 2]; MAX_BLOCK],
            samples: None,
            clicks: vec![[0.0; 2]; MAX_BLOCK],
            seq: Sequencer::new(),
            clock: Clock::new(rate),
            tempo_sent: 0.0,
            seq_was_playing: false,
            paused_steps: None,
            shared: SeqShared::new(),
            midi_out: MidiOut::new(None),
            mix: Mix::default(),
            master: Master::new(rate),
            mix_shared: MixShared::new(),
            mixdown: None,
            click: ClickSync::new(rate, MAX_BLOCK),
            outs: Router::new(rate),
            leads_tape: false,
            follow: TapeFollow::default(),
        }
        .shared_now()
    }

    fn shared_now(mut self) -> Machine {
        self.seq.share(self.shared.clone());
        self.instrument.mixed_later();
        self
    }

    /// The same machine drawing its bit patterns from `number`.
    pub fn with_machine_number(mut self, number: u64) -> Machine {
        self.instrument.set_machine(number);
        self
    }

    /// The same machine sending the notes it plays to a MIDI output through `out`.
    pub fn with_midi_out(mut self, out: Producer<[u8; 3]>) -> Machine {
        self.midi_out = MidiOut::new(Some(out));
        self
    }

    /// The same machine recording and playing mixdowns through `audio`, reporting to its
    /// shared state.
    pub fn with_mixdown(mut self, audio: MixdownAudio, shared: Arc<MixShared>) -> Machine {
        self.mixdown = Some(audio);
        self.mix_shared = shared;
        self
    }

    /// What the panel reads back about the mix: levels and the mixdown.
    pub fn mix_shared(&self) -> Arc<MixShared> {
        self.mix_shared.clone()
    }

    pub fn mix(&self) -> &Mix {
        &self.mix
    }

    /// What the panel reads back about the sequencer and the tempo.
    pub fn seq_shared(&self) -> Arc<SeqShared> {
        self.shared.clone()
    }

    pub fn sequencer(&self) -> &Sequencer {
        &self.seq
    }

    fn seq_cmd(&mut self, c: SeqCmd) {
        let (seq, inst, midi) = (&mut self.seq, &mut self.instrument, &mut self.midi_out);
        let out = &mut |c| emit(inst, midi, c);
        match c {
            SeqCmd::Phrase(p) => seq.set_phrase(p, out),
            SeqCmd::Arm(on) => seq.arm(on, out),
            SeqCmd::Entry(on) => seq.set_entry(on),
            SeqCmd::Start(root) => seq.start_latched(root, out),
            SeqCmd::Stop => seq.stop(out),
            SeqCmd::Clear => seq.clear(out),
            SeqCmd::Spin(steps) => seq.spin(steps),
            SeqCmd::Tempo { bpm, follows_tape, midi_clock, metronome } => {
                seq.set_clocked(midi_clock);
                if bpm.is_finite() {
                    self.clock.bpm = bpm.clamp(crate::clock::SLOWEST_BPM, crate::clock::FASTEST_BPM);
                }
                self.clock.follows_tape = follows_tape;
                self.clock.midi_clock = midi_clock;
                self.clock.metronome = if metronome.is_finite() { metronome.clamp(0.0, 1.0) } else { 0.0 };
            }
            SeqCmd::Pulse if self.clock.midi_clock => {
                self.click.clock(1.0 / PULSES_PER_STEP);
                self.follow.clock();
                let waiting = seq.waiting();
                let steps = self.clock.pulse();
                let steps = if waiting { 0.0 } else { steps };
                seq.advance(steps, out);
                self.clock.count(steps);
            }
            SeqCmd::Pulse => {}
            SeqCmd::ClockStart if self.clock.midi_clock => {
                self.paused_steps = None;
                seq.restart(out);
                self.clock.restart();
                self.click.start(0.0);
                self.clock.clear_nudge();
            }
            SeqCmd::ClockStop if self.clock.midi_clock => {
                if seq.playing() {
                    self.paused_steps = Some(self.clock.steps());
                }
                seq.pause(out);
            }
            SeqCmd::ClockContinue if self.clock.midi_clock => {
                if seq.resume() {
                    self.clock.resume_at(self.paused_steps.unwrap_or(0.0));
                    self.click.start(self.clock.steps());
                    self.seq_was_playing = true;
                }
                self.paused_steps = None;
            }
            SeqCmd::ClockStart | SeqCmd::ClockStop | SeqCmd::ClockContinue => {}
            SeqCmd::Nudge(pulses) => self.nudge(pulses as f64),
            SeqCmd::NudgeFine(quarters) => self.nudge(quarters as f64 / 4.0),
            SeqCmd::Click(rate) => self.click.set(rate),
            SeqCmd::TapeFollows(on) => {
                if on != self.leads_tape {
                    self.follow.reset();
                }
                self.leads_tape = on;
            }
        }
    }

    /// Moves the beat by `pulses` MIDI clocks. On the tempo set here that takes something playing,
    /// and waits while the tape records, whose take would bend.
    fn nudge(&mut self, pulses: f64) {
        let clocked = self.clock.midi_clock;
        if !clocked && (!self.clock.running() || self.tape.recording()) {
            return;
        }
        let steps = self.clock.nudge(pulses);
        let (seq, inst, midi) = (&mut self.seq, &mut self.instrument, &mut self.midi_out);
        seq.advance(steps, &mut |c| emit(inst, midi, c));
        self.clock.count(steps);
        self.click.shift(pulses / PULSES_PER_STEP);
        self.midi_out.nudge(pulses / PULSES_PER_STEP);
        if !clocked || self.leads_tape {
            let (beat, _) = self.clock.heard_beat(self.clock.effective(self.tape.speed()), self.tape.speed());
            self.tape.nudge(beat * pulses / 24.0);
        }
    }

    /// Sets the tape's speed from the MIDI clock, when it is to follow and the clock is there.
    fn follow_clock(&mut self, frames: usize) {
        if !self.leads_tape {
            return;
        }
        if let Some((bpm, quiet)) = self.clock.heard()
            && quiet < CLOCK_GONE
        {
            let seconds = frames as f64 / self.rate;
            let speed = self.follow.speed(bpm, self.clock.bpm, seconds, self.tape.playing());
            self.tape.apply(TapeCmd::Speed(speed));
        }
    }

    /// Plays `frames` of the keys into `self.live` from `from`, stopping at every sequencer event
    /// and beat so each lands on its frame.
    fn play_keys(&mut self, from: usize, frames: usize) {
        let bpm = self.clock.effective(self.tape.speed());
        if bpm != self.tempo_sent {
            self.instrument.apply(Command::Tempo(bpm));
            self.tempo_sent = bpm;
            self.shared.bpm.store(bpm.to_bits(), Ordering::Relaxed);
        }
        let per_frame = self.clock.steps_per_frame(bpm);
        let mut done = 0;
        while done < frames {
            let mut n = frames - done;
            if per_frame > 0.0 {
                let until = self.seq.until_next().min(self.clock.until_beat());
                if until.is_finite() {
                    n = n.min(((until / per_frame - 1e-6).ceil() as usize).max(1));
                }
            }
            let at = from + done;
            self.midi_out.clocks(n, per_frame);
            self.instrument.render(&mut self.live[at * 2..(at + n) * 2], 2);
            if !self.clock.tape_grid {
                self.clock.mix_click(&mut self.clicks[at..at + n]);
            }
            self.clock.frames_passed(n);
            if per_frame > 0.0 {
                let steps = self.clock.pay(n as f64 * per_frame);
                let (seq, inst, midi) = (&mut self.seq, &mut self.instrument, &mut self.midi_out);
                seq.advance(steps, &mut |c| emit(inst, midi, c));
                self.clock.count(steps);
            }
            done += n;
        }
    }

    fn follow_running(&mut self) {
        let (seq, inst, midi) = (&mut self.seq, &mut self.instrument, &mut self.midi_out);
        seq.settle(&mut |c| emit(inst, midi, c));
        let playing = self.seq.playing();
        if playing && !self.seq_was_playing {
            self.clock.restart();
        }
        self.seq_was_playing = playing;
        self.clock.run(playing || self.tape.playing());
        self.click.run(self.clock.running());
        let leads = self.clock.follows_tape && !self.clock.midi_clock;
        self.midi_out.follow(leads, self.clock.running(), self.song_place());
        self.shared.beats.store(self.clock.beats(), Ordering::Relaxed);
    }

    /// Steps from the song's origin to the tape's head; with the tape still, the steps counted.
    fn song_place(&self) -> f64 {
        if !self.tape.playing() {
            return self.clock.steps();
        }
        let origin = match self.midi_out.send.origin {
            Origin::TapeStart => None,
            Origin::LoopIn => self.tape.loop_in(),
        };
        (self.tape.head() - origin.unwrap_or(0) as f64) / self.clock.tape_beat() * STEPS_PER_BEAT
    }

    /// The same machine taking recordings for its samplers from `feed`.
    pub fn with_samples(mut self, feed: SampleFeed) -> Machine {
        self.samples = Some(feed);
        self
    }

    /// The same machine taking the sound input for its engines from `feed`.
    pub fn with_intake(mut self, feed: IntakeFeed) -> Machine {
        self.instrument.set_intake(feed);
        self
    }

    pub fn instrument(&self) -> &Instrument {
        &self.instrument
    }

    pub fn transport(&self) -> &Transport {
        &self.tape
    }
}

impl Render for Machine {
    type Command = Command;

    fn apply(&mut self, cmd: Command) {
        if let Some(feed) = &mut self.samples {
            feed.poll(&mut self.instrument);
        }
        match cmd {
            Command::Tape(c) => self.tape.apply(c),
            Command::Mix(mix) => {
                self.mix = mix;
                self.tape.set_gains(mix.track_gains());
            }
            Command::Mixdown(c) => {
                if let Some(m) = &mut self.mixdown {
                    m.apply(c);
                }
            }
            Command::Seq(c) => self.seq_cmd(c),
            Command::Outs(o) => self.outs.set(o),
            Command::Midi(c) => {
                if self.midi_out.apply(c) {
                    self.instrument.apply(Command::AllNotesOff);
                }
            }
            Command::Tempo(bpm) => self.seq_cmd(SeqCmd::Tempo {
                bpm,
                follows_tape: self.clock.follows_tape,
                midi_clock: self.clock.midi_clock,
                metronome: self.clock.metronome,
            }),
            Command::NoteOn { note, velocity } if self.seq.takes(note) => {
                let (seq, inst, midi) = (&mut self.seq, &mut self.instrument, &mut self.midi_out);
                seq.key(note, velocity, true, &mut |c| emit(inst, midi, c));
            }
            Command::NoteOff { note } if self.seq.holds(note) => {
                let (seq, inst, midi) = (&mut self.seq, &mut self.instrument, &mut self.midi_out);
                seq.key(note, 0.0, false, &mut |c| emit(inst, midi, c));
            }
            c => emit(&mut self.instrument, &mut self.midi_out, c),
        }
    }

    fn render(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        if let Some(feed) = &mut self.samples {
            feed.poll(&mut self.instrument);
        }
        let apart = self.outs.needs_tracks(channels);
        self.tape.set_apart(apart);
        for chunk in out.chunks_mut(MAX_BLOCK * channels) {
            let frames = chunk.len() / channels;
            self.clock.tape_grid = self.tape.playing();
            self.follow_clock(frames);
            self.follow_running();
            self.clicks[..frames].fill([0.0; 2]);
            self.play_keys(0, frames);
            self.click.process(frames, self.clock.steps_per_frame(self.tempo_sent));
            let live = &self.live[..frames * 2];
            for (k, f) in self.keys[..frames].iter_mut().zip(live.as_chunks::<2>().0) {
                *k = [f[0], f[1]];
            }
            let (beat, on_lines) = self.clock.heard_beat(self.tempo_sent, self.tape.speed());
            self.tape.set_beat(beat, on_lines);
            self.tape.process_apart(&self.keys[..frames], &mut self.mixed[..frames], Some(&mut self.clicks[..frames]));
            self.mix_shared.note_tracks(self.tape.take_peaks());
            self.mix_shared.note_sample_head(self.instrument.sample_head());
            self.master.process(&self.mix, self.tempo_sent, &mut self.mixed[..frames], Some(&self.mix_shared));
            let beside = apart.then(|| self.outs.beside(frames));
            if let Some(m) = &mut self.mixdown {
                m.record(&self.mixed[..frames]);
                m.play(&mut self.mixed[..frames], beside);
            }
            self.tape.take_heard(&self.mixed[..frames]);
            self.instrument.hear_main(&self.mixed[..frames]);
            if self.clock.tape_grid {
                let (heads, speeds) = self.tape.last_motion(frames);
                self.clock.tape_clicks(heads, speeds, &mut self.clicks[..frames]);
                self.shared.beats.store(self.clock.beats(), Ordering::Relaxed);
            }
            if let Some(feed) = &mut self.samples {
                feed.tap(&self.mixed[..frames]);
            }
            if apart {
                self.outs.add(self.tape.stems(), &self.clicks[..frames]);
            }
            for (m, c) in self.mixed[..frames].iter_mut().zip(&self.clicks[..frames]) {
                m[0] += c[0];
                m[1] += c[1];
            }
            self.master.volume(self.mix.volume, &mut self.mixed[..frames]);
            for (frame, m) in chunk.chunks_mut(channels).zip(&self.mixed[..frames]) {
                if channels == 1 {
                    frame[0] = 0.5 * (m[0] + m[1]);
                    continue;
                }
                for (c, x) in frame.iter_mut().enumerate() {
                    *x = m[c % 2];
                }
            }
        }
    }

    fn finish(&mut self, out: &mut [f32], channels: usize) {
        self.click.split(out, channels);
        self.outs.lay_out(out, channels, self.tape.stems(), self.tape.recording_on());
    }
}
