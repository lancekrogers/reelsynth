use crate::intake::{Hearing, Intake, IntakeFeed, IntakeShared};
use crate::modulation::{Applied, Base, Modulation, moves_env};
use crate::sound::{EffectKind, ModKind, Module};
use reel_dsp::fx::Effects;
use reel_dsp::input_proc::InputProcessor;
use reel_dsp::sample::Sample;
use reel_dsp::sampler::{DrumSampler, DrumSlice, SLICES, SynthSampler};
use reel_dsp::two_tone::{Tone, first_kit};
use reel_dsp::vocoder::Vocoder;
use reel_dsp::{Env, Frame, Kind, Params, Play, PlayMode, Synth};
use std::sync::Arc;

/// What a real-time audio callback drives: commands arrive between blocks, then a block of
/// interleaved frames is rendered. Neither may allocate, lock or block.
pub trait Render: Send + 'static {
    type Command: Send + 'static;

    fn apply(&mut self, cmd: Self::Command);

    /// Fills `out` (interleaved, `channels` per frame) with the next frames.
    fn render(&mut self, out: &mut [f32], channels: usize);

    /// Changes `out`, the frames of the last `render` (at most `MAX_BLOCK`), as only the device
    /// is to have them. A render that goes anywhere else leaves this out.
    fn finish(&mut self, _out: &mut [f32], _channels: usize) {}
}

/// A sound as the callback plays it: engine, its values, envelope, play settings, effect and
/// modulator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voice {
    pub engine: Kind,
    pub params: Params,
    /// The engine's SHIFT row, where it has one.
    pub engine_shifted: Params,
    pub env: Env,
    pub play: Play,
    pub effect: Module<EffectKind>,
    pub modulator: Module<ModKind>,
}

/// A command to the instrument from the panel, a MIDI thread or a test.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    NoteOn {
        note: u8,
        velocity: f32,
    },
    NoteOff {
        note: u8,
    },
    /// Pitch bend from -1 to 1, scaled by the sound's bend range.
    Bend(f32),
    /// The sound the keys play from now on.
    Sound(Voice),
    AllNotesOff,
    /// Beats per minute for tempo-following effects and modulators.
    Tempo(f64),
    /// One slice of the drum sampler.
    Slice(u8, DrumSlice),
    /// The sound of one key, for an engine that keeps one for each.
    Tone(u8, Tone),
    /// For the sequencers and the clock; the instrument itself ignores it.
    Seq(crate::seq::SeqCmd),
    /// For the MIDI output; the instrument itself ignores it.
    Midi(crate::midi_out::MidiCmd),
    /// Semitones every pitched sound is moved by; drum sounds stay.
    Detune(f32),
    /// Plays the whole recording once from its start (true), or stops it (false).
    Preview(bool),
    /// A command to the tape; the instrument alone ignores it.
    Tape(reel_tape::TapeCmd),
    /// The mixer and master settings; the instrument alone ignores them.
    Mix(crate::mixer::Mix),
    /// Records or plays back a mixdown; the instrument alone ignores it.
    Mixdown(crate::mixdown::MixdownCmd),
    /// What each channel of the output carries; the instrument alone ignores it.
    Outs(crate::outs::Outs),
    /// How the sound input is heard by the engines that work on it.
    Hearing(Hearing),
    /// MIDI controller 1 to 4 moved (0 to 127), for the modulator that listens to them.
    Controller {
        number: u8,
        value: u8,
    },
}

/// Largest block rendered at once; longer device buffers are rendered in pieces.
pub const MAX_BLOCK: usize = 1024;
/// Frames between updates of the modulator.
pub const MOD_BLOCK: usize = 64;
const DEFAULT_TEMPO: f64 = 120.0;
/// Level of a recording played whole for a preview.
const PREVIEW_GAIN: f32 = 0.5;

/// The playing instrument: one voice pool per engine, made up front so changing the sound or
/// the engine allocates nothing. A pool whose engine is no longer selected keeps rendering until
/// its last voice has died away, so a swap never cuts a ringing note.
pub struct Instrument {
    synths: [Synth; Kind::VOICED.len()],
    sampler: SynthSampler,
    drums: DrumSampler,
    sample: Option<Arc<Sample>>,
    sampled: Vec<Frame>,
    scratch: Vec<Frame>,
    preview: Option<usize>,
    intake: Intake,
    processor: InputProcessor,
    vocoder: Vocoder,
    /// The keys down, one bit each, which let the input processor's sound through.
    down: u128,
    /// The input processor's values, for the moment it takes to fade out.
    settings: Params,
    current: usize,
    voice: Voice,
    modulation: Modulation,
    /// What the modulator makes of the sound's values now, and for how many more frames.
    applied: Option<(Applied, usize)>,
    /// Nothing is mixed in after the instrument: its own sound is the main out.
    alone: bool,
    effects: Effects,
    gain: f32,
    out: [f32; 2],
    tempo: f64,
    /// Semitones every pitched sound is moved by.
    detune: f64,
    mono: Vec<f32>,
    sum: Vec<f32>,
    side: Vec<f32>,
    side_sum: Vec<f32>,
    stereo: Vec<Frame>,
    rate: f32,
}

/// How much velocity changes a note's level under modulator `m`.
fn curve(m: &Module<ModKind>) -> f32 {
    if m.on && m.kind == ModKind::Velocity { m.params[1].clamp(0.0, 1.0) } else { reel_dsp::VELOCITY_CURVE }
}

fn index(kind: Kind) -> usize {
    Kind::VOICED.iter().position(|k| *k == kind).unwrap_or(0)
}

/// Whether the sound's notes are played by one of the voice pools.
fn voiced(kind: Kind) -> bool {
    Kind::VOICED.contains(&kind)
}

impl Instrument {
    /// Where the newest note of the sampler in use is, as a fraction of the recording.
    pub fn sample_head(&self) -> Option<f32> {
        let len = self.sample.as_ref().map_or(0, |s| s.len());
        let pos = match self.voice.engine {
            Kind::Sampler => self.sampler.head(),
            Kind::Drums => self.drums.head(),
            _ => None,
        }?;
        (len > 0).then(|| (pos / len as f64).clamp(0.0, 1.0) as f32)
    }

    pub fn new(rate: f32) -> Self {
        let env = Env { attack: 0.005, decay: 0.3, sustain: 0.7, release: 0.3 };
        let mut synths = Kind::VOICED.map(|k| Synth::new(k, crate::sound::default_params(k), env, rate));
        for (key, tone) in first_kit().into_iter().enumerate() {
            synths[index(Kind::TwoTone)].set_tone(key, tone);
        }
        let voice = Voice {
            engine: Kind::Fm,
            params: crate::sound::default_params(Kind::Fm),
            engine_shifted: Kind::Fm.starting_shifted(),
            env,
            play: Play::default(),
            effect: Module::off(EffectKind::Delay),
            modulator: Module::off(ModKind::Value),
        };
        Instrument {
            synths,
            sampler: SynthSampler::new(rate),
            drums: DrumSampler::new(rate),
            sample: None,
            sampled: vec![[0.0; 2]; MAX_BLOCK],
            scratch: vec![[0.0; 2]; MAX_BLOCK],
            preview: None,
            intake: Intake::new(rate, MOD_BLOCK),
            processor: InputProcessor::new(rate),
            vocoder: Vocoder::new(rate),
            down: 0,
            settings: crate::sound::default_params(Kind::InputProcessor),
            current: 0,
            voice,
            modulation: Modulation::new(rate),
            applied: None,
            alone: true,
            effects: Effects::new(rate),
            gain: 1.0,
            out: [1.0; 2],
            tempo: DEFAULT_TEMPO,
            detune: 0.0,
            mono: vec![0.0; MAX_BLOCK],
            sum: vec![0.0; MAX_BLOCK],
            side: vec![0.0; MAX_BLOCK],
            side_sum: vec![0.0; MAX_BLOCK],
            stereo: vec![[0.0; 2]; MAX_BLOCK],
            rate,
        }
    }

    /// The number the bit pattern engine draws its rows from.
    pub fn set_machine(&mut self, number: u64) {
        for s in &mut self.synths {
            s.set_machine(number);
        }
    }

    /// An instrument already playing `sound`, its keys' slices and sounds included.
    pub fn with_sound(rate: f32, sound: &crate::Sound) -> Self {
        let mut i = Instrument::new(rate);
        i.apply(sound.command());
        sound.key_commands().for_each(|c| i.apply(c));
        i
    }

    /// The same instrument taking the sound input from `feed`.
    pub fn with_intake(mut self, feed: IntakeFeed) -> Self {
        self.set_intake(feed);
        self
    }

    /// From now on the main out is what `hear_main` is given, not the instrument's own sound.
    pub(crate) fn mixed_later(&mut self) {
        self.alone = false;
    }

    /// The main out, for a modulator that follows it.
    pub(crate) fn hear_main(&mut self, frames: &[Frame]) {
        self.modulation.hear_main(frames.iter());
    }

    pub fn set_intake(&mut self, feed: IntakeFeed) {
        self.intake.set_feed(feed);
    }

    /// What the input engines report, once an intake is set.
    pub fn intake(&self) -> Option<&IntakeShared> {
        self.intake.shared()
    }

    pub fn rate(&self) -> f32 {
        self.rate
    }

    pub fn engine(&self) -> Kind {
        self.synths[self.current].kind()
    }

    pub fn synth(&self) -> &Synth {
        &self.synths[self.current]
    }

    pub fn tempo(&self) -> f64 {
        self.tempo
    }

    /// Where the modulator's oscillator is in its cycle, 0 to 1.
    pub fn modulator_phase(&self) -> f64 {
        self.modulation.phase()
    }

    pub fn active_voices(&self) -> usize {
        self.synths.iter().map(Synth::active_voices).sum::<usize>()
            + self.sampler.active_voices()
            + self.drums.active_voices()
    }

    /// Puts `sample` in the samplers and hands back the one it replaces, so the caller (not the
    /// audio thread) frees it. Notes playing the old sample stop.
    pub fn install(&mut self, sample: Option<Arc<Sample>>) -> Option<Arc<Sample>> {
        self.sampler.all_notes_off();
        self.drums.all_notes_off();
        self.sampler.stop();
        self.drums.stop();
        self.preview = None;
        std::mem::replace(&mut self.sample, sample)
    }

    pub fn sample(&self) -> Option<&Arc<Sample>> {
        self.sample.as_ref()
    }

    pub fn slices(&self) -> &[DrumSlice; SLICES] {
        &self.drums.slices
    }

    fn set_voice(&mut self, v: Voice) {
        self.applied = None;
        if v.engine != self.voice.engine && self.voice.engine.samples() {
            self.sampler.all_notes_off();
            self.drums.all_notes_off();
        }
        match v.engine {
            Kind::Sampler => {
                self.sampler.params = v.params;
                self.sampler.shifted = v.engine_shifted;
                self.sampler.set_env_live(v.env);
                self.sampler.set_play(v.play);
                self.sampler.set_pitch_offset(self.detune);
            }
            Kind::Drums => {
                self.drums.set_shaper(v.params);
                self.drums.volume = v.play.volume;
            }
            _ => {}
        }
        if v.engine != self.voice.engine {
            self.down = 0;
        }
        if !voiced(v.engine) {
            self.synths[self.current].all_notes_off();
            self.voice = v;
            return;
        }
        let next = index(v.engine);
        if next != self.current {
            self.synths[self.current].all_notes_off();
            self.current = next;
        }
        let was_moving = moves_env(&self.voice.modulator);
        let s = &mut self.synths[next];
        s.params = v.params;
        s.shifted = v.engine_shifted;
        s.env = v.env;
        if was_moving && !moves_env(&v.modulator) {
            s.set_env_live(v.env);
        }
        s.set_play(v.play);
        s.set_pitch_offset(if v.engine.keyed() { 0.0 } else { self.detune });
        s.set_velocity_curve(curve(&v.modulator));
        self.voice = v;
    }

    /// Renders `frames` frames of every sounding pool into `self.stereo`, with the modulator and
    /// the effect, one modulator block at a time.
    fn render_block(&mut self, frames: usize) {
        let v = self.voice;
        let live = v.engine == Kind::InputProcessor;
        let base = Base { params: v.params, env: v.env, effect: v.effect.params, live };
        let moves_env = moves_env(&v.modulator);
        let mut at = 0;
        while at < frames {
            let fresh = self.applied.is_none();
            let (a, left) =
                self.applied.unwrap_or_else(|| (self.modulation.values(&v.modulator, &base, self.tempo), MOD_BLOCK));
            let n = (frames - at).min(left);
            self.applied = (n < left).then_some((a, left - n));
            let sampled = &mut self.sampled[..n];
            sampled.fill([0.0; 2]);
            if let Some(sample) = &self.sample {
                if v.engine == Kind::Sampler || self.sampler.active_voices() > 0 {
                    if v.engine == Kind::Sampler {
                        self.sampler.params = a.params;
                        if moves_env {
                            self.sampler.set_env_live(a.env);
                        }
                        self.sampler.set_pitch_offset(a.pitch + self.detune);
                    }
                    self.sampler.render(sample, sampled);
                }
                if v.engine == Kind::Drums || self.drums.active_voices() > 0 {
                    if v.engine == Kind::Drums {
                        self.drums.set_shaper(a.params);
                    }
                    self.drums.render(sample, sampled, &mut self.scratch[..n]);
                }
                if let Some(at) = self.preview {
                    let end = (at + n).min(sample.len());
                    for (o, x) in sampled.iter_mut().zip(&sample.frames[at.min(end)..end]) {
                        o[0] += PREVIEW_GAIN * x[0];
                        o[1] += PREVIEW_GAIN * x[1];
                    }
                    self.preview = (end < sample.len()).then_some(end);
                }
            }
            let s = &mut self.synths[self.current];
            if voiced(v.engine) {
                s.params = a.params;
                if moves_env {
                    s.set_env_live(a.env);
                }
                s.set_pitch_offset(if v.engine.keyed() { a.pitch } else { a.pitch + self.detune });
            }
            if fresh && v.engine.keyed() {
                let m = &mut self.modulation;
                s.move_tones(|params| m.values(&v.modulator, &Base { params, ..base }, self.tempo).params);
            }
            s.set_velocity_curve(a.velocity_curve);
            let sum = &mut self.sum[..n];
            let side_sum = &mut self.side_sum[..n];
            sum.fill(0.0);
            side_sum.fill(0.0);
            self.intake.read(n);
            let (input, shared, hearing) = self.intake.heard(n);
            let processing = v.engine == Kind::InputProcessor;
            if processing || self.processor.sounding() {
                let open = processing && (self.down != 0 || hearing.always);
                self.processor.process(if processing { &a.params } else { &self.settings }, open, input, sampled);
                if processing {
                    self.settings = a.params;
                }
                if let Some(s) = shared {
                    s.note_reduction(self.processor.reduction());
                }
            }
            for (i, s) in self.synths.iter_mut().enumerate() {
                let vocoding = s.kind() == Kind::Vocoder;
                if (i != self.current || vocoding && v.engine != Kind::Vocoder) && s.active_voices() == 0 {
                    continue;
                }
                let mono = &mut self.mono[..n];
                if vocoding {
                    s.render(mono);
                    let open = s.openness() * s.play().volume;
                    self.vocoder.process(&s.params, mono, open, input, sampled);
                    if let Some(shared) = shared {
                        shared.note_bands(self.vocoder.levels());
                    }
                    continue;
                }
                let side = &mut self.side[..n];
                s.render_stereo(mono, side);
                for (a, b) in sum.iter_mut().zip(mono.iter()) {
                    *a += *b;
                }
                for (a, b) in side_sum.iter_mut().zip(side.iter()) {
                    *a += *b;
                }
            }
            let out = &mut self.stereo[at..at + n];
            self.modulation.play(&v.modulator, n, input);
            let (from, to) = (self.gain, self.gain + (a.gain - self.gain) * n as f32 / left as f32);
            for (k, (((f, x), d), y)) in
                out.iter_mut().zip(sum.iter()).zip(side_sum.iter()).zip(self.sampled.iter()).enumerate()
            {
                let g = if from == to { to } else { from + (to - from) * (k + 1) as f32 / n as f32 };
                *f = [(*x + *d + y[0]) * g, (*x - *d + y[1]) * g];
            }
            self.gain = if n == left { a.gain } else { to };
            let kind = v.effect.on.then(|| v.effect.kind.fx());
            let synced = v.effect.shifted[0] >= 0.5;
            self.effects.process(kind, a.effect, self.tempo, synced, out);
            if self.out != [1.0; 2] || a.out != [1.0; 2] {
                let step = [0, 1].map(|c| (a.out[c] - self.out[c]) / left as f32);
                for (k, f) in out.iter_mut().enumerate() {
                    for c in 0..2 {
                        f[c] *= self.out[c] + step[c] * (k + 1) as f32;
                    }
                }
                let to = [0, 1].map(|c| self.out[c] + step[c] * n as f32);
                self.out = if n == left { a.out } else { to };
            }
            at += n;
        }
    }
}

impl Render for Instrument {
    type Command = Command;

    fn apply(&mut self, cmd: Command) {
        match cmd {
            Command::NoteOn { note, velocity } => {
                let v = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { 1.0 };
                let note = note.min(127);
                let legato = self.voice.play.mode == PlayMode::Legato;
                self.modulation.note_on(&self.voice.modulator, note, v, legato);
                self.applied = None;
                match self.voice.engine {
                    Kind::Sampler => self.sampler.note_on(note, v, self.sample.as_ref().map_or(0, |s| s.len())),
                    Kind::Drums => self.drums.note_on(note, v, self.sample.as_ref().map_or(0, |s| s.len())),
                    Kind::InputProcessor => self.down |= 1 << note,
                    _ => self.synths[self.current].note_on(note, v),
                }
            }
            Command::NoteOff { note } => {
                self.down &= !(1 << note.min(127));
                self.modulation.note_off(note);
                for s in &mut self.synths {
                    s.note_off(note);
                }
                self.sampler.note_off(note);
                self.drums.note_off(note);
            }
            Command::Detune(semis) => {
                self.detune = if semis.is_finite() { semis.clamp(-24.0, 24.0) as f64 } else { 0.0 };
            }
            Command::Bend(b) => {
                for s in &mut self.synths {
                    s.set_bend(b);
                }
                self.sampler.set_bend(b);
            }
            Command::Sound(v) => self.set_voice(v),
            Command::AllNotesOff => {
                self.down = 0;
                self.modulation.all_notes_off();
                for s in &mut self.synths {
                    s.all_notes_off();
                }
                self.sampler.all_notes_off();
                self.drums.all_notes_off();
            }
            Command::Hearing(h) => {
                let gain = if h.gain.is_finite() { h.gain.clamp(0.0, 16.0) } else { 1.0 };
                self.intake.hearing = Hearing { gain, ..h };
            }
            Command::Controller { number, value } => {
                self.modulation.controller((number as usize).wrapping_sub(1), value)
            }
            Command::Preview(on) => self.preview = on.then_some(0),
            Command::Slice(i, s) => {
                if let Some(slot) = self.drums.slices.get_mut(i as usize) {
                    *slot = s;
                }
            }
            Command::Tone(i, t) => {
                if self.voice.engine.keyed() {
                    self.applied = None;
                }
                self.synths[index(Kind::TwoTone)].set_tone(i as usize, t)
            }
            Command::Tempo(bpm) => {
                if bpm.is_finite() {
                    self.tempo = bpm.clamp(20.0, 400.0);
                }
            }
            Command::Tape(_)
            | Command::Seq(_)
            | Command::Midi(_)
            | Command::Mix(_)
            | Command::Mixdown(_)
            | Command::Outs(_) => {}
        }
    }

    fn render(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        for chunk in out.chunks_mut(MAX_BLOCK * channels) {
            let frames = chunk.len() / channels;
            self.render_block(frames);
            if self.alone {
                self.modulation.hear_main(self.stereo[..frames].iter());
            }
            for (frame, x) in chunk.chunks_mut(channels).zip(self.stereo.iter()) {
                if channels == 1 {
                    frame[0] = 0.5 * (x[0] + x[1]);
                    continue;
                }
                for (c, o) in frame.iter_mut().enumerate() {
                    *o = x[c % 2];
                }
            }
        }
    }
}
