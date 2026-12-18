//! A wave described by its harmonics, filtered and phased there, then turned into a handful of
//! held eight-bit steps a cycle, with detuned copies beside it. Values: wave, filter, phase,
//! chorus.

use crate::fx::log_scale;
use crate::shape::{stair, state};
use crate::{Params, note_hz};
use std::f64::consts::{PI, TAU};

/// Wave types, and the lengths each comes in, in steps a cycle.
pub const TYPES: [&str; 4] = ["saw", "square", "organ", "vowel"];
pub const LENGTHS: [usize; 4] = [8, 16, 32, 64];
/// Most harmonics a wave has: just under half its steps.
pub const MAX_HARMONICS: usize = 31;
const LONGEST: usize = 64;
/// How far apart the copies added by full phase are, in cycles.
const MAX_SHIFT: f64 = 0.45;
/// The chorus copies' detune from barely on to full, in cents, and their level at full.
const CHORUS_CENTS: (f64, f64) = (3.0, 20.0);
const CHORUS_LEVEL: f64 = 0.7;

/// The type and the number of steps of a wave value.
pub fn spectral_wave(v: f32) -> (usize, usize) {
    let i = state(v, TYPES.len() * LENGTHS.len());
    (i / LENGTHS.len(), LENGTHS[i % LENGTHS.len()])
}

/// The harmonic the filter starts cutting at: the first up to the sixty-fourth.
pub fn spectral_cutoff(v: f32) -> f32 {
    log_scale(v, 1.0, 64.0)
}

/// The chorus copies' detune either way, in cents; none at zero.
pub fn chorus_cents(v: f32) -> Option<f64> {
    let v = v.clamp(0.0, 1.0) as f64;
    (v > 0.0).then_some(CHORUS_CENTS.0 + (CHORUS_CENTS.1 - CHORUS_CENTS.0) * v)
}

/// The level of harmonic `h` (from 1) in wave type `kind`.
fn partial(kind: usize, h: usize) -> f64 {
    let f = h as f64;
    match kind {
        0 => 1.0 / f,
        1 if h % 2 == 1 => 1.0 / f,
        1 => 0.0,
        2 => [1.0, 0.8, 0.5, 0.6, 0.0, 0.35, 0.0, 0.45].get(h - 1).copied().unwrap_or(0.0),
        _ => (1.0 + 5.0 * (-((f - 5.0) / 1.5).powi(2)).exp()) / f,
    }
}

/// Each harmonic's level with the values in `p`: its type's, cut by the filter and by the
/// phase, whose copy cancels some harmonics and leaves others.
pub fn spectrum(p: &Params) -> [f64; MAX_HARMONICS] {
    let (kind, len) = spectral_wave(p[0]);
    let cut = spectral_cutoff(p[1]) as f64;
    let shift = MAX_SHIFT * p[2].clamp(0.0, 1.0) as f64;
    std::array::from_fn(|i| {
        let h = i + 1;
        if 2 * h >= len {
            return 0.0;
        }
        let f = h as f64;
        partial(kind, h) * (1.0 + (f / cut).powi(4)).powf(-0.5) * (PI * f * shift).cos().abs()
    })
}

/// One cycle of the wave as eight-bit steps, full scale at its highest.
pub fn steps(p: &Params) -> [i8; LONGEST] {
    let (_, len) = spectral_wave(p[0]);
    let shift = MAX_SHIFT * p[2].clamp(0.0, 1.0) as f64;
    let levels = spectrum(p);
    let sine: [f64; LONGEST] = std::array::from_fn(|i| (TAU * (i % len) as f64 / len as f64).sin());
    let mut wave = [0.0f64; LONGEST];
    for (i, level) in levels.iter().enumerate().filter(|(_, l)| **l > 0.0) {
        let h = i + 1;
        let turn = PI * h as f64 * shift;
        let (s, c) = turn.sin_cos();
        let level = level.copysign(c);
        for (k, w) in wave.iter_mut().enumerate().take(len) {
            let at = (h * k) % len;
            *w += level * (c * sine[at] + s * sine[(at + len / 4) % len]);
        }
    }
    let top = wave[..len].iter().fold(1e-9f64, |m, x| m.max(x.abs()));
    std::array::from_fn(|k| if k < len { (wave[k] / top * 127.0).round() as i8 } else { 0 })
}

pub struct SpectralVoice {
    table: [i8; LONGEST],
    len: usize,
    phase: [f64; 3],
    copies: [f64; 2],
    copy_level: f64,
    base: f64,
    inc: f64,
    wave_key: [f32; 3],
    chorus_key: f32,
}

impl SpectralVoice {
    pub fn new(note: u8, _p: &Params, sr: f32) -> Self {
        let base = note_hz(note as f32) as f64 / sr as f64;
        SpectralVoice {
            table: [0; LONGEST],
            len: LONGEST,
            phase: [0.0; 3],
            copies: [1.0; 2],
            copy_level: 0.0,
            base,
            inc: base,
            wave_key: [f32::NAN; 3],
            chorus_key: f32::NAN,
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

    fn settle(&mut self, p: &Params) {
        if self.wave_key != p[..3] {
            self.wave_key = [p[0], p[1], p[2]];
            self.table = steps(p);
            self.len = spectral_wave(p[0]).1;
        }
        if self.chorus_key != p[3] {
            self.chorus_key = p[3];
            let cents = chorus_cents(p[3]);
            let r = 2f64.powf(cents.unwrap_or(0.0) / 1200.0);
            self.copies = [1.0 / r, r];
            self.copy_level = cents.map_or(0.0, |_| CHORUS_LEVEL * p[3].clamp(0.0, 1.0) as f64);
        }
    }

    #[inline]
    fn read(&self, ph: f64, inc: f64) -> f64 {
        let n = self.len;
        let at = ph * n as f64;
        let i = (at as usize).min(n - 1);
        let step = |k: usize| self.table[k % n] as f64 / 127.0;
        stair(step(i + n - 1), step(i), step(i + 1), at - i as f64, inc * n as f64)
    }

    pub fn tick(&mut self, p: &Params) -> f32 {
        self.settle(p);
        let m = self.copy_level;
        let mut x = self.read(self.phase[0], self.inc);
        self.phase[0] = (self.phase[0] + self.inc).fract();
        if m > 0.0 {
            for k in 0..2 {
                let inc = self.inc * self.copies[k];
                x += m * self.read(self.phase[k + 1], inc);
                self.phase[k + 1] = (self.phase[k + 1] + inc).fract();
            }
            x /= 1.0 + 2.0 * m;
        }
        x as f32
    }
}
