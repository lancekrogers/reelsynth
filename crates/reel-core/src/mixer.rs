//! The mixer and master section: per-track level, pan and mute, then the EQ, the master effect
//! and the master out. One struct holds the settings and one runs them, for the callback and
//! for an offline mixdown alike.

use crate::sound::{EffectKind, Module};
use reel_dsp::Frame;
use reel_dsp::fx::Effects;
use reel_dsp::mix::{Drive, Eq, UNITY_LEVEL, level_gain, pan_gains};
use reel_tape::TRACKS;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackMix {
    /// 0 to 99; 80 leaves the track as it is.
    pub level: f32,
    /// -1 left to 1 right.
    pub pan: f32,
    pub mute: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqSet {
    /// Low, mid and high, 0 to 1 with 0.5 flat.
    pub values: [f32; 3],
    /// 0 to 1; at 0 the EQ is out of the path.
    pub amount: f32,
    pub on: [bool; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MasterOut {
    /// 0 to 99 each; 80 is unity.
    pub left: f32,
    pub right: f32,
    /// 0 to 1; 0 is out of the path.
    pub drive: f32,
    /// 0 to 1, 20 ms to 2 s.
    pub release: f32,
    /// Both sides of the drive follow the louder one.
    pub link: bool,
}

/// Everything the mixer mode sets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mix {
    pub tracks: [TrackMix; TRACKS],
    pub eq: EqSet,
    pub fx: Module<EffectKind>,
    pub out: MasterOut,
    /// What reaches the speakers, 0 to 99 with 80 at unity; mixdowns and sampling are taken
    /// before it.
    pub volume: f32,
}

impl Default for Mix {
    fn default() -> Mix {
        Mix {
            tracks: [TrackMix { level: UNITY_LEVEL, pan: 0.0, mute: false }; TRACKS],
            eq: EqSet { values: [0.5; 3], amount: 1.0, on: [true; 3] },
            fx: Module::off(EffectKind::Reverb),
            out: MasterOut { left: UNITY_LEVEL, right: UNITY_LEVEL, drive: 0.0, release: 0.5, link: true },
            volume: UNITY_LEVEL,
        }
    }
}

impl Mix {
    /// Left and right gain of each track: level, pan and mute together.
    pub fn track_gains(&self) -> [[f32; 2]; TRACKS] {
        self.tracks.map(|t| {
            if t.mute {
                return [0.0; 2];
            }
            let g = level_gain(t.level);
            let [l, r] = pan_gains(t.pan);
            [g * l, g * r]
        })
    }
}

/// What the panel reads back about the mix: levels since it last looked, the drive's
/// reduction, and the mixdown's progress.
#[derive(Debug, Default)]
pub struct MixShared {
    pub tracks: [AtomicU32; TRACKS],
    pub out: [AtomicU32; 2],
    pub reduction: AtomicU32,
    /// Frames sent to the mixdown since it started.
    pub recorded: AtomicU64,
    pub recording: AtomicBool,
    /// Frames of the mixdown the ring could not take.
    pub dropped: AtomicU64,
    /// The mixdown reached its longest and stopped.
    pub full: AtomicBool,
    pub playing: AtomicBool,
    /// Mixdowns the callback has started recording; the worker tells takes apart by it.
    pub takes: AtomicU64,
    /// Playbacks the callback has started.
    pub plays: AtomicU64,
    /// The last playback whose final frame the worker has sent.
    pub play_ended: AtomicU64,
    /// Frames of a mixdown played back.
    pub played: AtomicU64,
    /// Where the sampler's newest note is in its recording, plus one; zero when none plays.
    pub sample_head: AtomicU32,
}

fn take(a: &AtomicU32) -> f32 {
    f32::from_bits(a.swap(0, Ordering::Relaxed))
}

fn raise(a: &AtomicU32, v: f32) {
    let now = f32::from_bits(a.load(Ordering::Relaxed));
    if v > now {
        a.store(v.to_bits(), Ordering::Relaxed);
    }
}

impl MixShared {
    pub fn new() -> Arc<MixShared> {
        Arc::new(MixShared::default())
    }

    /// The peak of each track and of the master out since the last call, and the deepest
    /// drive reduction in dB (as a positive number).
    pub fn take_levels(&self) -> ([f32; TRACKS], [f32; 2], f32) {
        (self.tracks.each_ref().map(take), self.out.each_ref().map(take), take(&self.reduction))
    }

    pub fn note_sample_head(&self, head: Option<f32>) {
        self.sample_head.store(head.map_or(0.0, |h| h + 1.0).to_bits(), Ordering::Relaxed);
    }

    /// Where the sampler's newest note is, as a fraction of its recording.
    pub fn sample_head(&self) -> Option<f32> {
        let v = f32::from_bits(self.sample_head.load(Ordering::Relaxed));
        (v >= 1.0).then_some(v - 1.0)
    }

    pub fn note_tracks(&self, peaks: [f32; TRACKS]) {
        for (a, p) in self.tracks.iter().zip(peaks) {
            raise(a, p);
        }
    }
}

/// The master section as it runs: EQ, the master effect and the master out.
pub struct Master {
    eq: Eq,
    fx: Effects,
    drive: Drive,
    gain: [f32; 2],
    monitor: f32,
    glide: f32,
}

impl Master {
    pub fn new(rate: f32) -> Master {
        Master {
            eq: Eq::new(rate),
            fx: Effects::new(rate),
            drive: Drive::new(rate),
            gain: [1.0; 2],
            monitor: 1.0,
            glide: 1.0 - (-1.0 / (0.01 * rate.max(1.0))).exp(),
        }
    }

    /// Runs `buf` through the EQ, the master effect and the master out, in place. At the
    /// mix's resting settings it leaves `buf` exactly as it was.
    pub fn process(&mut self, mix: &Mix, tempo: f64, buf: &mut [Frame], shared: Option<&MixShared>) {
        let eq = Eq::target(mix.eq.values, mix.eq.amount, mix.eq.on);
        self.eq.process(eq, buf);
        let kind = mix.fx.on.then(|| mix.fx.kind.fx());
        self.fx.process(kind, mix.fx.params, tempo, mix.fx.shifted[0] >= 0.5, buf);
        let o = &mix.out;
        self.drive.process(o.drive, o.release, o.link, buf);
        let target = [level_gain(o.left), level_gain(o.right)];
        if self.gain != target || target != [1.0; 2] {
            for f in buf.iter_mut() {
                for c in 0..2 {
                    let g = self.gain[c] + (target[c] - self.gain[c]) * self.glide;
                    self.gain[c] = if (g - target[c]).abs() < 1e-5 { target[c] } else { g };
                    f[c] *= self.gain[c];
                }
            }
        }
        if let Some(s) = shared {
            let peak = buf.iter().fold([0.0f32; 2], |p, f| [p[0].max(f[0].abs()), p[1].max(f[1].abs())]);
            raise(&s.out[0], peak[0]);
            raise(&s.out[1], peak[1]);
            raise(&s.reduction, -self.drive.take_reduction());
        }
    }

    /// Scales `buf` by the volume, gliding to it; at unity `buf` is left as it was.
    pub fn volume(&mut self, volume: f32, buf: &mut [Frame]) {
        let target = level_gain(volume);
        if self.monitor == target && target == 1.0 {
            return;
        }
        for f in buf.iter_mut() {
            let g = self.monitor + (target - self.monitor) * self.glide;
            self.monitor = if (g - target).abs() < 1e-5 { target } else { g };
            f[0] *= self.monitor;
            f[1] *= self.monitor;
        }
    }
}
