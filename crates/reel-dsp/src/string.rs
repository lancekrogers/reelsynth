use crate::{Params, note_hz};

const DETUNE_CENTS: f32 = 20.0;
const EXC_GAIN: f32 = 0.6;

/// A tuned feedback loop: a delay line of fixed capacity read `len` samples behind the write
/// position, so its length can change while it rings.
struct Loop {
    buf: Vec<f32>,
    len: usize,
    w: usize,
    r: usize,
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

/// Delay-line length a loop needs at most: one period of the lowest MIDI note.
pub fn max_loop_len(sr: f32) -> usize {
    (sr as f64 / note_hz(0.0) as f64).ceil() as usize + 2
}

impl Loop {
    fn with_capacity(cap: usize) -> Self {
        Loop {
            buf: vec![0.0; cap],
            len: 1,
            w: 0,
            r: cap - 1,
            prev: 0.0,
            lp: 0.0,
            b: 0.0,
            ap_a: 0.0,
            ap_x1: 0.0,
            ap_y1: 0.0,
            gain: 0.0,
        }
    }

    /// Silences the loop.
    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.w = 0;
        self.prev = 0.0;
        self.lp = 0.0;
        self.ap_x1 = 0.0;
        self.ap_y1 = 0.0;
    }

    /// Tunes the loop to `freq`, keeping what rings in it. Never grows the buffer.
    fn tune(&mut self, freq: f64, tension: f32, sr: f64) {
        let period = sr / freq;
        let w = std::f64::consts::TAU * freq / sr;
        let b = 0.05 + 0.75 * (1.0 - tension.clamp(0.0, 1.0) as f64);
        let rem = period - 0.5 - onepole_delay(b, w);
        let cap = self.buf.len();
        let n = ((rem - 0.5).floor().max(1.0) as usize).min(cap);
        let ap_a = allpass_for(rem - n as f64, w);
        let t60 = 0.4 + 5.6 * (tension.clamp(0.0, 1.0) as f64).powf(1.5);
        let gain = 10f64.powf(-3.0 * period / (sr * t60));
        self.len = n;
        self.r = (self.w + cap - n) % cap;
        self.b = b as f32;
        self.ap_a = ap_a as f32;
        self.gain = gain as f32;
    }

    fn tick(&mut self, exc: f32) -> f32 {
        let d = self.buf[self.r];
        let avg = 0.5 * (d + self.prev);
        self.prev = d;
        self.lp = (1.0 - self.b) * avg + self.b * self.lp;
        let x = self.gain * self.lp;
        let y = self.ap_a * x + self.ap_x1 - self.ap_a * self.ap_y1;
        self.ap_x1 = x;
        self.ap_y1 = y;
        let v = exc + y;
        self.buf[self.w] = v;
        let cap = self.buf.len();
        self.w = if self.w + 1 == cap { 0 } else { self.w + 1 };
        self.r = if self.r + 1 == cap { 0 } else { self.r + 1 };
        v
    }
}

pub struct StringVoice {
    loops: [Loop; 2],
    active: usize,
    tension: f32,
    detune: f32,
    sr: f64,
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
    /// A silent voice whose delay lines are sized for the lowest note at rate `sr`.
    pub fn with_capacity(sr: f32) -> Self {
        let cap = max_loop_len(sr);
        StringVoice {
            loops: [Loop::with_capacity(cap), Loop::with_capacity(cap)],
            active: 0,
            tension: 0.0,
            detune: 0.0,
            sr: sr as f64,
            rng: 0,
            exc_level: 0.0,
            exc_coef: 0.0,
            exc_hold: 0,
            exc_type: 0,
            dark: 0.0,
            sine_phase: 0.0,
            sine_inc: 0.0,
            norm: 0.0,
        }
    }

    /// Plucks `note`, reusing the delay lines.
    pub fn start(&mut self, note: u8, p: &Params, sr: f32, seed: u64) {
        let f0 = note_hz(note as f32) as f64;
        self.tension = p[0];
        self.detune = p[2].clamp(0.0, 1.0) * DETUNE_CENTS;
        self.sr = sr as f64;
        for l in self.loops.iter_mut() {
            l.clear();
        }
        self.active = if self.detune > 0.05 { 2 } else { 1 };
        self.retune(f0);
        self.excite(f0, p, seed);
    }

    /// Changes the pitch of the ringing string to `f0`.
    pub fn retune(&mut self, f0: f64) {
        let (t, sr) = (self.tension, self.sr);
        self.loops[0].tune(f0, t, sr);
        if self.active == 2 {
            self.loops[1].tune(f0 * 2f64.powf(self.detune as f64 / 1200.0), t, sr);
        }
    }

    /// Plucks the string again at `f0` without silencing what still rings.
    pub fn retrigger(&mut self, f0: f64, p: &Params, seed: u64) {
        self.retune(f0);
        self.excite(f0, p, seed);
    }

    /// Starts a tonal excitation `cycles` periods later in its waveform.
    pub fn offset(&mut self, cycles: f64) {
        self.sine_phase = (self.sine_phase + cycles as f32).fract();
    }

    fn excite(&mut self, f0: f64, p: &Params, seed: u64) {
        let sr = self.sr as f32;
        let tau = 0.0005 + 0.08 * p[1].clamp(0.0, 1.0).powi(2);
        let exc_type = (p[3].clamp(0.0, 1.0) * 3.999) as usize;
        let cycles = tau * f0 as f32;
        let norm = match exc_type {
            2 | 3 => 1.0 / (1.0 + 0.5 * cycles),
            _ => 2.0 / (1.0 + cycles).sqrt(),
        } / self.active as f32;
        let period = (sr as f64 / f0).round().max(2.0) as usize;
        self.rng = 0x9E37_79B9_7F4A_7C15 ^ seed.wrapping_mul(0x2545_F491_4F6C_DD1D);
        self.exc_level = 1.0;
        self.exc_coef = (-1.0 / (tau * sr)).exp();
        self.exc_hold = period;
        self.exc_type = exc_type;
        self.dark = 0.0;
        self.sine_phase = 0.0;
        self.sine_inc = f0 as f32 / sr;
        self.norm = norm;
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
        for l in self.loops[..self.active].iter_mut() {
            out += l.tick(exc);
        }
        out
    }
}
