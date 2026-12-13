use crate::{Params, note_hz};

const DETUNE_CENTS: f32 = 20.0;
const EXC_GAIN: f32 = 0.6;

struct Loop {
    buf: Vec<f32>,
    idx: usize,
    prev: f32,
    lp: f32,
    b: f32,
    ap_a: f32,
    ap_x1: f32,
    ap_y1: f32,
    gain: f32,
}

fn onepole_delay(b: f64, w: f64) -> f64 {
    (b * w.sin()).atan2(1.0 - b * w.cos()) / w
}

fn allpass_delay(a: f64, w: f64) -> f64 {
    let (c, s) = (w.cos(), w.sin());
    let (nr, ni) = (a + c, -s);
    let (dr, di) = (1.0 + a * c, -a * s);
    let re = nr * dr + ni * di;
    let im = ni * dr - nr * di;
    -im.atan2(re) / w
}

fn allpass_for(delay: f64, w: f64) -> f64 {
    let (mut lo, mut hi) = (-0.95, 0.999);
    for _ in 0..50 {
        let mid = 0.5 * (lo + hi);
        if allpass_delay(mid, w) > delay {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

impl Loop {
    fn new(freq: f64, tension: f32, sr: f64) -> Self {
        let period = sr / freq;
        let w = std::f64::consts::TAU * freq / sr;
        let b = 0.05 + 0.75 * (1.0 - tension.clamp(0.0, 1.0) as f64);
        let rem = period - 0.5 - onepole_delay(b, w);
        let n = (rem - 0.5).floor().max(1.0);
        let ap_a = allpass_for(rem - n, w);
        let t60 = 0.4 + 5.6 * (tension.clamp(0.0, 1.0) as f64).powf(1.5);
        let gain = 10f64.powf(-3.0 * period / (sr * t60));
        Loop {
            buf: vec![0.0; n as usize],
            idx: 0,
            prev: 0.0,
            lp: 0.0,
            b: b as f32,
            ap_a: ap_a as f32,
            ap_x1: 0.0,
            ap_y1: 0.0,
            gain: gain as f32,
        }
    }

    fn tick(&mut self, exc: f32) -> f32 {
        let d = self.buf[self.idx];
        let avg = 0.5 * (d + self.prev);
        self.prev = d;
        self.lp = (1.0 - self.b) * avg + self.b * self.lp;
        let x = self.gain * self.lp;
        let y = self.ap_a * x + self.ap_x1 - self.ap_a * self.ap_y1;
        self.ap_x1 = x;
        self.ap_y1 = y;
        let v = exc + y;
        self.buf[self.idx] = v;
        self.idx = (self.idx + 1) % self.buf.len();
        v
    }
}

pub struct StringVoice {
    loops: Vec<Loop>,
    rng: u64,
    exc_level: f32,
    exc_coef: f32,
    exc_hold: usize,
    exc_type: usize,
    dark: f32,
    sine_phase: f32,
    sine_inc: f32,
    norm: f32,
}

impl StringVoice {
    pub fn new(note: u8, p: &Params, sr: f32, seed: u64) -> Self {
        let f0 = note_hz(note as f32) as f64;
        let tension = p[0];
        let tau = 0.0005 + 0.08 * p[1].clamp(0.0, 1.0).powi(2);
        let detune = p[2].clamp(0.0, 1.0) * DETUNE_CENTS;
        let exc_type = (p[3].clamp(0.0, 1.0) * 3.999) as usize;
        let mut loops = vec![Loop::new(f0, tension, sr as f64)];
        if detune > 0.05 {
            loops.push(Loop::new(f0 * 2f64.powf(detune as f64 / 1200.0), tension, sr as f64));
        }
        let cycles = tau * f0 as f32;
        let norm = match exc_type {
            2 | 3 => 1.0 / (1.0 + 0.5 * cycles),
            _ => 2.0 / (1.0 + cycles).sqrt(),
        } / loops.len() as f32;
        let period = (sr as f64 / f0).round().max(2.0) as usize;
        StringVoice {
            loops,
            rng: 0x9E37_79B9_7F4A_7C15 ^ seed.wrapping_mul(0x2545_F491_4F6C_DD1D),
            exc_level: 1.0,
            exc_coef: (-1.0 / (tau * sr)).exp(),
            exc_hold: period,
            exc_type,
            dark: 0.0,
            sine_phase: 0.0,
            sine_inc: f0 as f32 / sr,
            norm,
        }
    }

    fn noise(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    }

    pub fn tick(&mut self, _p: &Params) -> f32 {
        let exc = if self.exc_level > 1e-4 {
            let raw = match self.exc_type {
                0 => self.noise(),
                1 => {
                    let n = self.noise();
                    self.dark += 0.2 * (n - self.dark);
                    2.5 * self.dark
                }
                2 => {
                    self.sine_phase = (self.sine_phase + self.sine_inc).fract();
                    2.0 * self.sine_phase - 1.0
                }
                _ => {
                    self.sine_phase = (self.sine_phase + self.sine_inc).fract();
                    (self.sine_phase * std::f32::consts::TAU).sin()
                }
            };
            let e = raw * self.exc_level * self.norm * EXC_GAIN;
            if self.exc_hold > 0 {
                self.exc_hold -= 1;
            } else {
                self.exc_level *= self.exc_coef;
            }
            e
        } else {
            0.0
        };
        let mut out = 0.0;
        for l in self.loops.iter_mut() {
            out += l.tick(exc);
        }
        out
    }
}
