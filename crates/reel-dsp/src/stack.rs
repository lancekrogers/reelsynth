//! Up to six saws stacked on one note, entering one after another, spread apart in pitch, each
//! wandering on its own. Values: waves, wave envelope, spread, unison.

use crate::shape::{blep, state};
use crate::{Params, note_hz};

pub const MAX_WAVES: usize = 6;
/// Pitch between the lowest and the highest wave at full spread, in cents.
pub const MAX_SPREAD_CENTS: f64 = 100.0;
/// How far one wave wanders either way at full unison, in cents.
pub const MAX_WANDER_CENTS: f64 = 12.0;
/// Time between one wave's entry and the next at a full wave envelope, in seconds.
pub const MAX_ENTRY: f64 = 0.5;
/// How fast each wave wanders, in Hz, and where in its swing it starts.
const WANDER: [(f64, f64); MAX_WAVES] =
    [(0.31, 0.0), (0.47, 0.35), (0.38, 0.7), (0.59, 0.15), (0.43, 0.55), (0.67, 0.85)];
/// Samples between updates of the waves' pitches and levels.
const CONTROL: u32 = 32;
/// Pitch movement, in cents, from which the waves are treated as unrelated for loudness.
const APART_CENTS: f64 = 15.0;
/// How long a wave takes to leave when the note is struck again, in seconds.
const LEAVE: f64 = 0.02;
const KNEE: f32 = 0.8;

/// How many waves a waves value gives, one to six.
pub fn stack_waves(v: f32) -> usize {
    state(v, MAX_WAVES) + 1
}

/// The whole pitch spread of a spread value, in cents, fine at the bottom.
pub fn stack_spread(v: f32) -> f64 {
    let v = v.clamp(0.0, 1.0) as f64;
    MAX_SPREAD_CENTS * v * v
}

/// Seconds between one wave's entry and the next.
pub fn stack_entry(v: f32) -> f64 {
    MAX_ENTRY * (v.clamp(0.0, 1.0) as f64).powi(2)
}

/// How far each wave wanders either way, in cents.
pub fn stack_wander(v: f32) -> f64 {
    MAX_WANDER_CENTS * v.clamp(0.0, 1.0) as f64
}

/// Where wave `k` of `n` sits in the spread, in cents from the note.
pub fn wave_cents(k: usize, n: usize, spread: f64) -> f64 {
    if n < 2 { 0.0 } else { spread * (k as f64 / (n - 1) as f64 - 0.5) }
}

/// Wave `k`'s wander at `t` seconds, in cents, for a wander of `depth` cents.
pub fn wander_cents(k: usize, t: f64, depth: f64) -> f64 {
    let (hz, start) = WANDER[k.min(MAX_WAVES - 1)];
    depth * (std::f64::consts::TAU * (hz * t + start)).sin()
}

/// How far wave `k` has come in `t` seconds after the note, 0 to 1: it rises over the same
/// time it waits, so the waves follow each other up.
pub fn entry_level(k: usize, t: f64, entry: f64) -> f64 {
    if k == 0 || entry <= 0.0 {
        return 1.0;
    }
    ((t - (k - 1) as f64 * entry) / entry).clamp(0.0, 1.0)
}

pub struct StackVoice {
    phase: [f64; MAX_WAVES],
    ratio: [f64; MAX_WAVES],
    level: [f32; MAX_WAVES],
    base: f64,
    inc: f64,
    waves: usize,
    t: f64,
    /// Seconds since the note was last struck.
    struck: f64,
    dt: f64,
    gain: f32,
    wait: u32,
    key: [f32; 4],
}

impl StackVoice {
    pub fn new(note: u8, _p: &Params, sr: f32) -> Self {
        let base = note_hz(note as f32) as f64 / sr as f64;
        StackVoice {
            phase: [0.0; MAX_WAVES],
            ratio: [1.0; MAX_WAVES],
            level: [0.0; MAX_WAVES],
            base,
            inc: base,
            waves: 1,
            t: 0.0,
            struck: 0.0,
            dt: 1.0 / sr as f64,
            gain: 1.0,
            wait: 0,
            key: [f32::NAN; 4],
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

    /// Brings the waves in again one after another; those still in fade out first.
    pub fn retrigger(&mut self) {
        self.struck = 0.0;
        self.wait = 0;
    }

    /// The waves' pitches and levels now. Waves that move apart add like unrelated sounds, so
    /// they are brought down less than waves in step.
    fn control(&mut self, p: &Params) {
        let n = stack_waves(p[0]);
        let entry = stack_entry(p[1]);
        let (spread, wander) = (stack_spread(p[2]), stack_wander(p[3]));
        let mut sum = 0.0;
        for k in 0..MAX_WAVES {
            let target = if k < n { entry_level(k, self.struck, entry) as f32 } else { 0.0 };
            let leaving = self.level[k] - (CONTROL as f64 * self.dt / LEAVE) as f32;
            self.level[k] = target.max(leaving);
            sum += self.level[k];
            let cents = wave_cents(k, n, spread) + wander_cents(k, self.t, wander);
            self.ratio[k] = 2f64.powf(cents / 1200.0);
        }
        let apart = ((spread + wander) / APART_CENTS).min(1.0) as f32;
        self.gain = sum.max(1.0).powf(-(1.0 - 0.25 * apart));
        self.waves = n;
        self.wait = CONTROL;
        self.key = *p;
    }

    pub fn tick(&mut self, p: &Params) -> f32 {
        if self.wait == 0 || self.key != *p {
            self.control(p);
        }
        self.wait -= 1;
        self.t += self.dt;
        self.struck += self.dt;
        let mut sum = 0.0;
        for k in 0..MAX_WAVES {
            if k < self.waves || self.level[k] > 0.0 {
                let inc = self.inc * self.ratio[k];
                let ph = self.phase[k];
                sum += self.level[k] * (2.0 * ph - 1.0 - blep(ph, inc)) as f32;
                self.phase[k] = (ph + inc).fract();
            }
        }
        soften(sum * self.gain)
    }
}

/// Leaves `x` alone up to the knee and rounds anything above it off below 1.
fn soften(x: f32) -> f32 {
    if x.abs() <= KNEE {
        return x;
    }
    let over = (x.abs() - KNEE) / (1.0 - KNEE);
    (KNEE + (1.0 - KNEE) * over.tanh()).copysign(x)
}
