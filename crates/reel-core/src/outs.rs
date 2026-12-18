//! What each channel of the output carries: the main out as ever, or each tape track on a pair
//! of its own. Only what goes to the device is laid out; nothing that records, samples or
//! listens to the main out is.

use crate::instrument::MAX_BLOCK;
use reel_dsp::Frame;
use reel_tape::{Stems, TRACKS};

/// Seconds the output takes to change from one layout to another, and the keys from one pair to
/// another.
const TURN_SECONDS: f64 = 0.01;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// The main out on every pair.
    #[default]
    Main,
    /// Tracks 1 to 4 on the first four pairs.
    Tracks,
    /// The main out on the first pair and tracks 1 to 4 on the next four.
    MainAndTracks,
}

impl Layout {
    pub const ALL: [Layout; 3] = [Layout::Main, Layout::Tracks, Layout::MainAndTracks];

    /// The channels it takes.
    pub fn channels(self) -> usize {
        match self {
            Layout::Main => 2,
            Layout::Tracks => 8,
            Layout::MainAndTracks => 10,
        }
    }

    /// Whether an output of `channels` carries it. The main out goes to any.
    pub fn fits(self, channels: usize) -> bool {
        self == Layout::Main || channels >= self.channels()
    }

    /// The first channel of `track`'s pair, counted from 0.
    pub fn first_channel(self, track: usize) -> Option<usize> {
        match self {
            Layout::Main => None,
            Layout::Tracks => Some(2 * track),
            Layout::MainAndTracks => Some(2 + 2 * track),
        }
    }
}

/// The layout asked for, and the track chosen: without a main out, the keys, the clicks and a
/// mixdown played back go with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outs {
    pub layout: Layout,
    pub track: usize,
}

pub struct Router {
    set: Outs,
    was: Layout,
    now: Layout,
    /// How far the output has changed from `was` to `now`.
    turned: f32,
    turn: f32,
    /// How much of the keys each track's pair has.
    share: [f32; TRACKS],
    keys: Vec<Frame>,
}

impl Router {
    pub fn new(rate: f32) -> Router {
        Router {
            set: Outs::default(),
            was: Layout::Main,
            now: Layout::Main,
            turned: 1.0,
            turn: (1.0 / (TURN_SECONDS * rate.max(1.0) as f64)) as f32,
            share: [1.0, 0.0, 0.0, 0.0],
            keys: vec![[0.0; 2]; MAX_BLOCK],
        }
    }

    pub fn set(&mut self, outs: Outs) {
        self.set = Outs { track: outs.track.min(TRACKS - 1), ..outs };
    }

    fn wanted(&self, channels: usize) -> Layout {
        if self.set.layout.fits(channels) { self.set.layout } else { Layout::Main }
    }

    /// Whether the tracks by themselves are needed for the next block of `channels`.
    pub fn needs_tracks(&self, channels: usize) -> bool {
        self.wanted(channels) != Layout::Main || self.now != Layout::Main || self.turned < 1.0
    }

    /// Room for what is heard that is not on the tape, cleared, for a block of `frames`.
    pub fn beside(&mut self, frames: usize) -> &mut [Frame] {
        self.keys[..frames].fill([0.0; 2]);
        &mut self.keys[..frames]
    }

    /// Adds the keys, as `stems` has them, and `clicks` to what `beside` gave.
    pub fn add(&mut self, stems: &Stems, clicks: &[Frame]) {
        for (k, (o, c)) in self.keys.iter_mut().zip(clicks).enumerate() {
            let live = stems.keys(k);
            *o = [o[0] + live[0] + c[0], o[1] + live[1] + c[1]];
        }
    }

    /// Lays `out`, which holds the main out on every pair, out as asked; `recording` is the
    /// track being recorded, whose pair the keys go with then. With the main out alone `out` is
    /// not touched.
    pub fn lay_out(&mut self, out: &mut [f32], channels: usize, stems: &Stems, recording: Option<usize>) {
        let channels = channels.max(1);
        let want = self.wanted(channels);
        if self.turned >= 1.0 && want != self.now {
            (self.was, self.now, self.turned) = (self.now, want, 0.0);
        }
        if self.turned >= 1.0 && self.now == Layout::Main || !stems.on() {
            return;
        }
        let with = recording.unwrap_or(self.set.track);
        for (k, frame) in out.chunks_exact_mut(channels).enumerate() {
            self.turned = (self.turned + self.turn).min(1.0);
            for (t, s) in self.share.iter_mut().enumerate() {
                let to = if t == with { 1.0 } else { 0.0 };
                *s += (to - *s).clamp(-self.turn, self.turn);
            }
            for (c, x) in frame.iter_mut().enumerate() {
                let to = self.channel(self.now, c, k, *x, stems);
                *x = if self.turned < 1.0 {
                    let from = self.channel(self.was, c, k, *x, stems);
                    from + (to - from) * self.turned
                } else {
                    to
                };
            }
        }
    }

    /// What channel `c` carries in frame `k` under `layout`, where `main` is the main out's.
    fn channel(&self, layout: Layout, c: usize, k: usize, main: f32, stems: &Stems) -> f32 {
        let first = match layout {
            Layout::Main => return main,
            Layout::MainAndTracks if c < 2 => return main,
            Layout::MainAndTracks => 2,
            Layout::Tracks => 0,
        };
        let (t, side) = ((c - first) / 2, c % 2);
        if t >= TRACKS {
            return 0.0;
        }
        let x = stems.track(t, k)[side];
        if layout == Layout::Tracks && self.share[t] > 0.0 { x + self.keys[k][side] * self.share[t] } else { x }
    }
}
