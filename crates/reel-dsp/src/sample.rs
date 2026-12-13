//! Recorded or loaded sound for the samplers, kept at the engine's rate.

use crate::Frame;
use crate::interp::{Reader, Slice};

/// Longest synth sample, in seconds.
pub const SYNTH_SECONDS: f32 = 20.0;
/// Length of the drum sampler's recording, in seconds.
pub const DRUM_SECONDS: f32 = 12.0;

/// Sound for a sampler, at the rate it plays at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    pub frames: Vec<Frame>,
    pub rate: f32,
}

impl Sample {
    pub fn new(frames: Vec<Frame>, rate: f32) -> Sample {
        Sample { frames, rate }
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn seconds(&self) -> f32 {
        self.frames.len() as f32 / self.rate.max(1.0)
    }

    /// The same sound at `rate`: copied when the rates match, else read band-limited.
    pub fn at_rate(&self, rate: f32) -> Sample {
        if (rate - self.rate).abs() < 0.5 || self.frames.is_empty() {
            return Sample::new(self.frames.clone(), rate);
        }
        let step = self.rate as f64 / rate as f64;
        let n = (self.frames.len() as f64 / step).floor() as usize;
        let mut reader = Reader::with_max_stretch(step.max(1.0));
        let src = Slice(&self.frames);
        let frames = (0..n).map(|i| reader.read(&src, i as f64 * step, step.max(1.0))).collect();
        Sample::new(frames, rate)
    }

    /// The loudest sample, 0 to 1 and above.
    pub fn peak(&self) -> f32 {
        self.frames.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()))
    }

    /// The first `seconds` of the sound.
    pub fn truncated(mut self, seconds: f32) -> Sample {
        let max = (seconds * self.rate) as usize;
        self.frames.truncate(max);
        self
    }
}
