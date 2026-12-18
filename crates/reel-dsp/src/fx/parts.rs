//! Pieces several effects are built from.

use super::Smooth;

/// A value that moves to where it is aimed.
pub(super) struct Glide {
    now: Smooth,
    target: f32,
}

impl Glide {
    pub fn new(seconds: f32, rate: f32) -> Self {
        Glide { now: Smooth::new(seconds, rate), target: 0.0 }
    }

    pub fn aim(&mut self, target: f32, at_once: bool) {
        self.target = target;
        if at_once {
            self.now.value = target;
        }
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        self.now.next(self.target)
    }
}

/// A delay line read between samples.
pub(super) struct Ring {
    buf: Vec<f32>,
    pos: usize,
}

impl Ring {
    pub fn new(len: usize) -> Self {
        Ring { buf: vec![0.0; len.max(4)], pos: 0 }
    }

    pub fn clear(&mut self) {
        self.buf.fill(0.0);
    }

    /// What was written `delay` samples before the next write.
    #[inline]
    pub fn read(&self, delay: f32) -> f32 {
        let n = self.buf.len();
        let d = delay.clamp(1.0, (n - 2) as f32);
        let whole = d as usize;
        let a = self.buf[(self.pos + n - whole) % n];
        let b = self.buf[(self.pos + n - whole - 1) % n];
        a + (d - whole as f32) * (b - a)
    }

    #[inline]
    pub fn write(&mut self, x: f32) {
        self.buf[self.pos] = x;
        self.pos = (self.pos + 1) % self.buf.len();
    }
}

/// The coefficients of a two-pole state-variable filter.
#[derive(Clone, Copy, Default)]
pub(crate) struct Cut {
    a: [f32; 3],
    k: f32,
}

impl Cut {
    pub fn new(hz: f32, q: f32, rate: f32) -> Self {
        Cut::from_g(prewarp(hz, rate), 1.0 / q)
    }

    #[inline]
    pub fn from_g(g: f32, k: f32) -> Self {
        let a1 = 1.0 / (1.0 + g * (g + k));
        Cut { a: [a1, g * a1, g * g * a1], k }
    }
}

/// The filter gain that puts a cutoff at `hz`.
pub(super) fn prewarp(hz: f32, rate: f32) -> f32 {
    (std::f32::consts::PI * hz.min(0.45 * rate) / rate).tan()
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Svf {
    state: [f32; 2],
}

impl Svf {
    /// The low-passed and the high-passed sound.
    #[inline]
    pub fn tick(&mut self, cut: &Cut, x: f32) -> (f32, f32) {
        let [ic1, ic2] = self.state;
        let [a1, a2, a3] = cut.a;
        let v3 = x - ic2;
        let v1 = a1 * ic1 + a2 * v3;
        let v2 = ic2 + a2 * ic1 + a3 * v3;
        self.state = [2.0 * v1 - ic1, 2.0 * v2 - ic2];
        (v2, x - cut.k * v1 - v2)
    }

    #[inline]
    pub fn low(&mut self, cut: &Cut, x: f32) -> f32 {
        self.tick(cut, x).0
    }

    /// The sound around the cutoff, at its own level there.
    #[inline]
    pub fn band(&mut self, cut: &Cut, x: f32) -> f32 {
        let (low, high) = self.tick(cut, x);
        x - low - high
    }

    #[inline]
    pub fn high(&mut self, cut: &Cut, x: f32) -> f32 {
        self.tick(cut, x).1
    }
}

/// The Q of each half of a four-pole filter with a flat pass band.
pub(super) const FLAT: [f32; 2] = [0.541_196_1, 1.306_563];

/// Ticks at `hz` inside a stream at `rate`, on average exactly.
pub(super) struct Clock {
    phase: f64,
    step: f64,
}

impl Clock {
    pub fn new() -> Self {
        Clock { phase: 1.0, step: 1.0 }
    }

    /// The next frame ticks.
    pub fn restart(&mut self) {
        self.phase = 1.0;
    }

    pub fn set(&mut self, hz: f32, rate: f32) {
        self.step = (hz as f64 / rate as f64).min(1.0);
    }

    #[inline]
    pub fn tick(&mut self) -> bool {
        self.phase += self.step;
        let due = self.phase >= 1.0;
        if due {
            self.phase = (self.phase - 1.0).min(1.0);
        }
        due
    }
}

/// The recent peak of a sound: the full scale a quantiser measures it against, so a quiet sound
/// is coarsened as much as a loud one and neither vanishes nor blares.
pub(super) struct Range {
    peak: f32,
    fall: f32,
}

impl Range {
    const FLOOR: f32 = 1e-4;

    /// A range that falls back over about `fall` seconds.
    pub fn new(fall: f32, rate: f32) -> Self {
        Range { peak: Self::FLOOR, fall: (-1.0 / (fall * rate)).exp() }
    }

    pub fn clear(&mut self) {
        self.peak = Self::FLOOR;
    }

    #[inline]
    pub fn next(&mut self, level: f32) -> f32 {
        self.peak = level.max(self.peak * self.fall).max(Self::FLOOR);
        self.peak
    }
}

/// `x` (-1 to 1) on the nearest of the levels `bits` give, zero among them.
#[inline]
pub(super) fn quantise(x: f32, bits: f32) -> f32 {
    let half = (bits - 1.0).exp2();
    ((x * half).round() / half).clamp(-1.0, 1.0)
}

const MU: f32 = 255.0;

/// `x` on a logarithmic scale, which gives quiet sounds most of the levels.
#[inline]
pub(super) fn compress(x: f32) -> f32 {
    x.signum() * (MU * x.abs()).ln_1p() / MU.ln_1p()
}

#[inline]
pub(super) fn expand(y: f32) -> f32 {
    y.signum() * (y.abs() * MU.ln_1p()).exp_m1() / MU
}

/// Seeded noise, the same after every restart.
pub(super) struct Dice(u64);

impl Dice {
    pub fn new() -> Self {
        Dice(0x2545_F491_4F6C_DD1D)
    }

    /// The next number from 0 to 1.
    pub fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}
