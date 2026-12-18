use super::drive::knee;
use super::{cutoff_hz, db, log_scale};
use crate::Frame;

/// The most a hit opens the cutoff, in octaves, and how fast it falls back.
const MAX_OPEN: f32 = 5.0;
const FALL: f32 = 0.06;
const MAX_POWER_DB: f32 = 30.0;
/// The detector holds a peak for one to two of these, so a low note does not wobble the cutoff.
const HOLD: f32 = 0.012;
/// The level under which a sound is too quiet to count as a hit.
const FLOOR: f32 = 0.003;
/// Frames between new cutoffs; the filter glides from one to the next.
const STEP: usize = 8;

/// How far a full hit opens the cutoff, in octaves, from a punch value.
pub fn hit_octaves(punch: f32) -> f32 {
    MAX_OPEN * punch.clamp(0.0, 1.0)
}

/// How hard the sound is driven into the filter, in dB, from a power value.
pub fn hit_power_db(power: f32) -> f32 {
    MAX_POWER_DB * power.clamp(0.0, 1.0)
}

/// The Q of each of the filter's two stages, from a rounds value: a ringing corner to a soft one.
fn corner_q(rounds: f32) -> [f32; 2] {
    [log_scale(rounds, 0.6, 0.5), log_scale(rounds, 6.0, 0.5)]
}

/// The filter's gain in dB at `ratio` times its cutoff, at a rounds value.
pub fn hit_response_db(ratio: f32, rounds: f32) -> f32 {
    let w2 = ratio * ratio;
    corner_q(rounds).iter().map(|q| -10.0 * ((1.0 - w2).powi(2) + w2 / (q * q)).log10()).sum()
}

/// A power value as the gain into the bend, the gain after it, and how much of it is heard.
fn bend(power: f32) -> [f32; 3] {
    let pre = db(hit_power_db(power));
    [pre, pre.powf(-0.35), (10.0 * power).clamp(0.0, 1.0)]
}

#[inline]
fn drive([pre, post, blend]: [f32; 3], x: f32) -> f32 {
    x + blend * ((pre * x).tanh() * post - x)
}

/// The sound driven into the filter: clean at no power, then bent ever harder.
pub fn hit_drive(x: f32, power: f32) -> f32 {
    drive(bend(power), x)
}

/// A four-pole low-pass that each hit throws open. Values: frequency (the resting cutoff), punch
/// (how far a hit opens it), rounds (the corner, from ringing to soft), power (drive into it).
pub struct DynamicLowPass {
    rate: f32,
    state: [[[f32; 2]; 2]; 2],
    k: [f32; 2],
    base: f32,
    octaves: f32,
    power: f32,
    held: f32,
    current: f32,
    count: usize,
    hold_len: usize,
    slow: f32,
    slow_coef: f32,
    cutoff: f32,
    g: f32,
    g_step: f32,
    wait: usize,
    fresh: bool,
}

impl DynamicLowPass {
    pub fn new(rate: f32) -> Self {
        let mut d = DynamicLowPass {
            rate,
            state: [[[0.0; 2]; 2]; 2],
            k: [1.0; 2],
            base: 1_000.0,
            octaves: 0.0,
            power: 0.0,
            held: 0.0,
            current: 0.0,
            count: 0,
            hold_len: (HOLD * rate).max(1.0) as usize,
            slow: 0.0,
            slow_coef: (-1.0 / (FALL * rate)).exp(),
            cutoff: 1_000.0,
            g: 0.0,
            g_step: 0.0,
            wait: 0,
            fresh: true,
        };
        d.set([0.5, 0.0, 0.5, 0.0]);
        d
    }

    pub fn clear(&mut self) {
        self.state = [[[0.0; 2]; 2]; 2];
        self.held = 0.0;
        self.current = 0.0;
        self.count = 0;
        self.slow = 0.0;
        self.wait = 0;
        self.fresh = true;
    }

    pub fn set(&mut self, p: [f32; 4]) {
        self.base = cutoff_hz(p[0], self.rate);
        self.octaves = hit_octaves(p[1]);
        self.k = corner_q(p[2]).map(|q| 1.0 / q);
        self.power = p[3].clamp(0.0, 1.0);
    }

    /// Where the cutoff is now, in Hz.
    pub fn cutoff(&self) -> f32 {
        self.cutoff
    }

    pub fn process(&mut self, buf: &mut [Frame]) {
        let power = bend(self.power);
        for f in buf.iter_mut() {
            let hit = self.hit(f[0].abs().max(f[1].abs()));
            if self.wait == 0 {
                self.aim(hit);
            }
            self.wait -= 1;
            self.g += self.g_step;
            let a = self.k.map(|k| {
                let a1 = 1.0 / (1.0 + self.g * (self.g + k));
                [a1, self.g * a1, self.g * self.g * a1]
            });
            for (c, x) in f.iter_mut().enumerate() {
                let mut y = drive(power, *x);
                for (s, [a1, a2, a3]) in self.state[c].iter_mut().zip(a) {
                    let [ic1, ic2] = *s;
                    let v3 = y - ic2;
                    let v1 = a1 * ic1 + a2 * v3;
                    let v2 = ic2 + a2 * ic1 + a3 * v3;
                    *s = [2.0 * v1 - ic1, 2.0 * v2 - ic2];
                    y = v2;
                }
                *x = knee(y);
            }
        }
    }

    /// Starts the glide to the cutoff a hit of `hit` (0 to 1) calls for.
    fn aim(&mut self, hit: f32) {
        self.cutoff = (self.base * (self.octaves * hit).exp2()).min(cutoff_hz(1.0, self.rate));
        let g = (std::f32::consts::PI * self.cutoff / self.rate).tan();
        if self.fresh {
            self.g = g;
            self.fresh = false;
        }
        self.g_step = (g - self.g) / STEP as f32;
        self.wait = STEP;
    }

    /// How new the sound's level is: 1 at a hit out of silence, falling to 0 as it holds. It
    /// compares the level with its own recent past, so soft hits count as much as loud ones.
    fn hit(&mut self, level: f32) -> f32 {
        self.current = self.current.max(level);
        let peak = self.current.max(self.held);
        self.count += 1;
        if self.count >= self.hold_len {
            self.held = self.current;
            self.current = 0.0;
            self.count = 0;
        }
        self.slow = peak + (self.slow - peak) * self.slow_coef;
        ((peak - self.slow) / (peak + FLOOR)).max(0.0)
    }
}
