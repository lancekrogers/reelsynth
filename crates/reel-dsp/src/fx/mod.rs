//! Stereo effects. Every buffer is made when an effect is made, sized for the rate, so changing
//! values, switching on or off and processing allocate nothing.

mod coil;
mod compressor;
mod delay;
mod drive;
mod reverb;
mod space;

pub use coil::{Coil, coil_delay, coil_seconds, coil_tone_hz};
pub use compressor::{Compressor, attack_seconds, power_db, reduction_db, release_seconds, split_hz, steady_gain_db};
pub use delay::{DIVISIONS, Delay, MAX_DELAY, delay_seconds};
pub use drive::{Drive, cutoff_hz};
pub use reverb::{Reverb, reverb_seconds};
pub use space::{Space, gate_hold};

use crate::Frame;
use drive::knee;

/// Which effect, in the order the chooser lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxKind {
    Delay,
    Reverb,
    Drive,
    Space,
    Compressor,
    Coil,
}

/// Seconds an effect takes to fade in when it is switched on, or out when it is switched off.
const FADE: f32 = 0.02;
/// The longest buffer `Effects::process` takes in one piece; longer ones are split.
const CHUNK: usize = 256;

/// One of each effect, made up front, so switching between them allocates nothing.
pub struct Effects {
    delay: Delay,
    reverb: Reverb,
    drive: Drive,
    space: Space,
    compressor: Compressor,
    coil: Coil,
    /// The effect being run: the chosen one, or the last one while it fades out.
    active: Option<FxKind>,
    /// How much of the effect is heard against the dry sound, 0 to 1.
    wet: f32,
    last: ([f32; 4], f64, bool),
    dry: Vec<Frame>,
    step: f32,
}

impl Effects {
    pub fn new(rate: f32) -> Self {
        Effects {
            delay: Delay::new(rate),
            reverb: Reverb::new(rate),
            drive: Drive::new(rate),
            space: Space::new(rate),
            compressor: Compressor::new(rate),
            coil: Coil::new(rate),
            active: None,
            wet: 0.0,
            last: ([0.0; 4], 120.0, false),
            dry: vec![[0.0; 2]; CHUNK],
            step: 1.0 / (FADE * rate).max(1.0),
        }
    }

    /// Processes `buf` in place with `kind` (or passes it through when `None`). Another effect
    /// starts from silence; switching on or off fades over 20 ms, so a tail is not cut.
    pub fn process(&mut self, kind: Option<FxKind>, params: [f32; 4], tempo: f64, synced: bool, buf: &mut [Frame]) {
        for chunk in buf.chunks_mut(CHUNK) {
            self.chunk(kind, params, tempo, synced, chunk);
        }
    }

    fn chunk(&mut self, kind: Option<FxKind>, params: [f32; 4], tempo: f64, synced: bool, buf: &mut [Frame]) {
        if let Some(k) = kind {
            if self.active != Some(k) {
                self.clear(k);
                self.active = Some(k);
                self.wet = 0.0;
            }
            self.last = (params, tempo, synced);
        }
        let Some(k) = self.active else { return };
        let target = if kind.is_some() { 1.0 } else { 0.0 };
        if target == 1.0 && self.wet >= 1.0 {
            self.run(k, params, tempo, synced, buf);
            return;
        }
        let dry = &mut self.dry[..buf.len()];
        dry.copy_from_slice(buf);
        let (p, t, s) = self.last;
        self.run(k, p, t, s, buf);
        let mut g = self.wet;
        for (w, d) in buf.iter_mut().zip(self.dry.iter()) {
            g = if target > g { (g + self.step).min(1.0) } else { (g - self.step).max(0.0) };
            for c in 0..2 {
                w[c] = d[c] + g * (w[c] - d[c]);
            }
        }
        self.wet = g;
        if target == 0.0 && g <= 0.0 {
            self.active = None;
        }
    }

    fn clear(&mut self, k: FxKind) {
        match k {
            FxKind::Delay => self.delay.clear(),
            FxKind::Reverb => self.reverb.clear(),
            FxKind::Drive => self.drive.clear(),
            FxKind::Space => self.space.clear(),
            FxKind::Compressor => self.compressor.clear(),
            FxKind::Coil => self.coil.clear(),
        }
    }

    fn run(&mut self, k: FxKind, params: [f32; 4], tempo: f64, synced: bool, buf: &mut [Frame]) {
        match k {
            FxKind::Delay => {
                self.delay.set(params, if synced { Some(tempo) } else { None });
                self.delay.process(buf);
            }
            FxKind::Reverb => {
                self.reverb.set(params);
                self.reverb.process(buf);
            }
            FxKind::Drive => {
                self.drive.set(params);
                self.drive.process(buf);
            }
            FxKind::Space => {
                self.space.set(params);
                self.space.process(buf);
            }
            FxKind::Compressor => {
                self.compressor.set(params);
                self.compressor.process(buf);
            }
            FxKind::Coil => {
                self.coil.set(params);
                self.coil.process(buf);
            }
        }
    }
}

/// A one-pole smoother toward a target, per sample.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Smooth {
    pub value: f32,
    coef: f32,
}

impl Smooth {
    pub fn new(seconds: f32, rate: f32) -> Self {
        Smooth { value: 0.0, coef: (-1.0 / (seconds * rate)).exp() }
    }

    #[inline]
    pub fn next(&mut self, target: f32) -> f32 {
        self.value = target + (self.value - target) * self.coef;
        self.value
    }
}

/// Ten raised to `db` / 20.
pub fn db(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// `x` mapped from 0..1 onto `lo..hi` on a logarithmic scale.
pub fn log_scale(x: f32, lo: f32, hi: f32) -> f32 {
    lo * (hi / lo).powf(x.clamp(0.0, 1.0))
}
