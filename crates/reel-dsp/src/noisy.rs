//! Four saws drifting apart, their level beaten at half the note's pitch, over the hum and hiss
//! of a bad ground, through a filter of moving notches. Values: modulation, ground noise,
//! phase filter, detune.

use crate::dual::plain_wave;
use crate::shape::{bipolar, mix};
use crate::{Params, note_hz};
use std::f64::consts::{PI, TAU};

pub const SAWS: usize = 4;
/// Cents between the lowest and the highest saw at full detune.
pub const MAX_DETUNE: f64 = 80.0;
/// The hum's pitch in Hz, the same on every key.
pub const HUM_HZ: f64 = 50.0;
const HUM: f64 = 0.35;
const HISS: f64 = 0.3;
/// How much of the saws full ground noise takes away.
const DUCK: f64 = 0.75;
const STAGES: usize = 4;
/// The lower notch against the all-pass stages' own frequency; the upper is its inverse.
const NOTCH: f64 = std::f64::consts::SQRT_2 - 1.0;
/// The lower notch as a multiple of the note's pitch at the encoder's start, always above the
/// note itself, and how many times higher it ends.
const NOTCH_FROM: f64 = 1.5;
const NOTCH_SPAN: f64 = 20.0;
/// The share of the encoder over which the notches deepen.
const NOTCH_IN: f64 = 0.1;

/// Cents saw `k` stands from the note for a detune value.
pub fn saw_cents(k: usize, v: f32) -> f64 {
    let v = v.clamp(0.0, 1.0) as f64;
    MAX_DETUNE * v * v * (k as f64 / (SAWS - 1) as f64 - 0.5)
}

/// The saws' level at place `u` (0 to 1) of the beat for a modulation value; one beat is two
/// cycles of the note.
pub fn beat_level(v: f32, u: f64) -> f64 {
    1.0 - v.clamp(0.0, 1.0) as f64 * 0.5 * (1.0 - (TAU * u).cos())
}

/// The two notches of a phase filter value, as multiples of the note's pitch, and how deep they
/// are from 0 to 1; none at 0.
pub fn notches(v: f32) -> Option<([f64; 2], f64)> {
    let v = v.clamp(0.0, 1.0) as f64;
    let low = NOTCH_FROM * NOTCH_SPAN.powf(v);
    (v > 0.0).then(|| ([low, low / (NOTCH * NOTCH)], (v / NOTCH_IN).min(1.0)))
}

/// The hum at place `u` of its cycle: its pitch and two odd harmonics.
pub fn hum(u: f64) -> f64 {
    let s = (TAU * u).sin();
    let s2 = s * s;
    s + s * (3.0 - 4.0 * s2) / 3.0 + s * (5.0 - 20.0 * s2 + 16.0 * s2 * s2) / 5.0
}

/// All-pass stages added to what goes in, which cancels it at two notches.
struct Notches {
    x: [f64; STAGES],
    y: [f64; STAGES],
    a: f64,
    wet: f64,
    key: (f32, f64),
}

impl Notches {
    fn set(&mut self, v: f32, inc: f64) {
        if self.key == (v, inc) {
            return;
        }
        self.key = (v, inc);
        let Some(([low, _], deep)) = notches(v) else {
            self.wet = 0.0;
            return;
        };
        let t = (PI * (low / NOTCH * inc).min(0.45)).tan();
        self.a = (t - 1.0) / (t + 1.0);
        self.wet = 0.5 * deep;
    }

    #[inline]
    fn tick(&mut self, dry: f64) -> f64 {
        let mut s = dry;
        for (x, y) in self.x.iter_mut().zip(&mut self.y) {
            let out = self.a * (s - *y) + *x;
            (*x, *y) = (s, out);
            s = out;
        }
        dry + self.wet * (s - dry)
    }
}

pub struct NoisyVoice {
    phase: [f64; SAWS],
    ratio: [f64; SAWS],
    base: f64,
    inc: f64,
    beat: f64,
    hum: f64,
    hum_inc: f64,
    noise: u64,
    detune: f32,
    notches: Notches,
}

impl NoisyVoice {
    pub fn new(note: u8, _p: &Params, sr: f32, seed: u64) -> Self {
        let inc = note_hz(note as f32) as f64 / sr as f64;
        NoisyVoice {
            phase: [0.0; SAWS],
            ratio: [1.0; SAWS],
            base: inc,
            inc,
            beat: 0.0,
            hum: 0.0,
            hum_inc: HUM_HZ / sr as f64,
            noise: mix(seed),
            detune: f32::NAN,
            notches: Notches { x: [0.0; STAGES], y: [0.0; STAGES], a: 0.0, wet: 0.0, key: (f32::NAN, f64::NAN) },
        }
    }

    pub fn set_ratio(&mut self, ratio: f64) {
        self.inc = self.base * ratio;
    }

    pub fn offset(&mut self, cycles: f64) {
        for p in &mut self.phase {
            *p = (*p + cycles).fract();
        }
        self.beat = (self.beat + 0.5 * cycles).fract();
        self.hum = (self.hum + cycles).fract();
    }

    fn saws(&mut self) -> f64 {
        let mut sum = 0.0;
        for (ph, ratio) in self.phase.iter_mut().zip(&self.ratio) {
            let inc = self.inc * ratio;
            sum += plain_wave(2, *ph, inc);
            *ph = (*ph + inc).fract();
        }
        sum / SAWS as f64
    }

    pub fn tick(&mut self, p: &Params) -> f32 {
        if self.detune != p[3] {
            self.detune = p[3];
            self.ratio = std::array::from_fn(|k| 2f64.powf(saw_cents(k, p[3]) / 1200.0));
        }
        self.notches.set(p[2], self.inc);
        let mut x = self.saws();
        if p[0] > 0.0 {
            x *= beat_level(p[0], self.beat);
        }
        self.beat = (self.beat + 0.5 * self.inc).fract();
        let ground = p[1].clamp(0.0, 1.0) as f64;
        if ground > 0.0 {
            self.noise = self.noise.wrapping_add(1);
            let dirt = HUM * hum(self.hum) + HISS * bipolar(mix(self.noise));
            x = (1.0 - DUCK * ground) * x + ground * dirt;
        }
        self.hum = (self.hum + self.hum_inc).fract();
        self.notches.tick(x) as f32
    }
}
