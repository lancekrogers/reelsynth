//! A processor for a live input: a compressor, an overdrive and a tone control, then a limiter
//! so that nothing that comes in can leave above `CEILING`. Values: volume, compressor, tone,
//! overdrive.

use crate::fx::{Smooth, db};
use crate::{Frame, Params};

/// The loudest the processor and the vocoder let through.
pub const CEILING: f32 = 0.7;
/// The level of a tone that the compressor and the overdrive leave as loud as it was.
pub const REFERENCE_DB: f32 = -12.0;
/// The volume value that leaves the level as it is.
pub const UNITY_VOLUME: f32 = 0.7;
/// The most the overdrive pushes into its curve, in dB.
pub const MAX_DRIVE_DB: f32 = 36.0;
/// How far the tone control tilts each side, in dB.
pub const MAX_TILT_DB: f32 = 9.0;
/// Where the tone control turns, in Hz.
pub const TILT_HZ: f32 = 700.0;

const ATTACK: f32 = 0.005;
const RELEASE: f32 = 0.12;
/// How long the level the compressor goes by outlasts each peak.
const HOLD: f32 = 0.03;
/// How quickly turns of the encoders reach the sound.
const GLIDE: f32 = 0.01;
/// How quickly the sound comes in and goes as keys are pressed and let go.
const GATE: f32 = 0.005;
/// The overdrive value by which the dry sound is all gone.
const DRIVE_IN: f32 = 0.1;

/// The gain of a volume value: silent at 0, unchanged at `UNITY_VOLUME`, twice as loud at 1.
pub fn volume_gain(v: f32) -> f32 {
    let x = v.clamp(0.0, 1.0) / UNITY_VOLUME;
    x * x
}

/// The compressor's threshold in dB and its ratio for a compressor value, or none when it is off.
pub fn compression(v: f32) -> Option<(f32, f32)> {
    let v = v.clamp(0.0, 1.0);
    (v > 0.0).then(|| (-10.0 - 30.0 * v, 1.0 + 7.0 * v))
}

/// How many dB the compressor takes off a steady level of `level` dB.
pub fn reduction_db(v: f32, level: f32) -> f32 {
    compression(v).map_or(0.0, |(threshold, ratio)| (level - threshold).max(0.0) * (1.0 - 1.0 / ratio))
}

/// The gain in dB that makes up for what the compressor takes off a tone at the reference level.
pub fn makeup_db(v: f32) -> f32 {
    reduction_db(v, REFERENCE_DB)
}

/// The dB the tone control adds above its turning point, and takes off below it.
pub fn tilt_db(v: f32) -> f32 {
    (v.clamp(0.0, 1.0) - 0.5) * 2.0 * MAX_TILT_DB
}

/// What the overdrive makes of a steady `x`.
pub fn driven(v: f32, x: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    let wet = (v / DRIVE_IN).min(1.0);
    let g = db(MAX_DRIVE_DB * v);
    x + wet * ((g * x).tanh() / drive_level(g) - x)
}

/// What brings a tone at the reference level back to its level after a push of `g`.
fn drive_level(g: f32) -> f32 {
    let at = db(REFERENCE_DB);
    (g * at).tanh() / at
}

/// The integral of the overdrive's curve.
fn area(u: f64) -> f64 {
    let a = u.abs();
    a + (-2.0 * a).exp().ln_1p() - std::f64::consts::LN_2
}

/// The overdrive's curve averaged between two samples, which keeps the tones it adds from
/// folding back as false ones.
#[inline]
fn curve(from: f64, to: f64) -> f64 {
    let d = to - from;
    if d.abs() < 1e-3 { (0.5 * (from + to)).tanh() } else { (area(to) - area(from)) / d }
}

/// Holds a sound under `CEILING`: at once when it is louder, back over a tenth of a second.
pub(crate) struct Limiter {
    held: f32,
    fall: f32,
}

impl Limiter {
    pub(crate) fn new(rate: f32) -> Self {
        Limiter { held: 0.0, fall: (-1.0 / (0.1 * rate)).exp() }
    }

    #[inline]
    pub(crate) fn tick(&mut self, f: Frame) -> Frame {
        let peak = f[0].abs().max(f[1].abs());
        self.held = peak.max(self.held * self.fall);
        if self.held <= CEILING {
            return f;
        }
        let g = CEILING / self.held;
        [f[0] * g, f[1] * g]
    }
}

pub struct InputProcessor {
    rate: f32,
    gate: Smooth,
    volume: Smooth,
    push: Smooth,
    wet: Smooth,
    level: Smooth,
    high: Smooth,
    low: Smooth,
    makeup: Smooth,
    peak: f32,
    hold: f32,
    /// The compressor's gain reduction in dB, as it stands.
    reduction: f32,
    attack: f32,
    release: f32,
    last: [f64; 2],
    tilt: [f32; 2],
    tilt_step: f32,
    limiter: Limiter,
    started: bool,
}

impl InputProcessor {
    pub fn new(rate: f32) -> Self {
        let glide = Smooth::new(GLIDE, rate);
        InputProcessor {
            rate,
            gate: Smooth::new(GATE, rate),
            volume: glide,
            push: glide,
            wet: glide,
            level: glide,
            high: glide,
            low: glide,
            makeup: glide,
            peak: 0.0,
            hold: (-1.0 / (HOLD * rate)).exp(),
            reduction: 0.0,
            attack: (-1.0 / (ATTACK * rate)).exp(),
            release: (-1.0 / (RELEASE * rate)).exp(),
            last: [0.0; 2],
            tilt: [0.0; 2],
            tilt_step: 1.0 - (-std::f32::consts::TAU * TILT_HZ / rate).exp(),
            limiter: Limiter::new(rate),
            started: false,
        }
    }

    pub fn rate(&self) -> f32 {
        self.rate
    }

    /// How many dB the compressor is taking off now.
    pub fn reduction(&self) -> f32 {
        self.reduction
    }

    /// Whether any of the input is still being let through.
    pub fn sounding(&self) -> bool {
        self.gate.value > 0.0
    }

    /// Adds the processed `input` to `out`; `open` lets it through.
    pub fn process(&mut self, p: &Params, open: bool, input: &[Frame], out: &mut [Frame]) {
        let target = if open { 1.0 } else { 0.0 };
        if (self.gate.value - target).abs() < 1e-4 {
            self.gate.value = target;
        }
        let drive = p[3].clamp(0.0, 1.0);
        let g = db(MAX_DRIVE_DB * drive);
        let tilt = tilt_db(p[2]);
        let aims = [
            volume_gain(p[0]),
            g,
            (drive / DRIVE_IN).min(1.0),
            1.0 / drive_level(g),
            db(tilt),
            db(-tilt),
            db(makeup_db(p[1])),
        ];
        let glides = [
            &mut self.volume,
            &mut self.push,
            &mut self.wet,
            &mut self.level,
            &mut self.high,
            &mut self.low,
            &mut self.makeup,
        ];
        for (s, aim) in glides.into_iter().zip(aims) {
            if !self.started || (s.value - aim).abs() < 1e-4 * aim.abs().max(1e-3) {
                s.value = aim;
            }
        }
        self.started = true;
        let squeezes = compression(p[1]);
        for (f, o) in input.iter().zip(out.iter_mut()) {
            let gate = self.gate.next(target);
            self.peak = f[0].abs().max(f[1].abs()).max(self.peak * self.hold);
            let want = match squeezes {
                Some((threshold, ratio)) if self.peak > 1e-6 => {
                    (20.0 * self.peak.log10() - threshold).max(0.0) * (1.0 - 1.0 / ratio)
                }
                _ => 0.0,
            };
            let coef = if want > self.reduction { self.attack } else { self.release };
            self.reduction = want + (self.reduction - want) * coef;
            if self.reduction < 1e-4 {
                self.reduction = 0.0;
            }
            let squeeze = self.makeup.next(aims[6]) * if self.reduction > 0.0 { db(-self.reduction) } else { 1.0 };
            let (push, wet, level) = (self.push.next(aims[1]), self.wet.next(aims[2]), self.level.next(aims[3]));
            let (high, low, volume) = (self.high.next(aims[4]), self.low.next(aims[5]), self.volume.next(aims[0]));
            let mut y = [0.0f32; 2];
            for c in 0..2 {
                let x = f[c] * squeeze;
                let u = (push * x) as f64;
                let bent = curve(self.last[c], u) as f32 * level;
                self.last[c] = u;
                let x = if wet > 0.0 { x + wet * (bent - x) } else { x };
                self.tilt[c] += self.tilt_step * (x - self.tilt[c]);
                if self.tilt[c].abs() < 1e-12 {
                    self.tilt[c] = 0.0;
                }
                y[c] = (x * high + self.tilt[c] * (low - high)) * volume;
            }
            let y = self.limiter.tick(y);
            o[0] += y[0] * gate;
            o[1] += y[1] * gate;
        }
    }
}
