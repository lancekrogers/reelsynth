//! Two oscillators, each with its own wave and envelope, faded between; the second bends the
//! first's pitch, and both go through a low-pass. Values: crossfade, waveform 1, envelope 1,
//! cross mod; with SHIFT: frequency 2, waveform 2, envelope 2, cutoff.

use crate::dual::plain_wave;
use crate::pulse_pair::pulse;
use crate::shape::{LowPass, state};
use crate::{Params, note_hz};

/// The waves either oscillator plays, in the order its encoder steps them.
pub const LAYER_WAVES: [&str; 5] = ["sine", "triangle", "saw", "square", "pulse"];
/// The pulse's width, as a share of its cycle.
const PULSE_WIDTH: f64 = 0.25;
/// Small steps of the second oscillator's pitch either side of the first's, in cents.
const FINE: [f64; 7] = [3.0, 5.0, 8.0, 12.0, 18.0, 25.0, 35.0];
const SEMITONES: usize = 24;
const SIDE: usize = FINE.len() + SEMITONES;
/// How many pitches the second oscillator's encoder steps through.
pub const PITCHES: usize = 2 * SIDE + 1;
/// The furthest the second oscillator swings the first's phase, in radians.
pub const MAX_INDEX: f64 = 5.0;
/// The shortest envelope in seconds, and how many times longer the longest is.
const SHORTEST: f64 = 0.04;
const LONGEST: f64 = 100.0;
/// Where falling envelopes end and rising ones begin on the encoder; between them a note holds.
const HOLD: (f64, f64) = (0.48, 0.52);
/// Seconds a struck or re-set level takes to get where it starts from.
const SOFT: f64 = 0.004;
/// The steepest phase step a wave's edges are rounded for.
const MAX_STEP: f64 = 0.49;

/// What one oscillator's envelope does to it under the sound's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Contour {
    /// Falls to a tenth in this many seconds.
    Fall(f64),
    Hold,
    /// Rises to full in this many seconds.
    Rise(f64),
}

impl Contour {
    pub fn of(v: f32) -> Contour {
        let v = v.clamp(0.0, 1.0) as f64;
        if v < HOLD.0 {
            Contour::Fall(SHORTEST * LONGEST.powf(v / HOLD.0))
        } else if v <= HOLD.1 {
            Contour::Hold
        } else {
            Contour::Rise(SHORTEST * LONGEST.powf((v - HOLD.1) / (1.0 - HOLD.1)))
        }
    }

    /// The level `t` seconds after the note starts.
    pub fn level(self, t: f64) -> f64 {
        match self {
            Contour::Fall(s) => 10f64.powf(-t / s),
            Contour::Hold => 1.0,
            Contour::Rise(s) => (t / s).min(1.0),
        }
    }
}

/// Which of `LAYER_WAVES` a waveform value picks.
pub fn layer_wave(v: f32) -> usize {
    state(v, LAYER_WAVES.len())
}

/// Wave `k` at phase `ph`, its edges rounded for a phase step of `dt`.
pub fn layer_shape(k: usize, ph: f64, dt: f64) -> f64 {
    if k < 4 { plain_wave(k, ph, dt) } else { pulse(ph, PULSE_WIDTH, dt) }
}

/// Cents the second oscillator stands above the first.
pub fn second_cents(v: f32) -> f64 {
    let k = state(v, PITCHES) as i64 - SIDE as i64;
    let size = k.unsigned_abs() as usize;
    let cents = match size {
        0 => 0.0,
        n if n <= FINE.len() => FINE[n - 1],
        n => 100.0 * (n - FINE.len()) as f64,
    };
    if k < 0 { -cents } else { cents }
}

/// The frequency value whose pitch is nearest `cents`.
pub fn second_value(cents: f64) -> f32 {
    let at = |i: usize| (i as f32 + 0.5) / PITCHES as f32;
    let off = |i: usize| (second_cents(at(i)) - cents).abs();
    at((0..PITCHES).min_by(|a, b| off(*a).total_cmp(&off(*b))).unwrap_or(SIDE))
}

/// How far a cross modulation value swings the first oscillator's phase, in radians.
pub fn cross_index(v: f32) -> f64 {
    let v = v.clamp(0.0, 1.0) as f64;
    MAX_INDEX * v * v
}

/// One oscillator's envelope as it runs.
struct Level {
    now: f64,
    /// Samples left of the move to where a strike starts from.
    soft: u32,
    from: f64,
    contour: Contour,
    key: f32,
    fall: f64,
    rise: f64,
}

impl Level {
    fn new(v: f32, rate: f64) -> Self {
        let mut l = Level { now: 0.0, soft: 0, from: 0.0, contour: Contour::Hold, key: f32::NAN, fall: 1.0, rise: 0.0 };
        l.set(v, rate);
        l.now = l.contour.level(0.0);
        l
    }

    fn set(&mut self, v: f32, rate: f64) {
        self.key = v;
        self.contour = Contour::of(v);
        match self.contour {
            Contour::Fall(s) => self.fall = 10f64.powf(-1.0 / (s * rate)),
            Contour::Hold => self.rise = 1.0 / (SOFT * rate),
            Contour::Rise(s) => self.rise = 1.0 / (s * rate),
        }
    }

    fn strike(&mut self, rate: f64) {
        self.from = self.contour.level(0.0);
        self.soft = (SOFT * rate) as u32;
    }

    #[inline]
    fn tick(&mut self, v: f32, rate: f64) -> f64 {
        if self.key != v {
            self.set(v, rate);
        }
        let out = self.now;
        if self.soft > 0 {
            self.now += (self.from - self.now) / self.soft as f64;
            self.soft -= 1;
        } else {
            self.now = match self.contour {
                Contour::Fall(_) => self.now * self.fall,
                _ => (self.now + self.rise).min(1.0),
            };
        }
        out
    }
}

pub struct LayersVoice {
    phase: [f64; 2],
    base: f64,
    inc: f64,
    rate: f32,
    levels: [Level; 2],
    ratio: f64,
    index: f64,
    key: (f32, f32),
    filter: LowPass,
}

impl LayersVoice {
    pub fn new(note: u8, p: &Params, shifted: &Params, sr: f32) -> Self {
        let inc = note_hz(note as f32) as f64 / sr as f64;
        LayersVoice {
            phase: [0.0; 2],
            base: inc,
            inc,
            rate: sr,
            levels: [p[2], shifted[2]].map(|v| Level::new(v, sr as f64)),
            ratio: 1.0,
            index: 0.0,
            key: (f32::NAN, f32::NAN),
            filter: LowPass::new(),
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

    /// Starts both envelopes again from where they are.
    pub fn retrigger(&mut self) {
        for l in &mut self.levels {
            l.strike(self.rate as f64);
        }
    }

    pub fn tick(&mut self, p: &Params, shifted: &Params) -> f32 {
        if self.key != (shifted[0], p[3]) {
            self.key = (shifted[0], p[3]);
            self.ratio = 2f64.powf(second_cents(shifted[0]) / 1200.0);
            self.index = cross_index(p[3]);
        }
        self.filter.follow(shifted[3], self.inc, self.rate);
        let rate = self.rate as f64;
        let (one, two) = (self.levels[0].tick(p[2], rate), self.levels[1].tick(shifted[2], rate));
        let inc2 = self.inc * self.ratio;
        let b = two * layer_shape(layer_wave(shifted[1]), self.phase[1], inc2.min(MAX_STEP));
        // Scaled by the second's own step, so the swing in phase is the same at every interval.
        let inc1 = self.inc + self.index * inc2 * b;
        let a = one * layer_shape(layer_wave(p[1]), self.phase[0], inc1.abs().min(MAX_STEP));
        self.phase[0] = (self.phase[0] + inc1).rem_euclid(1.0);
        self.phase[1] = (self.phase[1] + inc2).fract();
        let x = p[0].clamp(0.0, 1.0) as f64;
        self.filter.tick(((1.0 - x) * a + x * b) as f32)
    }
}
