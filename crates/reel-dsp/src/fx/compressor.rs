use super::{db, knee, log_scale};
use crate::Frame;

/// The squeeze per decibel over the threshold, and the width of the soft knee.
const RATIO: f32 = 6.0;
const KNEE_DB: f32 = 6.0;
/// The most power pushes the band into the threshold, and how much of that comes back after.
const MAX_POWER_DB: f32 = 36.0;
const MAKEUP: f32 = 0.4;
/// The detector holds a peak for one to two of these, so a low note does not ripple the gain.
const HOLD: f32 = 0.012;

/// The split in Hz of a frequency value: 50 Hz to 10 kHz.
pub fn split_hz(x: f32) -> f32 {
    log_scale(x, 50.0, 10_000.0)
}

/// How long the squeeze takes to close on a hit, in seconds, from a punch value: 0.1 to 60 ms.
pub fn attack_seconds(x: f32) -> f32 {
    log_scale(x, 0.0001, 0.06)
}

/// How long the squeeze takes to let go, in seconds, from a rounds value: 1.5 s down to 30 ms.
pub fn release_seconds(x: f32) -> f32 {
    log_scale(x, 1.5, 0.03)
}

/// How far a power value pushes the band into the threshold, in dB.
pub fn power_db(x: f32) -> f32 {
    MAX_POWER_DB * x.clamp(0.0, 1.0)
}

/// Decibels of reduction for a band peaking at `level_db` with `power_db` of push.
pub fn reduction_db(level_db: f32, power_db: f32) -> f32 {
    let over = level_db + power_db;
    let slope = 1.0 - 1.0 / RATIO;
    if over <= -KNEE_DB / 2.0 {
        0.0
    } else if over >= KNEE_DB / 2.0 {
        slope * over
    } else {
        slope * (over + KNEE_DB / 2.0).powi(2) / (2.0 * KNEE_DB)
    }
}

/// The low band's steady gain in dB when it peaks at `level_db`: the squeeze, and the part of
/// the power given back.
pub fn steady_gain_db(level_db: f32, power_db: f32) -> f32 {
    MAKEUP * power_db - reduction_db(level_db, power_db)
}

/// A compressor on the band below a split, the band above passing untouched. Values: frequency
/// (the split), punch (attack), rounds (release), power (push into the threshold, part of it
/// given back).
pub struct Compressor {
    rate: f32,
    low: [[f32; 2]; 2],
    a: [f32; 3],
    hold_len: usize,
    held: f32,
    current: f32,
    count: usize,
    reduction: f32,
    attack: f32,
    release: f32,
    power: f32,
    makeup: f32,
}

impl Compressor {
    pub fn new(rate: f32) -> Self {
        let mut c = Compressor {
            rate,
            low: [[0.0; 2]; 2],
            a: [0.0; 3],
            hold_len: (HOLD * rate).max(1.0) as usize,
            held: 0.0,
            current: 0.0,
            count: 0,
            reduction: 0.0,
            attack: 0.0,
            release: 0.0,
            power: 0.0,
            makeup: 1.0,
        };
        c.set([0.3, 0.5, 0.5, 0.0]);
        c
    }

    pub fn clear(&mut self) {
        self.low = [[0.0; 2]; 2];
        self.held = 0.0;
        self.current = 0.0;
        self.count = 0;
        self.reduction = 0.0;
    }

    pub fn set(&mut self, p: [f32; 4]) {
        let g = (std::f32::consts::PI * split_hz(p[0]).min(0.45 * self.rate) / self.rate).tan();
        let k = std::f32::consts::SQRT_2;
        let a1 = 1.0 / (1.0 + g * (g + k));
        self.a = [a1, g * a1, g * g * a1];
        self.attack = (-1.0 / (attack_seconds(p[1]) * self.rate)).exp();
        self.release = (-1.0 / (release_seconds(p[2]) * self.rate)).exp();
        self.power = power_db(p[3]);
        self.makeup = MAKEUP * self.power;
    }

    /// The reduction on the low band now, in dB.
    pub fn reduction(&self) -> f32 {
        self.reduction
    }

    pub fn process(&mut self, buf: &mut [Frame]) {
        let [a1, a2, a3] = self.a;
        for f in buf.iter_mut() {
            let mut low = [0.0; 2];
            for (c, x) in f.iter().enumerate() {
                let [ic1, ic2] = self.low[c];
                let v3 = *x - ic2;
                let v1 = a1 * ic1 + a2 * v3;
                let v2 = ic2 + a2 * ic1 + a3 * v3;
                self.low[c] = [2.0 * v1 - ic1, 2.0 * v2 - ic2];
                low[c] = v2;
            }
            let target = reduction_db(20.0 * self.peak(low[0].abs().max(low[1].abs())).max(1e-6).log10(), self.power);
            let coef = if target > self.reduction { self.attack } else { self.release };
            self.reduction = target + (self.reduction - target) * coef;
            let gain = db(self.makeup - self.reduction);
            for c in 0..2 {
                f[c] = knee(f[c] - low[c] + low[c] * gain);
            }
        }
    }

    /// The largest level over the last one to two hold lengths.
    fn peak(&mut self, level: f32) -> f32 {
        self.current = self.current.max(level);
        self.count += 1;
        let peak = self.current.max(self.held);
        if self.count >= self.hold_len {
            self.held = self.current;
            self.current = 0.0;
            self.count = 0;
        }
        peak
    }
}
