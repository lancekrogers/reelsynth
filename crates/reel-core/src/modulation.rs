//! What the modulator of a sound does to its values, block by block.

use crate::sound::{ModKind, Module};
use reel_dsp::lfo::{Lfo, Shape, lfo_hz};
use reel_dsp::{Env, Params};

/// The module a value or velocity modulator moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Engine,
    Envelope,
    Effect,
}

impl Target {
    pub const ALL: [Target; 3] = [Target::Engine, Target::Envelope, Target::Effect];

    pub fn name(self) -> &'static str {
        match self {
            Target::Engine => "engine",
            Target::Envelope => "envelope",
            Target::Effect => "effect",
        }
    }
}

/// Shapes the value modulator offers, in encoder order.
pub const VALUE_SHAPES: [Shape; 4] = [Shape::Square, Shape::Ramp, Shape::Saw, Shape::Sine];
/// Shapes the tremolo offers, in encoder order.
pub const TREMOLO_SHAPES: [Shape; 5] = [Shape::Sine, Shape::Saw, Shape::Exp, Shape::Square, Shape::Blip];
/// Largest pitch swing of the tremolo, in semitones each way.
pub const TREMOLO_PITCH: f64 = 2.0;
/// Longest fade-in of the tremolo after a note starts, in seconds.
pub const TREMOLO_FADE: f64 = 4.0;

/// Which of `n` states a 0-to-1 value picks.
pub fn state(v: f32, n: usize) -> usize {
    ((v.clamp(0.0, 1.0) * (n as f32 - 0.001)) as usize).min(n - 1)
}

/// A 0-to-1 value as -1 to 1, with 0.5 at zero.
pub fn bipolar(v: f32) -> f32 {
    (v.clamp(0.0, 1.0) - 0.5) * 2.0
}

/// How a modulator's SHIFT row reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub shape: Shape,
    pub tempo: bool,
    pub free: bool,
}

pub fn options(m: &Module<ModKind>) -> Options {
    let shape = match m.kind {
        ModKind::Tremolo => TREMOLO_SHAPES[state(m.shifted[0], TREMOLO_SHAPES.len())],
        _ => VALUE_SHAPES[state(m.shifted[0], VALUE_SHAPES.len())],
    };
    Options { shape, tempo: state(m.shifted[1], 2) == 1, free: state(m.shifted[2], 2) == 1 }
}

/// The value and velocity modulators' destination: module and which of its four values.
pub fn destination(m: &Module<ModKind>) -> (Target, usize) {
    (Target::ALL[state(m.params[2], 3)], state(m.params[3], 4))
}

/// The sound's values as the modulator leaves them for one block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Applied {
    pub params: Params,
    pub env: Env,
    pub effect: [f32; 4],
    /// Pitch offset in semitones.
    pub pitch: f64,
    /// Level at the block's end, 0 to 1.
    pub gain: f32,
    pub velocity_curve: f32,
}

/// The values a sound has before modulation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Base {
    pub params: Params,
    pub env: Env,
    pub effect: [f32; 4],
}

/// The running state of a sound's modulator.
#[derive(Clone, Copy, Debug, Default)]
pub struct Modulation {
    lfo: Lfo,
    /// Seconds since the last note started.
    since: f64,
    velocity: f32,
}

const TIME_LO: f32 = 0.002;
const TIME_HI: f32 = 60.0;

fn time_pos(t: f32) -> f32 {
    ((t.max(TIME_LO) / TIME_LO).ln() / (TIME_HI / TIME_LO).ln()).clamp(0.0, 1.0)
}

fn pos_time(p: f32) -> f32 {
    TIME_LO * (TIME_HI / TIME_LO).powf(p.clamp(0.0, 1.0))
}

fn nudge_env(env: Env, i: usize, by: f32) -> Env {
    let mut e = env;
    match i {
        0 => e.attack = pos_time(time_pos(e.attack) + by).max(Env::MIN_ATTACK),
        1 => e.decay = pos_time(time_pos(e.decay) + by),
        2 => e.sustain = (e.sustain + by).clamp(0.0, 1.0),
        _ => e.release = pos_time(time_pos(e.release) + by).max(Env::MIN_RELEASE),
    }
    e
}

impl Modulation {
    pub fn phase(&self) -> f64 {
        self.lfo.phase
    }

    /// A note started: the oscillator restarts unless it runs free.
    pub fn note_on(&mut self, m: &Module<ModKind>, velocity: f32) {
        self.velocity = velocity.clamp(0.0, 1.0);
        self.since = 0.0;
        if m.on && m.kind != ModKind::Velocity && !options(m).free {
            self.lfo.reset();
        }
    }

    /// Moves on by `frames` and returns the values for them.
    pub fn block(&mut self, m: &Module<ModKind>, base: &Base, frames: usize, rate: f32, tempo: f64) -> Applied {
        let mut out = Applied {
            params: base.params,
            env: base.env,
            effect: base.effect,
            pitch: 0.0,
            gain: 1.0,
            velocity_curve: reel_dsp::VELOCITY_CURVE,
        };
        self.since += frames as f64 / rate as f64;
        if !m.on {
            return out;
        }
        let o = options(m);
        let hz = lfo_hz(m.params[0], o.tempo.then_some(tempo));
        match m.kind {
            ModKind::Value => {
                self.lfo.advance(hz, frames, rate);
                let by = bipolar(m.params[1]) * o.shape.at(self.lfo.phase);
                apply(&mut out, destination(m), by);
            }
            ModKind::Tremolo => {
                self.lfo.advance(hz, frames, rate);
                let fade_time = m.params[3].clamp(0.0, 1.0) as f64 * TREMOLO_FADE;
                let fade = if fade_time > 0.0 { (self.since / fade_time).min(1.0) as f32 } else { 1.0 };
                let w = o.shape.at(self.lfo.phase) * fade;
                out.pitch = bipolar(m.params[1]) as f64 * TREMOLO_PITCH * w as f64;
                let depth = bipolar(m.params[2]);
                out.gain = (1.0 + 0.5 * depth * w - 0.5 * depth.abs()).clamp(0.0, 1.0);
            }
            ModKind::Velocity => {
                apply(&mut out, destination(m), bipolar(m.params[0]) * self.velocity);
                out.velocity_curve = m.params[1].clamp(0.0, 1.0);
            }
        }
        out
    }
}

fn apply(out: &mut Applied, (target, i): (Target, usize), by: f32) {
    match target {
        Target::Engine => out.params[i] = (out.params[i] + by).clamp(0.0, 1.0),
        Target::Envelope => out.env = nudge_env(out.env, i, by),
        Target::Effect => out.effect[i] = (out.effect[i] + by).clamp(0.0, 1.0),
    }
}
