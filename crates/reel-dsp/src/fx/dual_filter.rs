use super::drive::knee;
use super::parts::{Cut, Svf, prewarp};
use super::{db, log_scale};
use crate::Frame;

const MAX_FOLLOW: f32 = 4.0;
/// The gain between the filters at full feedback.
const TURBO_DB: f32 = 12.0;
/// How fast the follower rises with a louder sound and falls after it, in seconds.
const RISE: f32 = 0.005;
const FALL: f32 = 0.15;
/// Frames between new frequencies; the filters glide from one to the next.
const STEP: usize = 8;

/// The low filter's frequency in Hz: 20 Hz to 2 kHz.
pub fn dual_low_hz(x: f32) -> f32 {
    log_scale(x, 20.0, 2_000.0)
}

/// The high filter's frequency in Hz: 200 Hz to 18 kHz.
pub fn dual_high_hz(x: f32) -> f32 {
    log_scale(x, 200.0, 18_000.0)
}

/// How far a loud sound carries both filters up, in octaves.
pub fn dual_octaves(follow: f32) -> f32 {
    MAX_FOLLOW * follow.clamp(0.0, 1.0)
}

fn q(feedback: f32) -> f32 {
    log_scale(feedback, 0.6, 12.0)
}

fn turbo(feedback: f32) -> f32 {
    db(TURBO_DB * feedback.clamp(0.0, 1.0))
}

/// The gain in dB a quiet sound at `hz` gets from filters resting at `low` and `high` Hz.
pub fn dual_response_db(hz: f32, low: f32, high: f32, feedback: f32) -> f32 {
    let q = q(feedback);
    let fall = |w: f32| ((1.0 - w * w).powi(2) + (w / q).powi(2)).sqrt();
    let (a, b) = (hz / low, hz / high);
    20.0 * (a * a / fall(a) / fall(b) * turbo(feedback).sqrt()).log10()
}

/// Two resonant filters in a row, a high-pass at the low frequency and a low-pass at the high
/// one, with a soft clipper between them that feedback pushes. Values: low frequency, follow
/// (how far the sound's level lifts both), feedback (both peaks and the push), high frequency.
pub struct DualFilter {
    rate: f32,
    filters: [[Svf; 2]; 2],
    rest: [f32; 2],
    octaves: f32,
    k: f32,
    push: f32,
    env: f32,
    rise: f32,
    fall: f32,
    held: f32,
    now: [f32; 2],
    g: [f32; 2],
    g_step: [f32; 2],
    wait: usize,
    fresh: bool,
}

impl DualFilter {
    pub fn new(rate: f32) -> Self {
        let mut d = DualFilter {
            rate,
            filters: Default::default(),
            rest: [100.0, 5_000.0],
            octaves: 0.0,
            k: 1.0,
            push: 1.0,
            env: 0.0,
            rise: (-1.0 / (RISE * rate)).exp(),
            fall: (-1.0 / (FALL * rate)).exp(),
            held: 0.0,
            now: [100.0, 5_000.0],
            g: [0.0; 2],
            g_step: [0.0; 2],
            wait: 0,
            fresh: true,
        };
        d.set([0.3, 0.0, 0.0, 0.8]);
        d
    }

    pub fn clear(&mut self) {
        self.filters = Default::default();
        self.env = 0.0;
        self.held = 0.0;
        self.wait = 0;
        self.fresh = true;
    }

    pub fn set(&mut self, p: [f32; 4]) {
        self.rest = [dual_low_hz(p[0]), dual_high_hz(p[3])];
        self.octaves = dual_octaves(p[1]);
        self.k = 1.0 / q(p[2]);
        self.push = turbo(p[2]);
    }

    /// Where the two filters are now, in Hz.
    pub fn frequencies(&self) -> [f32; 2] {
        self.now
    }

    pub fn process(&mut self, buf: &mut [Frame]) {
        let (push, after) = (self.push, 1.0 / self.push.sqrt());
        for f in buf.iter_mut() {
            self.follow(f[0].abs().max(f[1].abs()));
            if self.wait == 0 {
                self.aim();
            }
            self.wait -= 1;
            let cuts: [Cut; 2] = std::array::from_fn(|i| {
                self.g[i] += self.g_step[i];
                Cut::from_g(self.g[i], self.k)
            });
            for (x, [low, high]) in f.iter_mut().zip(&mut self.filters) {
                let bent = (push * low.high(&cuts[0], *x)).tanh() * after;
                *x = knee(high.low(&cuts[1], bent));
            }
        }
    }

    fn follow(&mut self, level: f32) {
        self.held = level.max(self.held * self.fall);
        self.env = self.held + (self.env - self.held) * self.rise;
    }

    fn aim(&mut self) {
        let lift = (self.octaves * (2.0 * self.env).min(1.0)).exp2();
        for i in 0..2 {
            self.now[i] = (self.rest[i] * lift).min(0.45 * self.rate);
            let g = prewarp(self.now[i], self.rate);
            if self.fresh {
                self.g[i] = g;
            }
            self.g_step[i] = (g - self.g[i]) / STEP as f32;
        }
        self.fresh = false;
        self.wait = STEP;
    }
}
