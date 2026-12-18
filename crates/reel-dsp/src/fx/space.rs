use super::reverb::Reverb;
use super::{Smooth, db, log_scale};
use crate::Frame;

/// The longest wait before the space answers, at full distance.
const MAX_PREDELAY: f32 = 0.06;
/// The input level under which the gate starts counting its hold.
const GATE_FLOOR: f32 = 0.005;
/// How fast the gate shuts once its hold has passed.
const GATE_FADE: f32 = 0.008;
/// The tilt's turning point and its most at either end.
const TILT_HZ: f32 = 900.0;
const TILT_DB: f32 = 9.0;

/// How long the space keeps sounding after the input stops before the gate shuts it, in
/// seconds; none when the gate is at zero.
pub fn gate_hold(gate: f32) -> Option<f32> {
    (gate > 0.01).then(|| log_scale(gate, 1.0, 0.05))
}

/// A large space heard from a distance, with a gate that cuts its tail short. Values: distance
/// (how late and how long the space answers), gate, color (dark to bright), mix.
pub struct Space {
    room: Reverb,
    wet: Vec<Frame>,
    delay: Vec<Frame>,
    pos: usize,
    predelay: usize,
    follow: f32,
    follow_coef: f32,
    quiet: usize,
    hold: Option<usize>,
    gate: f32,
    gate_step: f32,
    low: Frame,
    low_coef: f32,
    tilt: (f32, f32),
    mix: Smooth,
    mix_target: f32,
    rate: f32,
}

impl Space {
    pub fn new(rate: f32) -> Self {
        Space {
            room: Reverb::new(rate),
            wet: vec![[0.0; 2]; super::CHUNK],
            delay: vec![[0.0; 2]; (MAX_PREDELAY * rate) as usize + 1],
            pos: 0,
            predelay: 0,
            follow: 0.0,
            follow_coef: (-1.0 / (0.01 * rate)).exp(),
            quiet: 0,
            hold: None,
            gate: 1.0,
            gate_step: 1.0 / (GATE_FADE * rate),
            low: [0.0; 2],
            low_coef: (-std::f32::consts::TAU * TILT_HZ / rate).exp(),
            tilt: (1.0, 1.0),
            mix: Smooth::new(0.02, rate),
            mix_target: 0.0,
            rate,
        }
    }

    pub fn clear(&mut self) {
        self.room.clear();
        self.delay.fill([0.0; 2]);
        self.follow = 0.0;
        self.quiet = 0;
        self.gate = 1.0;
        self.low = [0.0; 2];
        self.mix.value = 0.0;
    }

    pub fn set(&mut self, p: [f32; 4]) {
        let distance = p[0].clamp(0.0, 1.0);
        self.room.set([0.85, distance, 0.35, 1.0]);
        self.room.settle_mix();
        self.predelay = ((MAX_PREDELAY * distance * self.rate) as usize).min(self.delay.len() - 1);
        self.hold = gate_hold(p[1]).map(|s| (s * self.rate) as usize);
        let t = 2.0 * p[2].clamp(0.0, 1.0) - 1.0;
        self.tilt = (db(-TILT_DB * t), db(TILT_DB * t));
        self.mix_target = p[3].clamp(0.0, 1.0);
    }

    /// Processes `buf` in place; at most `CHUNK` frames, as `Effects` hands them.
    pub fn process(&mut self, buf: &mut [Frame]) {
        let n = self.delay.len();
        let wet = &mut self.wet[..buf.len()];
        for (w, f) in wet.iter_mut().zip(buf.iter()) {
            self.delay[self.pos] = *f;
            *w = self.delay[(self.pos + n - self.predelay) % n];
            self.pos = (self.pos + 1) % n;
        }
        self.room.process(wet);
        for (f, w) in buf.iter_mut().zip(wet.iter()) {
            let level = f[0].abs().max(f[1].abs());
            self.follow = level.max(self.follow * self.follow_coef);
            self.quiet = if self.follow > GATE_FLOOR { 0 } else { self.quiet.saturating_add(1) };
            let open = self.hold.is_none_or(|h| self.quiet < h);
            self.gate =
                if open { (self.gate + self.gate_step).min(1.0) } else { (self.gate - self.gate_step).max(0.0) };
            let mix = self.mix.next(self.mix_target);
            for c in 0..2 {
                self.low[c] = w[c] + self.low_coef * (self.low[c] - w[c]);
                let tilted = self.low[c] * self.tilt.0 + (w[c] - self.low[c]) * self.tilt.1;
                f[c] = f[c] * (1.0 - mix) + tilted * self.gate * mix;
            }
        }
    }
}
