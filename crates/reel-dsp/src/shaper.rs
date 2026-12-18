//! A sine folded over and over by a sine-shaped transfer curve, with a detuned twin or a ring
//! modulator beside it, and its levels cut down to a few steps. Values: shaper, octave,
//! detune / ring, bit crush.

use crate::shape::state;
use crate::{Params, note_hz};
use std::f64::consts::{FRAC_PI_2, TAU};

/// Shaper gain, in radians, at the bottom and the top.
const FOLD: (f64, f64) = (0.3, 11.0);
/// Detune at the top of the detune half, in cents.
pub const MAX_DETUNE_CENTS: f64 = 50.0;
/// The ring modulator's pitch over the note's, across the ring half.
const RING: (f64, f64) = (1.25, 2.75);
/// Levels left by the bit crusher, in bits, from none to all the way up.
const BITS: (f64, f64) = (8.0, 1.5);
/// The octaves the ochre encoder steps through.
pub const OCTAVES: [i32; 5] = [-2, -1, 0, 1, 2];

/// The shaper's gain for a shaper value.
pub fn fold_gain(v: f32) -> f64 {
    FOLD.0 + (FOLD.1 - FOLD.0) * v.clamp(0.0, 1.0) as f64
}

/// The transfer curve at `x` (-1 to 1) for a gain of `g`: straight at a low gain, folding back
/// on itself at a high one, and always reaching full scale.
pub fn fold(x: f64, g: f64) -> f64 {
    (g * x).sin() / g.min(FRAC_PI_2).sin()
}

/// The octave an octave value stands for.
pub fn octave(v: f32) -> i32 {
    OCTAVES[state(v, OCTAVES.len())]
}

/// What the gray encoder does: the twin's detune in cents, or the ring modulator's pitch over
/// the note's, and how far in the ring modulator is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Beside {
    Detune(f64),
    Ring(f64),
}

pub fn beside(v: f32) -> Beside {
    let v = v.clamp(0.0, 1.0) as f64;
    if v < 0.5 {
        Beside::Detune(MAX_DETUNE_CENTS * (2.0 * v).powi(2))
    } else {
        Beside::Ring(RING.0 + (RING.1 - RING.0) * (2.0 * v - 1.0))
    }
}

/// The crusher's bits for a bit crush value; none at zero.
pub fn crush_bits(v: f32) -> Option<f64> {
    let v = v.clamp(0.0, 1.0) as f64;
    (v > 0.0).then_some(BITS.0 + (BITS.1 - BITS.0) * v)
}

/// `x` on the nearest of the levels `bits` bits leave.
pub fn crush(x: f64, bits: Option<f64>) -> f64 {
    bits.map_or(x, |b| snap(x, 2f64.powf(1.0 - b)))
}

/// `x` on the nearest multiple of `q`.
#[inline]
fn snap(x: f64, q: f64) -> f64 {
    ((x / q).round() * q).clamp(-1.0, 1.0)
}

pub struct ShaperVoice {
    /// The note, its detuned twin and the ring modulator.
    phase: [f64; 3],
    base: f64,
    inc: f64,
    /// The twin's and the ring modulator's phase steps over the note's.
    ratio: [f64; 2],
    octave: f64,
    gain: f64,
    /// What brings the folded wave to full scale.
    scale: f64,
    /// The distance between the crusher's levels.
    level: Option<f64>,
    twin: f64,
    ring: bool,
    key: [f32; 4],
}

impl ShaperVoice {
    pub fn new(note: u8, _p: &Params, sr: f32) -> Self {
        let base = note_hz(note as f32) as f64 / sr as f64;
        ShaperVoice {
            phase: [0.0; 3],
            base,
            inc: base,
            ratio: [1.0; 2],
            octave: 1.0,
            gain: FOLD.0,
            scale: 1.0,
            level: None,
            twin: 0.0,
            ring: false,
            key: [f32::NAN; 4],
        }
    }

    pub fn set_ratio(&mut self, ratio: f64) {
        self.inc = self.base * ratio;
    }

    /// The ring modulator moves three times as far, so that the sidebands of voices started
    /// apart are as unrelated as their harmonics.
    pub fn offset(&mut self, cycles: f64) {
        for (p, k) in self.phase.iter_mut().zip([1.0, 1.0, 3.0]) {
            *p = (*p + k * cycles).fract();
        }
    }

    fn settle(&mut self, p: &Params) {
        self.key = *p;
        self.gain = fold_gain(p[0]);
        self.octave = 2f64.powi(octave(p[1]));
        self.scale = 1.0 / self.gain.min(FRAC_PI_2).sin();
        self.level = crush_bits(p[3]).map(|b| 2f64.powf(1.0 - b));
        self.ring = false;
        self.twin = 0.0;
        match beside(p[2]) {
            Beside::Detune(c) => {
                self.ratio[0] = 2f64.powf(c / 1200.0);
                self.twin = (p[2] as f64 * 8.0).clamp(0.0, 1.0);
            }
            Beside::Ring(r) => {
                self.ratio[1] = r;
                self.ring = true;
            }
        }
    }

    pub fn tick(&mut self, p: &Params) -> f32 {
        if self.key != *p {
            self.settle(p);
        }
        let folded = |ph: f64| (self.gain * (TAU * ph).sin()).sin() * self.scale;
        let one = folded(self.phase[0]);
        let x = if self.ring {
            one * (TAU * self.phase[2]).sin()
        } else if self.twin > 0.0 {
            (one + self.twin * folded(self.phase[1])) / (1.0 + self.twin)
        } else {
            one
        };
        let inc = self.inc * self.octave;
        for (ph, r) in self.phase.iter_mut().zip([1.0, self.ratio[0], self.ratio[1]]) {
            *ph = (*ph + inc * r).fract();
        }
        self.level.map_or(x, |q| snap(x, q)) as f32
    }
}
