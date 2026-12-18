//! Stereo effects. Every buffer is made when an effect is made, sized for the rate, so changing
//! values, switching on or off and processing allocate nothing.

mod codec;
mod coil;
mod delay;
mod drive;
mod dual_filter;
mod dynamic;
pub(crate) mod parts;
mod phaser;
mod plate;
mod reducer;
mod reverb;
mod sideband;
mod space;

pub use codec::{Codec, DATA_HZ, baud_rate, codec_band, codec_bits, codec_loss};
pub use coil::{Coil, coil_delay, coil_seconds, coil_tone_hz};
pub use delay::{DIVISIONS, Delay, MAX_DELAY, delay_seconds};
pub use drive::{Drive, cutoff_hz};
pub use dual_filter::{DualFilter, dual_high_hz, dual_low_hz, dual_octaves, dual_response_db};
pub use dynamic::{DynamicLowPass, hit_drive, hit_octaves, hit_power_db, hit_response_db};
pub use phaser::{Phaser, phaser_hz, phaser_octaves, phaser_response_db, phaser_speed};
pub use plate::{Plate, plate_feedback, plate_seconds};
pub use reducer::{MAX_BITS, REDUCER_MODELS, Reducer, reducer_bits, reducer_curve, reducer_hz, reducer_model};
pub use reverb::{Reverb, reverb_seconds};
pub use sideband::{SidebandDelay, shift_hz, sideband_balance, sideband_feedback};
pub use space::{Space, gate_hold};

use crate::Frame;

/// Which effect, in the order the chooser lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxKind {
    Delay,
    Reverb,
    Drive,
    Space,
    DynamicLowPass,
    Coil,
    Plate,
    DualFilter,
    Codec,
    SidebandDelay,
    Phaser,
    Reducer,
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
    dynamic: DynamicLowPass,
    coil: Coil,
    plate: Plate,
    dual: DualFilter,
    codec: Codec,
    sideband: SidebandDelay,
    phaser: Phaser,
    reducer: Reducer,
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
            dynamic: DynamicLowPass::new(rate),
            coil: Coil::new(rate),
            plate: Plate::new(rate),
            dual: DualFilter::new(rate),
            codec: Codec::new(rate),
            sideband: SidebandDelay::new(rate),
            phaser: Phaser::new(rate),
            reducer: Reducer::new(rate),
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
            g = if target == 1.0 { (g + self.step).min(1.0) } else { (g - self.step).max(0.0) };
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
            FxKind::DynamicLowPass => self.dynamic.clear(),
            FxKind::Coil => self.coil.clear(),
            FxKind::Plate => self.plate.clear(),
            FxKind::DualFilter => self.dual.clear(),
            FxKind::Codec => self.codec.clear(),
            FxKind::SidebandDelay => self.sideband.clear(),
            FxKind::Phaser => self.phaser.clear(),
            FxKind::Reducer => self.reducer.clear(),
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
            FxKind::DynamicLowPass => {
                self.dynamic.set(params);
                self.dynamic.process(buf);
            }
            FxKind::Coil => {
                self.coil.set(params);
                self.coil.process(buf);
            }
            FxKind::Plate => {
                self.plate.set(params);
                self.plate.process(buf);
            }
            FxKind::DualFilter => {
                self.dual.set(params);
                self.dual.process(buf);
            }
            FxKind::Codec => {
                self.codec.set(params);
                self.codec.process(buf);
            }
            FxKind::SidebandDelay => {
                self.sideband.set(params);
                self.sideband.process(buf);
            }
            FxKind::Phaser => {
                self.phaser.set(params);
                self.phaser.process(buf);
            }
            FxKind::Reducer => {
                self.reducer.set(params);
                self.reducer.process(buf);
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
