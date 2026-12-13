//! Stereo effects. Every buffer is made when an effect is made, sized for the rate, so changing
//! values, switching on or off and processing allocate nothing.

mod delay;
mod drive;
mod reverb;

pub use delay::{DIVISIONS, Delay, MAX_DELAY, delay_seconds};
pub use drive::{Drive, cutoff_hz};
pub use reverb::{Reverb, reverb_seconds};

use crate::Frame;

/// Which effect, in the order the chooser lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxKind {
    Delay,
    Reverb,
    Drive,
}

/// One of each effect, made up front, so switching between them allocates nothing.
pub struct Effects {
    delay: Delay,
    reverb: Reverb,
    drive: Drive,
    current: Option<FxKind>,
}

impl Effects {
    pub fn new(rate: f32) -> Self {
        Effects { delay: Delay::new(rate), reverb: Reverb::new(rate), drive: Drive::new(rate), current: None }
    }

    /// Processes `buf` in place with `kind` (or passes it through when `None`). A switch to
    /// another effect, or from off to on, starts that effect from silence.
    pub fn process(&mut self, kind: Option<FxKind>, params: [f32; 4], tempo: f64, synced: bool, buf: &mut [Frame]) {
        if kind != self.current {
            match kind {
                Some(FxKind::Delay) => self.delay.clear(),
                Some(FxKind::Reverb) => self.reverb.clear(),
                Some(FxKind::Drive) => self.drive.clear(),
                None => {}
            }
            self.current = kind;
        }
        match kind {
            Some(FxKind::Delay) => {
                self.delay.set(params, if synced { Some(tempo) } else { None });
                self.delay.process(buf);
            }
            Some(FxKind::Reverb) => {
                self.reverb.set(params);
                self.reverb.process(buf);
            }
            Some(FxKind::Drive) => {
                self.drive.set(params);
                self.drive.process(buf);
            }
            None => {}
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
