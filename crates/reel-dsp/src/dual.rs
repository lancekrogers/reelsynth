//! Two oscillators of one morphing wave, spread in pitch and across the stereo field, through
//! a resonant low-pass. Values: waveform, modulation, cutoff, resonance.

use crate::fx::log_scale;
use crate::{Params, note_hz};

/// Widest detune between the two oscillators at full modulation, in cents.
pub const MAX_SPREAD_CENTS: f64 = 14.0;
const MIN_Q: f32 = 0.5;
const MAX_Q: f32 = 10.0;

/// The waveforms the blue encoder moves between, in order.
pub const WAVES: [&str; 4] = ["sine", "triangle", "saw", "square"];

/// The cutoff in Hz of a cutoff value: 40 Hz to 18 kHz.
pub fn dual_cutoff_hz(x: f32) -> f32 {
    log_scale(x, 40.0, 18_000.0)
}

/// The filter's Q of a resonance value.
pub fn dual_q(x: f32) -> f32 {
    log_scale(x, MIN_Q, MAX_Q)
}

/// The pitch spread of a modulation value, in cents between the two oscillators.
pub fn spread_cents(x: f32) -> f64 {
    MAX_SPREAD_CENTS * x.clamp(0.0, 1.0) as f64
}

#[inline]
fn blep(t: f64, dt: f64) -> f64 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// The wave at phase `ph` for a waveform value `w` (0 to 1 across sine, triangle, saw and
/// square), band-limited for a phase step of `dt`.
pub fn wave(w: f32, ph: f64, dt: f64) -> f64 {
    let pos = w.clamp(0.0, 1.0) as f64 * 3.0;
    let i = (pos.floor() as usize).min(2);
    let frac = pos - i as f64;
    let shape = |k: usize| match k {
        0 => (std::f64::consts::TAU * ph).sin(),
        1 => 1.0 - 4.0 * (ph - 0.5).abs(),
        2 => 2.0 * ph - 1.0 - blep(ph, dt),
        _ => {
            let sq = if ph < 0.5 { 1.0 } else { -1.0 };
            sq + blep(ph, dt) - blep((ph + 0.5).fract(), dt)
        }
    };
    if frac <= 0.0 { shape(i) } else { (1.0 - frac) * shape(i) + frac * shape(i + 1) }
}

/// A state-variable low-pass solved per sample, two channels (mid and side).
#[derive(Clone, Copy)]
struct Lowpass {
    state: [[f32; 2]; 2],
    a: [f32; 3],
    k: f32,
    /// Brings the level down as the resonance peak rises.
    trim: f32,
    key: (f32, f32),
}

impl Lowpass {
    fn new() -> Self {
        Lowpass { state: [[0.0; 2]; 2], a: [0.0; 3], k: 1.0, trim: 1.0, key: (-1.0, -1.0) }
    }

    fn set(&mut self, cutoff: f32, res: f32, rate: f32) {
        if self.key == (cutoff, res) {
            return;
        }
        self.key = (cutoff, res);
        let hz = dual_cutoff_hz(cutoff).min(0.45 * rate);
        let g = (std::f32::consts::PI * hz / rate).tan();
        let q = dual_q(res);
        self.k = 1.0 / q;
        self.trim = (0.707 / q).sqrt().min(1.0);
        let a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a = [a1, g * a1, g * g * a1];
    }

    #[inline]
    fn tick(&mut self, c: usize, x: f32) -> f32 {
        let [a1, a2, a3] = self.a;
        let [ic1, ic2] = self.state[c];
        let v3 = x - ic2;
        let v1 = a1 * ic1 + a2 * v3;
        let v2 = ic2 + a2 * ic1 + a3 * v3;
        self.state[c] = [2.0 * v1 - ic1, 2.0 * v2 - ic2];
        v2 * self.trim
    }
}

pub struct DualVoice {
    phase: [f64; 2],
    base: f64,
    inc: f64,
    rate: f32,
    filter: Lowpass,
}

impl DualVoice {
    pub fn new(note: u8, _p: &Params, sr: f32) -> Self {
        let inc = note_hz(note as f32) as f64 / sr as f64;
        DualVoice { phase: [0.0, 0.0], base: inc, inc, rate: sr, filter: Lowpass::new() }
    }

    pub fn set_ratio(&mut self, ratio: f64) {
        self.inc = self.base * ratio;
    }

    pub fn offset(&mut self, cycles: f64) {
        for p in &mut self.phase {
            *p = (*p + cycles).fract();
        }
    }

    /// Mid and side of one sample: the two oscillators spread apart by the modulation value,
    /// one toward each side as it rises.
    pub fn tick(&mut self, p: &Params) -> (f32, f32) {
        self.filter.set(p[2], p[3], self.rate);
        let m = p[1].clamp(0.0, 1.0);
        let r = 2f64.powf(spread_cents(m) / 2400.0);
        let incs = [self.inc / r, self.inc * r];
        let a = wave(p[0], self.phase[0], incs[0]);
        let b = wave(p[0], self.phase[1], incs[1]);
        for (ph, inc) in self.phase.iter_mut().zip(incs) {
            *ph = (*ph + inc).fract();
        }
        let mid = 0.5 * (a + b) as f32;
        let side = 0.5 * m * (a - b) as f32;
        (self.filter.tick(0, mid), self.filter.tick(1, side))
    }
}
