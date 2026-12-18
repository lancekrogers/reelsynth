//! Each track by itself as the tape plays it, before the mixer: for an output with a pair of
//! channels for each. Made only while asked for, beside the sum, which it never changes.

use crate::style::Style;
use crate::tape::{RATE, TRACKS};
use crate::transport::MAX_FRAMES;
use reel_dsp::Frame;

pub struct Stems {
    on: bool,
    tracks: [Vec<Frame>; TRACKS],
    /// What is played live, as loud as the sum has it.
    keys: Vec<Frame>,
    at: usize,
    tone: [Tone; TRACKS],
}

/// A style's running state: its two low-pass stages and its hiss.
pub(crate) struct Tone {
    z: [[f32; 2]; 2],
    rng: u32,
}

impl Tone {
    pub fn new(seed: u32) -> Tone {
        Tone { z: [[0.0; 2]; 2], rng: seed }
    }

    /// How far the style's low-pass moves each frame.
    pub fn step(st: &Style) -> f32 {
        1.0 - (-std::f32::consts::TAU * st.bandwidth_hz / RATE as f32).exp()
    }

    /// `f` with the style's treble, saturation and hiss; `lp` is its `step`.
    pub fn colour(&mut self, st: &Style, lp: f32, mut f: Frame) -> Frame {
        let Tone { z, rng } = self;
        for (c, x) in f.iter_mut().enumerate() {
            let mut v = *x;
            if st.bandwidth_hz > 0.0 {
                z[0][c] += lp * (v - z[0][c]);
                z[1][c] += lp * (z[0][c] - z[1][c]);
                v = z[1][c];
            }
            if st.drive > 0.0 {
                v = (v * (1.0 + st.drive)).tanh() / (1.0 + st.drive);
            }
            if st.hiss > 0.0 {
                *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                v += st.hiss * ((*rng >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0);
            }
            *x = v;
        }
        f
    }
}

impl Stems {
    pub(crate) fn new() -> Stems {
        Stems {
            on: false,
            tracks: std::array::from_fn(|_| vec![[0.0; 2]; MAX_FRAMES]),
            keys: vec![[0.0; 2]; MAX_FRAMES],
            at: 0,
            tone: std::array::from_fn(|t| Tone::new(0x51ed_270b ^ (t as u32 + 1).wrapping_mul(0x9e37_79b9))),
        }
    }

    pub(crate) fn set(&mut self, on: bool) {
        if on && !self.on {
            for t in &mut self.tone {
                t.z = [[0.0; 2]; 2];
            }
        }
        self.on = on;
    }

    pub fn on(&self) -> bool {
        self.on
    }

    /// Starts a new block.
    pub(crate) fn begin(&mut self) {
        self.at = 0;
    }

    /// The next frame of each track.
    pub(crate) fn push(&mut self, st: &Style, lp: f32, frames: [Frame; TRACKS]) {
        for ((track, tone), f) in self.tracks.iter_mut().zip(&mut self.tone).zip(frames) {
            if let Some(o) = track.get_mut(self.at) {
                *o = tone.colour(st, lp, f);
            }
        }
        self.at += 1;
    }

    /// `n` frames of a tape that stands still.
    pub(crate) fn skip(&mut self, n: usize) {
        if self.on {
            let end = (self.at + n).min(MAX_FRAMES);
            for t in &mut self.tracks {
                t[self.at.min(end)..end].fill([0.0; 2]);
            }
            self.at = end;
        }
    }

    /// The tracks' first `n` frames, while they are made.
    pub(crate) fn lanes(&mut self, n: usize) -> Option<[&mut [Frame]; TRACKS]> {
        self.on.then(|| self.tracks.each_mut().map(|t| &mut t[..n]))
    }

    /// Frame `k` as it is heard: the tape at `gain`, and `keys` beside it.
    pub(crate) fn mix(&mut self, k: usize, gain: f32, keys: Frame) {
        if self.on {
            for t in &mut self.tracks {
                t[k] = t[k].map(|x| x * gain);
            }
            self.keys[k] = keys;
        }
    }

    /// Frame `k` of the last block of track `t`.
    pub fn track(&self, t: usize, k: usize) -> Frame {
        self.tracks[t][k]
    }

    /// Frame `k` of the last block of what is played live.
    pub fn keys(&self, k: usize) -> Frame {
        self.keys[k]
    }
}
