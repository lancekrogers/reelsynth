//! What drives the modulators besides an oscillator: levels followed, random values and the
//! positions of MIDI controllers.

use crate::instrument::MAX_BLOCK;
use reel_dsp::Frame;

/// Seconds a followed level takes to rise and to fall by a factor of e.
pub const FOLLOW_RISE: f64 = 0.003;
pub const FOLLOW_FALL: f64 = 0.1;
/// A followed sound this far under full scale, in dB, counts as silence.
pub const FOLLOW_FLOOR_DB: f32 = 48.0;
/// Seconds the main out is followed behind, the same whatever the block size.
pub const MAIN_BEHIND: f64 = 0.024;
/// Seconds a controller's step is smoothed over.
pub const CONTROLLER_GLIDE: f64 = 0.005;

/// How far a followed peak pushes: 0 at the floor and below, 1 at full scale, even in dB.
pub fn push_of(peak: f32) -> f32 {
    if peak <= 0.0 {
        return 0.0;
    }
    (1.0 + 20.0 * peak.log10() / FOLLOW_FLOOR_DB).clamp(0.0, 1.0)
}

fn coef(seconds: f64, rate: f64) -> f32 {
    (-1.0 / (seconds * rate)).exp() as f32
}

/// The level of a sound: its peaks, held and falling, with the steps taken off.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Follow {
    fall: f32,
    rise: f32,
    peak: f32,
    pub level: f32,
}

impl Follow {
    pub fn new(rate: f32) -> Follow {
        let rate = rate as f64;
        Follow { fall: coef(FOLLOW_FALL, rate), rise: 1.0 - coef(FOLLOW_RISE, rate), peak: 0.0, level: 0.0 }
    }

    pub fn clear(&mut self) {
        (self.peak, self.level) = (0.0, 0.0);
    }

    pub fn push(&mut self, x: f32) {
        self.peak = if x > 1e-6 { x } else { 0.0 }.max(self.peak * self.fall);
        if self.peak < 1e-6 {
            self.peak = 0.0;
        }
        self.level += (self.peak - self.level) * self.rise;
        if self.level < 1e-6 {
            self.level = 0.0;
        }
    }
}

pub(crate) fn peak_of(f: &Frame) -> f32 {
    f[0].abs().max(f[1].abs())
}

/// The main out's peaks, read a fixed time after they were heard, so that following them comes
/// out the same however the sound is cut into blocks.
#[derive(Clone, Debug)]
pub(crate) struct MainOut {
    peaks: Vec<f32>,
    written: u64,
    read: u64,
    behind: u64,
}

impl MainOut {
    pub fn new(rate: f32) -> MainOut {
        let behind = ((MAIN_BEHIND * rate as f64).ceil() as usize).max(MAX_BLOCK);
        let size = (behind + MAX_BLOCK).next_power_of_two();
        MainOut { peaks: vec![0.0; size], written: 0, read: 0, behind: behind as u64 }
    }

    pub fn heard(&mut self, frames: impl Iterator<Item = f32>) {
        let mask = self.peaks.len() - 1;
        for x in frames {
            self.peaks[self.written as usize & mask] = if x.is_finite() { x } else { 0.0 };
            self.written += 1;
        }
    }

    pub fn next(&mut self) -> f32 {
        let at = self.read.checked_sub(self.behind).filter(|at| *at < self.written);
        self.read += 1;
        at.map_or(0.0, |at| self.peaks[at as usize & (self.peaks.len() - 1)])
    }

    pub fn skip(&mut self, frames: usize) {
        self.read += frames as u64;
    }
}

/// Four random values that change together, one draw a step.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Draws {
    seed: u64,
    from: [f32; 4],
    to: [f32; 4],
}

impl Default for Draws {
    fn default() -> Draws {
        let mut d = Draws { seed: 0x9E37_79B9_7F4A_7C15, from: [0.5; 4], to: [0.5; 4] };
        d.draw(0.0, 0.5);
        d
    }
}

/// How much of a new value has arrived `phase` (0 to 1) into its step, and how much of it is
/// left. The envelope value below a half glides there over part of the step, a half holds it and
/// above a half lets it fall away.
pub fn contour(envelope: f32, phase: f32) -> (f32, f32) {
    let side = (envelope.clamp(0.0, 1.0) - 0.5) * 2.0;
    let p = phase.clamp(0.0, 1.0);
    if side.abs() < 0.005 {
        (1.0, 1.0)
    } else if side < 0.0 {
        ((p / -side).min(1.0), 1.0)
    } else {
        (1.0, (1.0 - p).powf(8.0 * side))
    }
}

impl Draws {
    fn unit(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 40) as f32 / (1u64 << 24) as f32
    }

    /// The next four values, leaving from where the last ones had got to at `phase`.
    pub fn draw(&mut self, phase: f32, envelope: f32) {
        let (arrived, _) = contour(envelope, phase);
        for i in 0..4 {
            self.from[i] += (self.to[i] - self.from[i]) * arrived;
            self.to[i] = self.unit();
        }
    }

    /// Value `i`, 0 to 1, and how much of it is left.
    pub fn at(&self, i: usize, phase: f32, envelope: f32) -> (f32, f32) {
        let (arrived, left) = contour(envelope, phase);
        (self.from[i] + (self.to[i] - self.from[i]) * arrived, left)
    }
}

/// Where the four MIDI controllers stand; none until each has moved.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Controllers {
    to: [Option<f32>; 4],
    now: [Option<f32>; 4],
}

impl Controllers {
    pub fn moved(&mut self, i: usize, value: u8) {
        if let Some(t) = self.to.get_mut(i) {
            *t = Some(value.min(127) as f32 / 127.0);
        }
    }

    /// Moves on by `seconds`.
    pub fn glide(&mut self, seconds: f64) {
        let k = 1.0 - (-seconds / CONTROLLER_GLIDE).exp() as f32;
        for (now, to) in self.now.iter_mut().zip(self.to) {
            if let (Some(n), Some(t)) = (now.as_mut(), to) {
                *n += (t - *n) * k;
                if (t - *n).abs() < 1e-4 {
                    *n = t;
                }
            }
        }
    }

    /// Controller `i` as it glides, starting from `rest` when it first moves.
    pub fn at(&mut self, i: usize, rest: f32) -> Option<f32> {
        self.to[i]?;
        Some(*self.now[i].get_or_insert(rest))
    }
}

/// A controller's travel with its middle, 64, at exactly a half.
pub fn centred(x: f32) -> f32 {
    const MIDDLE: f32 = 64.0 / 127.0;
    if x <= MIDDLE { 0.5 * x / MIDDLE } else { 0.5 + 0.5 * (x - MIDDLE) / (1.0 - MIDDLE) }
}

/// The inverse of `centred`.
pub(crate) fn uncentred(p: f32) -> f32 {
    const MIDDLE: f32 = 64.0 / 127.0;
    if p <= 0.5 { p * 2.0 * MIDDLE } else { MIDDLE + (p - 0.5) * 2.0 * (1.0 - MIDDLE) }
}
