//! Low-frequency oscillators that move a sound's values.

use std::f64::consts::TAU;

/// The wave an oscillator follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Sine,
    /// Rises across the cycle.
    Ramp,
    /// Falls across the cycle.
    Saw,
    Square,
    /// Falls fast, then slowly: a pluck.
    Exp,
    /// A short pulse at the start of each cycle.
    Blip,
}

impl Shape {
    pub fn name(self) -> &'static str {
        match self {
            Shape::Sine => "sine",
            Shape::Ramp => "ramp",
            Shape::Saw => "saw",
            Shape::Square => "square",
            Shape::Exp => "exp",
            Shape::Blip => "blip",
        }
    }

    /// The wave at `phase` (0 to 1), from -1 to 1.
    pub fn at(self, phase: f64) -> f32 {
        let p = phase.rem_euclid(1.0);
        let v = match self {
            Shape::Sine => (TAU * p).sin(),
            Shape::Ramp => 2.0 * p - 1.0,
            Shape::Saw => 1.0 - 2.0 * p,
            Shape::Square => {
                if p < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Shape::Exp => 2.0 * (-5.0 * p).exp() - 1.0,
            Shape::Blip => {
                if p < 0.08 {
                    1.0
                } else {
                    -1.0 / 11.5
                }
            }
        };
        v as f32
    }
}

/// Cycle lengths in beats when an oscillator follows the tempo, with their names.
pub const SYNC_BEATS: [(f64, &str); 10] = [
    (16.0, "4 bars"),
    (8.0, "2 bars"),
    (4.0, "1 bar"),
    (2.0, "1/2"),
    (1.0, "1/4"),
    (0.5, "1/8"),
    (1.0 / 3.0, "1/8 triplet"),
    (0.25, "1/16"),
    (1.0 / 6.0, "1/16 triplet"),
    (0.125, "1/32"),
];

/// Rate in Hz of a free-running speed value (0 to 1): 0.05 Hz to 20 Hz on a log scale.
pub fn free_hz(speed: f32) -> f64 {
    0.05 * (400f64).powf(speed.clamp(0.0, 1.0) as f64)
}

/// The division a tempo-following speed value picks.
pub fn sync_index(speed: f32) -> usize {
    let n = SYNC_BEATS.len();
    ((speed.clamp(0.0, 1.0) * (n as f32 - 0.001)) as usize).min(n - 1)
}

/// Rate in Hz of a speed value, free or following `tempo` BPM.
pub fn lfo_hz(speed: f32, tempo: Option<f64>) -> f64 {
    match tempo {
        Some(bpm) => bpm.max(1.0) / 60.0 / SYNC_BEATS[sync_index(speed)].0,
        None => free_hz(speed),
    }
}

/// An oscillator's phase. Kept in f64 so a long run does not drift.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lfo {
    pub phase: f64,
}

impl Lfo {
    pub fn reset(&mut self) {
        self.phase = 0.0;
    }

    /// Moves on by `frames` at `hz`, at `rate` frames per second.
    pub fn advance(&mut self, hz: f64, frames: usize, rate: f32) {
        self.phase = (self.phase + hz * frames as f64 / rate as f64).rem_euclid(1.0);
    }
}
