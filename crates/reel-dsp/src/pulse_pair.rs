//! Two pulse waves through a low-pass: the second at its own level and interval, both widths
//! swept slowly. Values: filter, amplitude, second pulse, modulation.

use crate::shape::{LowPass, blep, state};
use crate::{Params, note_hz};

/// Semitones the second pulse can stand above the first.
pub const INTERVALS: usize = 25;
/// How far into its cycle the second pulse starts, so that in unison the two make a step.
const SECOND_START: f64 = 0.25;
/// The widest and narrowest a pulse gets, as a share of its cycle.
const WIDTH: (f64, f64) = (0.5, 0.08);
/// How fast the widths are swept, in Hz.
pub const SWEEP_HZ: f64 = 0.9;
/// Samples between updates of the widths.
const CONTROL: u32 = 16;

/// Semitones the second pulse stands above the first.
pub fn pulse_interval(v: f32) -> usize {
    state(v, INTERVALS)
}

/// The two widths at `t` seconds for a modulation value, as shares of a cycle: each swept from
/// half down toward narrow, in turn.
pub fn pulse_widths(v: f32, t: f64) -> [f64; 2] {
    let depth = (WIDTH.0 - WIDTH.1) * v.clamp(0.0, 1.0) as f64;
    let s = (std::f64::consts::TAU * SWEEP_HZ * t).cos();
    [WIDTH.0 - depth * 0.5 * (1.0 - s), WIDTH.0 - depth * 0.5 * (1.0 + s)]
}

/// A pulse high for `width` of its cycle, at `ph` with a phase step of `dt`, without the
/// constant part its width leaves, and full scale while high.
pub fn pulse(ph: f64, width: f64, dt: f64) -> f64 {
    let low = -width / (1.0 - width);
    let step = 0.5 * (1.0 - low);
    let x = if ph < width { 1.0 } else { low };
    x + step * (blep(ph, dt) - blep((ph - width).rem_euclid(1.0), dt))
}

pub struct PulsePairVoice {
    phase: [f64; 2],
    base: f64,
    inc: f64,
    interval: f64,
    width: [f64; 2],
    t: f64,
    dt: f64,
    wait: u32,
    rate: f32,
    filter: LowPass,
    key: (f32, f32),
}

impl PulsePairVoice {
    pub fn new(note: u8, _p: &Params, sr: f32) -> Self {
        let base = note_hz(note as f32) as f64 / sr as f64;
        PulsePairVoice {
            phase: [0.0, SECOND_START],
            base,
            inc: base,
            interval: 1.0,
            width: [0.5; 2],
            t: 0.0,
            dt: 1.0 / sr as f64,
            wait: 0,
            rate: sr,
            filter: LowPass::new(),
            key: (f32::NAN, f32::NAN),
        }
    }

    pub fn set_ratio(&mut self, ratio: f64) {
        self.inc = self.base * ratio;
    }

    pub fn offset(&mut self, cycles: f64) {
        for p in &mut self.phase {
            *p = (*p + cycles).fract();
        }
    }

    fn control(&mut self, p: &Params) {
        if self.key.0 != p[2] {
            self.interval = 2f64.powf(pulse_interval(p[2]) as f64 / 12.0);
        }
        self.key = (p[2], p[3]);
        self.width = pulse_widths(p[3], self.t);
        self.wait = CONTROL;
    }

    pub fn tick(&mut self, p: &Params) -> f32 {
        if self.wait == 0 || self.key != (p[2], p[3]) {
            self.control(p);
        }
        self.wait -= 1;
        self.t += self.dt;
        self.filter.follow(p[0], self.inc, self.rate);
        let incs = [self.inc, self.inc * self.interval];
        let second = p[1].clamp(0.0, 1.0) as f64;
        let a = pulse(self.phase[0], self.width[0], incs[0]);
        let b = if second > 0.0 { pulse(self.phase[1], self.width[1], incs[1]) } else { 0.0 };
        for (ph, inc) in self.phase.iter_mut().zip(incs) {
            *ph = (*ph + inc).fract();
        }
        self.filter.tick(((a + second * b) / (1.0 + second)) as f32)
    }
}
