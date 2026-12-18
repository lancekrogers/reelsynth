use crate::{Params, note_hz};
use std::f64::consts::{PI, TAU};

const FILTER_TIME: f64 = 0.35;
const MAX_RESONANCE: f64 = 12.0;

pub struct PhaseVoice {
    phase: f64,
    inc: f64,
    base: f64,
    t: f64,
    dt: f64,
}

fn single_knee(ph: f64, d: f64) -> f64 {
    if ph < d { 0.5 * ph / d } else { 0.5 + 0.5 * (ph - d) / (1.0 - d) }
}

fn double_knee(ph: f64, d: f64) -> f64 {
    let half = d.min(0.5);
    if ph < 0.5 {
        if ph < half { 0.5 * ph / half } else { 0.5 }
    } else {
        let q = ph - 0.5;
        if q < half { 0.5 + 0.5 * q / half } else { 1.0 }
    }
}

impl PhaseVoice {
    pub fn new(note: u8, _p: &Params, sr: f32) -> Self {
        let f0 = note_hz(note as f32) as f64;
        let inc = f0 / sr as f64;
        PhaseVoice { phase: 0.0, inc, base: inc, t: 0.0, dt: 1.0 / sr as f64 }
    }

    /// Plays at `ratio` times the pitch the voice was started at, keeping its phase.
    pub fn set_ratio(&mut self, ratio: f64) {
        self.inc = self.base * ratio;
    }

    /// Starts the voice `cycles` periods later in its waveform.
    pub fn offset(&mut self, cycles: f64) {
        self.phase = (self.phase + cycles).fract();
    }

    /// Restarts the filter sweep without resetting the phase.
    pub fn retrigger(&mut self) {
        self.t = 0.0;
    }

    /// Distortion actually applied at time `t`.
    pub fn effective_amount(p: &Params, t: f64) -> f64 {
        let amount = p[1].clamp(0.0, 1.0) as f64;
        let close = p[2].clamp(0.0, 1.0) as f64;
        amount * (1.0 - close * (1.0 - (-t / FILTER_TIME).exp()))
    }

    /// The wave at `ph` (0 to 1 through a cycle) with distortion `amt` and the shape and tilt
    /// in `p`.
    pub fn wave_at(p: &Params, amt: f64, ph: f64) -> f64 {
        let d = 0.5 - 0.49 * amt;
        let shape = p[0].clamp(0.0, 1.0) as f64;
        let tilt = p[3].clamp(0.0, 1.0) as f64;
        let saw = (TAU * single_knee(ph, d)).cos();
        let square = (TAU * double_knee(ph, d)).cos();
        let wave = (1.0 - shape) * saw + shape * square;
        let r = 1.0 + MAX_RESONANCE * amt;
        let res = (PI * ph).sin() * (TAU * r * ph).cos();
        (1.0 - tilt) * wave + tilt * res
    }

    /// The knee of the bent phase for distortion `amt`, as a fraction of the cycle.
    pub fn knee(amt: f64) -> f64 {
        0.5 - 0.49 * amt
    }

    pub fn tick(&mut self, p: &Params) -> f32 {
        let amt = Self::effective_amount(p, self.t);
        let out = Self::wave_at(p, amt, self.phase);
        self.phase = (self.phase + self.inc).fract();
        self.t += self.dt;
        out as f32
    }
}
