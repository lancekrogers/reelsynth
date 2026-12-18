use super::{db, log_scale};
use crate::Frame;

const MAX_DRIVE_DB: f32 = 30.0;

/// The cutoff in Hz of a cutoff value: 40 Hz to 18 kHz, kept below 0.45 of `rate`.
pub fn cutoff_hz(x: f32, rate: f32) -> f32 {
    log_scale(x, 40.0, 18_000.0).min(0.45 * rate)
}

/// Resonance as the filter's Q.
pub fn resonance_q(x: f32) -> f32 {
    log_scale(x, 0.6, 12.0)
}

/// A resonant two-pole low-pass (a state-variable filter solved per sample, so it stays stable
/// at any cutoff) into a soft clipper. Values: cutoff, drive, resonance, output.
pub struct Drive {
    rate: f32,
    state: [[f32; 2]; 2],
    a: [f32; 3],
    k: f32,
    pre: f32,
    post: f32,
}

impl Drive {
    pub fn new(rate: f32) -> Self {
        let mut d = Drive { rate, state: [[0.0; 2]; 2], a: [0.0; 3], k: 1.0, pre: 1.0, post: 1.0 };
        d.set([0.5, 0.0, 0.0, 0.7]);
        d
    }

    pub fn clear(&mut self) {
        self.state = [[0.0; 2]; 2];
    }

    pub fn set(&mut self, p: [f32; 4]) {
        let g = (std::f32::consts::PI * cutoff_hz(p[0], self.rate) / self.rate).tan();
        self.k = 1.0 / resonance_q(p[2]);
        let a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a = [a1, g * a1, g * g * a1];
        let drive = p[1].clamp(0.0, 1.0);
        self.pre = db(drive * MAX_DRIVE_DB);
        self.post = 1.5 * p[3].clamp(0.0, 1.0) / self.pre.sqrt();
    }

    /// The filter's gain at `hz` with the values last set, drive aside.
    pub fn response(&self, hz: f32) -> f32 {
        let g = self.a[1] / self.a[0];
        let w = (std::f32::consts::PI * hz / self.rate).tan() / g;
        1.0 / ((1.0 - w * w).powi(2) + (self.k * w).powi(2)).sqrt()
    }

    pub fn process(&mut self, buf: &mut [Frame]) {
        let [a1, a2, a3] = self.a;
        for f in buf.iter_mut() {
            for (c, x) in f.iter_mut().enumerate() {
                let [ic1, ic2] = self.state[c];
                let v3 = *x - ic2;
                let v1 = a1 * ic1 + a2 * v3;
                let v2 = ic2 + a2 * ic1 + a3 * v3;
                self.state[c] = [2.0 * v1 - ic1, 2.0 * v2 - ic2];
                let y = if self.pre > 1.0001 { (v2 * self.pre).tanh() } else { knee(v2) };
                *x = y * self.post;
            }
        }
    }
}

/// Unchanged up to full scale, then bent smoothly toward twice full scale, so a ringing filter
/// with no drive cannot run away.
#[inline]
pub(super) fn knee(x: f32) -> f32 {
    let a = x.abs();
    if a <= 1.0 { x } else { x.signum() * (1.0 + (a - 1.0).tanh()) }
}
