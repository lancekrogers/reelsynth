//! Parts the oscillator engines share: band-limited edges, stepped waves, a low-pass and a
//! small random source.

/// The state `v` (0 to 1) picks out of `n`, as the panel steps it.
pub fn state(v: f32, n: usize) -> usize {
    ((v.clamp(0.0, 1.0) * (n as f32 - 0.001)) as usize).min(n - 1)
}

/// The correction for a jump of two upward at phase 0, for a phase step of `dt`.
#[inline]
pub(crate) fn blep(t: f64, dt: f64) -> f64 {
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

/// A wave of held steps at place `u` (0 to 1) within the step of value `now`, with its edges
/// band-limited when they are further apart than two samples.
#[inline]
pub(crate) fn stair(prev: f64, now: f64, next: f64, u: f64, du: f64) -> f64 {
    if du >= 0.5 {
        now
    } else if u < du {
        now + 0.5 * (now - prev) * blep(u, du)
    } else if u > 1.0 - du {
        now + 0.5 * (next - now) * blep(u, du)
    } else {
        now
    }
}

/// The highest cutoff of a filter that follows the note, in Hz.
const OPEN_HZ: f64 = 18_000.0;

/// The cutoff in Hz of a filter value for a note of `f0` Hz: the note's own pitch at 0, so
/// every key still sounds, and fully open at 1.
pub fn follow_hz(v: f32, f0: f64) -> f64 {
    let f0 = f0.clamp(1.0, OPEN_HZ);
    f0 * (OPEN_HZ / f0).powf(v.clamp(0.0, 1.0) as f64)
}

/// A two-pole low-pass solved per sample whose cutoff follows the note. Its coefficients are
/// worked out only when the value or the pitch changes.
#[derive(Clone, Copy)]
pub(crate) struct LowPass {
    state: [f32; 2],
    a: [f32; 3],
    key: (f32, f64),
}

impl LowPass {
    pub(crate) fn new() -> Self {
        LowPass { state: [0.0; 2], a: [0.0; 3], key: (f32::NAN, f64::NAN) }
    }

    /// Sets the cutoff for a filter value on a note stepping `inc` cycles a sample at `rate`.
    #[inline]
    pub(crate) fn follow(&mut self, value: f32, inc: f64, rate: f32) {
        if self.key == (value, inc) {
            return;
        }
        self.key = (value, inc);
        let hz = follow_hz(value, inc * rate as f64) as f32;
        let g = (std::f32::consts::PI * hz.min(0.45 * rate) / rate).tan();
        let k = std::f32::consts::SQRT_2;
        let a1 = 1.0 / (1.0 + g * (g + k));
        self.a = [a1, g * a1, g * g * a1];
    }

    #[inline]
    pub(crate) fn tick(&mut self, x: f32) -> f32 {
        let [a1, a2, a3] = self.a;
        let [ic1, ic2] = self.state;
        let v3 = x - ic2;
        let v1 = a1 * ic1 + a2 * v3;
        let v2 = ic2 + a2 * ic1 + a3 * v3;
        self.state = [2.0 * v1 - ic1, 2.0 * v2 - ic2];
        v2
    }
}

/// A well-mixed value of `x`: the same for the same number on every machine.
#[inline]
pub(crate) fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// `bits` as a value from -1 to 1.
#[inline]
pub(crate) fn bipolar(bits: u64) -> f64 {
    (bits >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}
