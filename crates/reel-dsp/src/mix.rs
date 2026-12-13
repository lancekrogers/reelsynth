//! The mix bus: track level and pan, a three-band EQ and the master out's drive. Every part
//! leaves the signal untouched, bit for bit, at its resting setting.

use crate::Frame;

/// The level that leaves a track as it is; levels run 0 to `MAX_LEVEL`.
pub const UNITY_LEVEL: f32 = 80.0;
pub const MAX_LEVEL: f32 = 99.0;
/// How far an EQ band lifts or cuts at full amount.
pub const EQ_RANGE_DB: f32 = 12.0;
/// Where the EQ bands sit: low shelf, mid peak, high shelf.
pub const EQ_HZ: [f32; 3] = [120.0, 1_200.0, 6_000.0];
const EQ_Q: f64 = 0.8;
/// How far the drive lifts the signal into the limiter at full drive.
pub const DRIVE_DB: f32 = 24.0;
/// The ceiling the drive holds peaks under.
pub const CEILING: f32 = 0.891;
/// Release times of the drive, shortest and longest.
pub const RELEASE_RANGE: (f32, f32) = (0.02, 2.0);
/// Frames over which the EQ moves to new settings.
const EQ_BLOCK: usize = 64;

/// Gain of a level 0 to 99: the square of level / 80, so 80 is 0 dB, 99 about +3.7 dB, 40
/// -12 dB and 0 silence.
pub fn level_gain(level: f32) -> f32 {
    let l = if level.is_finite() { level.clamp(0.0, MAX_LEVEL) } else { UNITY_LEVEL };
    let x = l / UNITY_LEVEL;
    x * x
}

/// A level in decibels, as shown.
pub fn level_db(level: f32) -> f32 {
    20.0 * level_gain(level).log10()
}

/// Left and right gains of a pan from -1 (left) to 1 (right). Equal power with the centre at 0
/// dB on both sides: the side kept rises to +3 dB at either end, the other falls to nothing.
pub fn pan_gains(pan: f32) -> [f32; 2] {
    let p = if pan.is_finite() { pan.clamp(-1.0, 1.0) } else { 0.0 };
    if p == 0.0 {
        return [1.0, 1.0];
    }
    let a = (p + 1.0) * std::f32::consts::FRAC_PI_4;
    [std::f32::consts::SQRT_2 * a.cos(), std::f32::consts::SQRT_2 * a.sin()]
}

/// A drive release from 0 to 1, in seconds, on a logarithmic scale.
pub fn release_seconds(v: f32) -> f32 {
    let (lo, hi) = RELEASE_RANGE;
    lo * (hi / lo).powf(v.clamp(0.0, 1.0))
}

#[derive(Clone, Copy, Debug, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [[f64; 2]; 2],
}

impl Biquad {
    fn set(&mut self, kind: usize, hz: f64, db: f64, rate: f64) {
        let a = 10f64.powf(db / 40.0);
        let w = std::f64::consts::TAU * hz / rate;
        let (sn, cs) = w.sin_cos();
        let (b, a2) = match kind {
            1 => {
                let al = sn / (2.0 * EQ_Q);
                ([1.0 + al * a, -2.0 * cs, 1.0 - al * a], [1.0 + al / a, -2.0 * cs, 1.0 - al / a])
            }
            _ => {
                let al = sn / 2.0 * std::f64::consts::SQRT_2;
                let s = 2.0 * a.sqrt() * al;
                let (p, m) = (a + 1.0, a - 1.0);
                if kind == 0 {
                    (
                        [a * (p - m * cs + s), 2.0 * a * (m - p * cs), a * (p - m * cs - s)],
                        [p + m * cs + s, -2.0 * (m + p * cs), p + m * cs - s],
                    )
                } else {
                    (
                        [a * (p + m * cs + s), -2.0 * a * (m + p * cs), a * (p + m * cs - s)],
                        [p - m * cs + s, 2.0 * (m - p * cs), p - m * cs - s],
                    )
                }
            }
        };
        let n = a2[0];
        self.b = [b[0] / n, b[1] / n, b[2] / n];
        self.a = [a2[1] / n, a2[2] / n];
    }

    fn run(&mut self, x: f32, c: usize) -> f32 {
        let x = x as f64;
        let z = &mut self.z[c];
        let y = self.b[0] * x + z[0];
        z[0] = self.b[1] * x - self.a[0] * y + z[1];
        z[1] = self.b[2] * x - self.a[1] * y;
        y as f32
    }
}

/// Three bands, each a gain in dB that glides to its target; a band at 0 dB is skipped.
pub struct Eq {
    rate: f64,
    bands: [Biquad; 3],
    now: [f32; 3],
    left: usize,
}

impl Eq {
    pub fn new(rate: f32) -> Eq {
        Eq { rate: rate.max(1.0) as f64, bands: [Biquad::default(); 3], now: [0.0; 3], left: 0 }
    }

    /// The gain each band would have from `values` (0 to 1, 0.5 flat), the `amount` that scales
    /// them all and per-band switches.
    pub fn target(values: [f32; 3], amount: f32, on: [bool; 3]) -> [f32; 3] {
        let amount = if amount.is_finite() { amount.clamp(0.0, 1.0) } else { 0.0 };
        std::array::from_fn(|i| {
            let v = if values[i].is_finite() { values[i].clamp(0.0, 1.0) } else { 0.5 };
            if on[i] { (v - 0.5) * 2.0 * EQ_RANGE_DB * amount } else { 0.0 }
        })
    }

    /// Whether the EQ changes nothing now and will not until its settings change.
    pub fn resting(&self, target: [f32; 3]) -> bool {
        self.now == [0.0; 3] && target == [0.0; 3]
    }

    /// Filters `buf` in place, moving each band toward `target` (dB) every 64 frames.
    pub fn process(&mut self, target: [f32; 3], buf: &mut [Frame]) {
        if self.resting(target) {
            self.left = 0;
            return;
        }
        for f in buf.iter_mut() {
            if self.left == 0 {
                self.step(target);
                self.left = EQ_BLOCK;
            }
            self.left -= 1;
            for (i, b) in self.bands.iter_mut().enumerate() {
                if self.now[i] != 0.0 {
                    f[0] = b.run(f[0], 0);
                    f[1] = b.run(f[1], 1);
                }
            }
        }
    }

    fn step(&mut self, target: [f32; 3]) {
        for i in 0..3 {
            let (now, to) = (self.now[i], target[i]);
            if now == to {
                continue;
            }
            let next = now + (to - now) * 0.25;
            self.now[i] = if (to - next).abs() < 0.01 { to } else { next };
            if self.now[i] == 0.0 {
                self.bands[i].z = [[0.0; 2]; 2];
            } else {
                self.bands[i].set(i, EQ_HZ[i] as f64, self.now[i] as f64, self.rate);
            }
        }
    }
}

/// The master out's drive: the signal is lifted by up to 24 dB into a peak limiter whose
/// release is set, so loud and quiet move closer and a long release pumps.
/// Seconds the drive's gain takes to follow a turn of the knob, about.
const LIFT_GLIDE: f32 = 0.01;

pub struct Drive {
    rate: f32,
    env: [f32; 2],
    /// The gain before the ceiling, in dB, gliding to the drive's.
    lift: f32,
    /// Largest gain reduction since it was last taken, in dB (0 or below).
    pub reduction: f32,
}

impl Drive {
    pub fn new(rate: f32) -> Drive {
        Drive { rate: rate.max(1.0), env: [0.0; 2], lift: 0.0, reduction: 0.0 }
    }

    /// Drives `buf` in place; a drive of 0 passes it untouched. With `link` both sides follow
    /// the louder one, so the stereo image holds.
    pub fn process(&mut self, drive: f32, release: f32, link: bool, buf: &mut [Frame]) {
        let drive = if drive.is_finite() { drive.clamp(0.0, 1.0) } else { 0.0 };
        if drive == 0.0 && self.lift.abs() < 1e-3 {
            self.env = [0.0; 2];
            self.lift = 0.0;
            return;
        }
        let target = drive * DRIVE_DB;
        let glide = 1.0 - (-1.0 / (LIFT_GLIDE * self.rate)).exp();
        let fall = (-1.0 / (release_seconds(release) * self.rate)).exp();
        let mut lift = 10f32.powf(self.lift / 20.0);
        for f in buf.iter_mut() {
            if self.lift != target {
                self.lift += (target - self.lift) * glide;
                if (target - self.lift).abs() < 1e-4 {
                    self.lift = target;
                }
                lift = 10f32.powf(self.lift / 20.0);
            }
            let x = [f[0] * lift, f[1] * lift];
            let mut e = [x[0].abs(), x[1].abs()];
            if link {
                let m = e[0].max(e[1]);
                e = [m, m];
            }
            for ((env, e), (o, x)) in self.env.iter_mut().zip(e).zip(f.iter_mut().zip(x)) {
                *env = e.max(*env * fall);
                let g = if *env > CEILING { CEILING / *env } else { 1.0 };
                self.reduction = self.reduction.min(20.0 * g.log10());
                *o = x * g;
            }
        }
        if !self.env.iter().all(|e| e.is_finite()) {
            self.env = [0.0; 2];
        }
    }

    /// The largest reduction since the last call, in dB, and starts counting again.
    pub fn take_reduction(&mut self) -> f32 {
        std::mem::take(&mut self.reduction)
    }
}
