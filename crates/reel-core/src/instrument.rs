use crate::modulation::{Base, Modulation, Target, destination};
use crate::sound::{EffectKind, ModKind, Module};
use reel_dsp::fx::Effects;
use reel_dsp::{Env, Frame, Kind, Params, Play, Synth};

/// What a real-time audio callback drives: commands arrive between blocks, then a block of
/// interleaved frames is rendered. Neither may allocate, lock or block.
pub trait Render: Send + 'static {
    type Command: Send + 'static;

    fn apply(&mut self, cmd: Self::Command);

    /// Fills `out` (interleaved, `channels` per frame) with the next frames.
    fn render(&mut self, out: &mut [f32], channels: usize);
}

/// A sound as the callback plays it: engine, its values, envelope, play settings, effect and
/// modulator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voice {
    pub engine: Kind,
    pub params: Params,
    pub env: Env,
    pub play: Play,
    pub effect: Module<EffectKind>,
    pub modulator: Module<ModKind>,
}

/// A command to the instrument from the panel, a MIDI thread or a test.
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
    /// A command to the tape; the instrument alone ignores it.
    Tape(reel_tape::TapeCmd),
}

/// Largest block rendered at once; longer device buffers are rendered in pieces.
pub const MAX_BLOCK: usize = 1024;
/// Frames between updates of the modulator.
pub const MOD_BLOCK: usize = 64;
const DEFAULT_TEMPO: f64 = 120.0;

/// The playing instrument: one voice pool per engine, made up front so changing the sound or
/// the engine allocates nothing. A pool whose engine is no longer selected keeps rendering until
/// its last voice has died away, so a swap never cuts a ringing note.
pub struct Instrument {
    synths: [Synth; 3],
    current: usize,
    voice: Voice,
    modulation: Modulation,
    effects: Effects,
    gain: f32,
    tempo: f64,
    mono: Vec<f32>,
    sum: Vec<f32>,
    stereo: Vec<Frame>,
    rate: f32,
}

/// Whether modulator `m` moves the envelope of sounding notes.
fn moves_env(m: &Module<ModKind>) -> bool {
    m.on && matches!(m.kind, ModKind::Value | ModKind::Velocity) && destination(m).0 == Target::Envelope
}

/// How much velocity changes a note's level under modulator `m`.
fn curve(m: &Module<ModKind>) -> f32 {
    if m.on && m.kind == ModKind::Velocity { m.params[1].clamp(0.0, 1.0) } else { reel_dsp::VELOCITY_CURVE }
}

fn index(kind: Kind) -> usize {
    Kind::ALL.iter().position(|k| *k == kind).unwrap_or(0)
}

impl Instrument {
    pub fn new(rate: f32) -> Self {
        let env = Env { attack: 0.005, decay: 0.3, sustain: 0.7, release: 0.3 };
        let synths = Kind::ALL.map(|k| Synth::new(k, crate::sound::default_params(k), env, rate));
        let voice = Voice {
            engine: Kind::Fm,
            params: crate::sound::default_params(Kind::Fm),
            env,
            play: Play::default(),
            effect: Module::off(EffectKind::Delay),
            modulator: Module::off(ModKind::Value),
        };
        Instrument {
            synths,
            current: 0,
            voice,
            modulation: Modulation::default(),
            effects: Effects::new(rate),
            gain: 1.0,
            tempo: DEFAULT_TEMPO,
            mono: vec![0.0; MAX_BLOCK],
            sum: vec![0.0; MAX_BLOCK],
            stereo: vec![[0.0; 2]; MAX_BLOCK],
            rate,
        }
    }

    /// An instrument already playing `sound`.
    pub fn with_sound(rate: f32, sound: &crate::Sound) -> Self {
        let mut i = Instrument::new(rate);
        i.apply(sound.command());
        i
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
        self.synths.iter().map(Synth::active_voices).sum()
    }

    fn set_voice(&mut self, v: Voice) {
        let next = index(v.engine);
        if next != self.current {
            self.synths[self.current].all_notes_off();
            self.current = next;
        }
        let was_moving = moves_env(&self.voice.modulator);
        let s = &mut self.synths[next];
        s.params = v.params;
        s.env = v.env;
        if was_moving && !moves_env(&v.modulator) {
            s.set_env_live(v.env);
        }
        s.set_play(v.play);
        s.set_pitch_offset(0.0);
        s.set_velocity_curve(curve(&v.modulator));
        self.voice = v;
    }

    /// Renders `frames` frames of every sounding pool into `self.stereo`, with the modulator and
    /// the effect, one modulator block at a time.
    fn render_block(&mut self, frames: usize) {
        let v = self.voice;
        let base = Base { params: v.params, env: v.env, effect: v.effect.params };
        let moves_env = moves_env(&v.modulator);
        let mut at = 0;
        while at < frames {
            let n = (frames - at).min(MOD_BLOCK);
            let a = self.modulation.block(&v.modulator, &base, n, self.rate, self.tempo);
            let s = &mut self.synths[self.current];
            s.params = a.params;
            if moves_env {
                s.set_env_live(a.env);
            }
            s.set_pitch_offset(a.pitch);
            s.set_velocity_curve(a.velocity_curve);
            let sum = &mut self.sum[..n];
            sum.fill(0.0);
            for (i, s) in self.synths.iter_mut().enumerate() {
                if i != self.current && s.active_voices() == 0 {
                    continue;
                }
                let mono = &mut self.mono[..n];
                s.render(mono);
                for (a, b) in sum.iter_mut().zip(mono.iter()) {
                    *a += *b;
                }
            }
            let out = &mut self.stereo[at..at + n];
            let (from, to) = (self.gain, a.gain);
            for (k, (f, x)) in out.iter_mut().zip(sum.iter()).enumerate() {
                let g = if from == to { to } else { from + (to - from) * (k + 1) as f32 / n as f32 };
                *f = [*x * g, *x * g];
            }
            self.gain = to;
            let kind = v.effect.on.then(|| v.effect.kind.fx());
            let synced = v.effect.shifted[0] >= 0.5;
            self.effects.process(kind, a.effect, self.tempo, synced, out);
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
                self.modulation.note_on(&self.voice.modulator, v);
                self.synths[self.current].note_on(note.min(127), v);
            }
            Command::NoteOff { note } => {
                for s in &mut self.synths {
                    s.note_off(note);
                }
            }
            Command::Bend(b) => {
                for s in &mut self.synths {
                    s.set_bend(b);
                }
            }
            Command::Sound(v) => self.set_voice(v),
            Command::AllNotesOff => {
                for s in &mut self.synths {
                    s.all_notes_off();
                }
            }
            Command::Tempo(bpm) => {
                if bpm.is_finite() {
                    self.tempo = bpm.clamp(20.0, 400.0);
                }
            }
            Command::Tape(_) => {}
        }
    }

    fn render(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        for chunk in out.chunks_mut(MAX_BLOCK * channels) {
            let frames = chunk.len() / channels;
            self.render_block(frames);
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
