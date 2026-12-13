use crate::{Params, note_hz};
use std::f64::consts::TAU;

pub const FM_RATIOS: [f64; 10] = [0.5, 1.0, std::f64::consts::SQRT_2, 2.0, 3.0, 3.5, 4.0, 5.0, 7.0, 9.0];
const MAX_INDEX: f64 = 8.0;
const DETUNE_CENTS: f64 = 15.0;
const DETUNE_SPREAD: [f64; 4] = [0.0, 0.3, 1.0, -0.6];
/// Operator feedback is delayed by this time at any internal rate, so the timbre does not
/// depend on oversampling.
const FEEDBACK_DELAY_S: f64 = 1.0 / 44_100.0;
const MAX_FEEDBACK_DELAY: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topology {
    /// 2 -> 1 and 4 -> 3, two carriers.
    Pair,
    /// 4 -> 3 -> 2 -> 1, 4 has self-feedback.
    Stack,
    /// 2, 3 and 4 all into 1.
    Branch,
    /// All four are carriers, 4 has self-feedback.
    Parallel,
}

impl Topology {
    pub fn from_param(p: f32) -> Self {
        match (p.clamp(0.0, 1.0) * 3.999) as usize {
            0 => Topology::Pair,
            1 => Topology::Stack,
            2 => Topology::Branch,
            _ => Topology::Parallel,
        }
    }
}

pub fn ratio_from_param(p: f32) -> f64 {
    FM_RATIOS[(p.clamp(0.0, 1.0) * (FM_RATIOS.len() as f32 - 0.001)) as usize]
}

pub struct FmVoice {
    phase: [f64; 4],
    inc: [f64; 4],
    base: [f64; 4],
    topology: Topology,
    fb: [f64; MAX_FEEDBACK_DELAY],
    fb_len: usize,
    fb_pos: usize,
    t: f64,
    dt: f64,
}

impl FmVoice {
    pub fn new(note: u8, p: &Params, sr: f32) -> Self {
        let f0 = note_hz(note as f32) as f64;
        let r = ratio_from_param(p[1]);
        let topology = Topology::from_param(p[2]);
        let ratios = match topology {
            Topology::Parallel => [1.0, r, 2.0, 2.0 * r],
            _ => [1.0, r, 1.0, r],
        };
        let det = p[3].clamp(0.0, 1.0) as f64 * DETUNE_CENTS;
        let mut inc = [0.0; 4];
        for i in 0..4 {
            let cents = det * DETUNE_SPREAD[i];
            inc[i] = f0 * ratios[i] * 2f64.powf(cents / 1200.0) / sr as f64;
        }
        let fb_len = ((sr as f64 * FEEDBACK_DELAY_S).round() as usize).clamp(1, MAX_FEEDBACK_DELAY);
        FmVoice {
            phase: [0.0; 4],
            inc,
            base: inc,
            topology,
            fb: [0.0; MAX_FEEDBACK_DELAY],
            fb_len,
            fb_pos: 0,
            t: 0.0,
            dt: 1.0 / sr as f64,
        }
    }

    /// Plays at `ratio` times the pitch the voice was started at, keeping its phase.
    pub fn set_ratio(&mut self, ratio: f64) {
        for i in 0..4 {
            self.inc[i] = self.base[i] * ratio;
        }
    }

    /// Starts the voice `cycles` periods of its fundamental later in its waveform.
    pub fn offset(&mut self, cycles: f64) {
        let frames = cycles / self.base[0];
        for i in 0..4 {
            self.phase[i] = (self.phase[i] + self.base[i] * frames).fract();
        }
    }

    /// Restarts the brightness envelope without resetting the operators.
    pub fn retrigger(&mut self) {
        self.t = 0.0;
    }

    fn feedback(&mut self, gain: f64, phase: f64) -> f64 {
        let o = (phase + gain * self.fb[self.fb_pos]).sin();
        self.fb[self.fb_pos] = o;
        self.fb_pos = (self.fb_pos + 1) % self.fb_len;
        o
    }

    pub fn tick(&mut self, p: &Params) -> f32 {
        let amount = p[0].clamp(0.0, 1.0) as f64;
        let index = amount * amount * MAX_INDEX * (0.35 + 0.65 * (-self.t / 0.25).exp());
        let ph = self.phase.map(|x| x * TAU);
        let s = |i: usize, m: f64| (ph[i] + m).sin();
        let out = match self.topology {
            Topology::Pair => {
                let o2 = s(1, 0.0);
                let o4 = s(3, 0.0);
                0.5 * (s(0, index * o2) + s(2, index * o4))
            }
            Topology::Stack => {
                let o4 = self.feedback(0.5 * amount, ph[3]);
                let o3 = s(2, index * o4);
                let o2 = s(1, index * o3);
                s(0, index * o2)
            }
            Topology::Branch => {
                let m = s(1, 0.0) + s(2, 0.0) + s(3, 0.0);
                s(0, index * m / 2.0)
            }
            Topology::Parallel => {
                let o4 = self.feedback(1.5 * amount, ph[3]);
                0.25 * (s(0, 0.0) + s(1, 0.0) + s(2, 0.0) + o4)
            }
        };
        for i in 0..4 {
            self.phase[i] = (self.phase[i] + self.inc[i]).fract();
        }
        self.t += self.dt;
        out as f32
    }
}
