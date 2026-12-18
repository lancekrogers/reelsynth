//! Click sync: a pulse for other machines on the left of the output, and everything heard, as
//! mono, on the right. Only what goes to the device is split; nothing that records, samples or
//! listens to the main out is.

/// How high a pulse stands. It does not follow the volume, and leaves 0.9 dB below full scale.
pub const PULSE_LEVEL: f32 = 0.9;
pub const PULSE_SECONDS: f64 = 0.005;
/// Seconds the output takes to split or join again.
const TURN_SECONDS: f64 = 0.01;
/// Frames a place may be worked out late by before it counts as the next frame.
const SLACK: f64 = 1e-5;

/// How often the pulse comes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClickRate {
    /// No pulse, and the output is left as it is.
    #[default]
    Off,
    Eighths,
    Sixteenths,
}

impl ClickRate {
    /// Sixteenth steps from one pulse to the next.
    fn steps(self) -> u64 {
        if self == ClickRate::Sixteenths { 1 } else { 2 }
    }
}

/// The pulses, counted in whole frames from the last change of tempo so their places do not
/// depend on the block size or drift.
pub struct ClickSync {
    rate: ClickRate,
    length: usize,
    running: bool,
    /// Steps at the last change of tempo, and the frames since.
    anchor: f64,
    frames: u64,
    per_frame: f64,
    /// The step the next pulse falls on.
    next: u64,
    /// The first MIDI clock has not arrived yet.
    waiting: bool,
    left: usize,
    /// Frames until another pulse may start, so a nudge cannot run two together.
    rest: usize,
    /// How far the output is split, 0 to 1.
    split: f32,
    turn: f32,
    pulses: Vec<f32>,
}

impl ClickSync {
    pub fn new(rate: f32, block: usize) -> ClickSync {
        ClickSync {
            rate: ClickRate::Off,
            length: ((PULSE_SECONDS * rate as f64).round() as usize).max(1),
            running: false,
            anchor: 0.0,
            frames: 0,
            per_frame: 0.0,
            next: 0,
            waiting: true,
            left: 0,
            rest: 0,
            split: 0.0,
            turn: (1.0 / (TURN_SECONDS * rate.max(1.0) as f64)) as f32,
            pulses: vec![0.0; block],
        }
    }

    pub fn set(&mut self, rate: ClickRate) {
        let (old, new) = (self.rate.steps(), rate.steps());
        self.rate = rate;
        if new > old {
            self.next = self.next.next_multiple_of(new);
        } else if new < old && self.next >= new && (self.next - new) as f64 > self.phase() {
            self.next -= new;
        }
    }

    fn phase(&self) -> f64 {
        self.anchor + self.frames as f64 * self.per_frame
    }

    /// Follows the tape and the sequencers: pulses start with the first to play, on its first
    /// frame, and stop with the last.
    pub fn run(&mut self, on: bool) {
        if on && !self.running {
            self.start(0.0);
        }
        self.running = on;
    }

    /// Counts again from `steps`, as when a MIDI clock starts or continues.
    pub fn start(&mut self, steps: f64) {
        (self.anchor, self.frames) = (steps, 0);
        self.next = ((steps - 1e-9).ceil().max(0.0) as u64).next_multiple_of(self.rate.steps());
        self.waiting = true;
    }

    /// Moves every pulse to come by `steps`, sooner when positive.
    pub fn shift(&mut self, steps: f64) {
        self.anchor += steps;
    }

    /// A MIDI clock arrived: the first marks the start, each after it moves `steps`.
    pub fn clock(&mut self, steps: f64) {
        if !std::mem::take(&mut self.waiting) {
            self.anchor += steps;
        }
    }

    /// The frame of this block the next pulse is due on, if it is known.
    fn due(&self) -> usize {
        let ahead = self.next as f64 - self.anchor;
        if self.per_frame > 0.0 {
            let at = (ahead / self.per_frame - SLACK).ceil() - self.frames as f64;
            return at.clamp(0.0, u32::MAX as f64) as usize;
        }
        let here = !self.waiting && ahead <= self.frames as f64 * self.per_frame + 1e-9;
        if here { 0 } else { usize::MAX }
    }

    /// Works out the next `n` frames of pulses at `per_frame` steps a frame, or at the MIDI
    /// clock's when that is 0.
    pub fn process(&mut self, n: usize, per_frame: f64) {
        if per_frame != self.per_frame {
            (self.anchor, self.frames) = (self.phase(), 0);
            self.per_frame = per_frame;
        }
        let on = self.rate != ClickRate::Off;
        if !on {
            self.left = 0;
        }
        let mut due = if self.running { self.due() } else { usize::MAX };
        for k in 0..n {
            if due <= k && self.rest == 0 {
                self.left = if on { self.length } else { 0 };
                self.rest = 2 * self.length;
                self.next += self.rate.steps();
                due = self.due();
            }
            self.pulses[k] = if self.left > 0 { PULSE_LEVEL } else { 0.0 };
            self.left = self.left.saturating_sub(1);
            self.rest = self.rest.saturating_sub(1);
        }
        self.frames += n as u64;
    }

    /// Splits `out`, the same frames as the last `process`: pulses on the first channel of each
    /// pair and the sound as mono on the second. Every pair holds the main out here; one that
    /// is to carry a track is written over afterwards, so no track ever has a pulse. With click
    /// sync off `out` is not touched, nor is an output of one channel, which cannot be split.
    pub fn split(&mut self, out: &mut [f32], channels: usize) {
        let target = if self.rate == ClickRate::Off { 0.0 } else { 1.0 };
        if channels < 2 || self.split == 0.0 && target == 0.0 {
            return;
        }
        for (frame, pulse) in out.chunks_exact_mut(channels).zip(&self.pulses) {
            self.split = (self.split + (target - self.split).clamp(-self.turn, self.turn)).clamp(0.0, 1.0);
            let (s, mono) = (self.split, 0.5 * (frame[0] + frame[1]));
            for pair in frame.as_chunks_mut::<2>().0 {
                pair[0] = (pair[0] * (1.0 - s) + pulse).clamp(-1.0, 1.0);
                pair[1] = pair[1] * (1.0 - s) + mono * s;
            }
        }
    }
}
