use super::{Smooth, log_scale};
use crate::Frame;

const LINES: usize = 8;
/// Loop lengths in milliseconds at the middle size; mutually prime in samples at common rates.
const LENGTHS_MS: [f32; LINES] = [29.7, 37.1, 41.1, 43.7, 47.9, 53.3, 59.1, 61.7];
const SMALLEST: f32 = 0.35;
const LARGEST: f32 = 1.6;
const DIFFUSE_MS: [f32; 4] = [4.7, 3.6, 12.7, 9.3];

/// Decay time to -60 dB, in seconds, of a size value.
pub fn reverb_seconds(size: f32) -> f32 {
    log_scale(size, 0.4, 7.0)
}

/// The most a loop's length moves toward a new size each sample, in samples: a size change
/// glides, bending the tail's pitch by at most this fraction.
const GLIDE: f32 = 0.03;

struct Line {
    buf: Vec<f32>,
    pos: usize,
    len: f32,
    target: f32,
    gain: f32,
    damp: f32,
}

impl Line {
    fn new(max: usize) -> Self {
        Line { buf: vec![0.0; max], pos: 0, len: -1.0, target: 1.0, gain: 0.0, damp: 0.0 }
    }

    #[inline]
    fn out(&self) -> f32 {
        let n = self.buf.len();
        let back = self.len.floor();
        let frac = self.len - back;
        let i = (self.pos + n - back as usize) % n;
        let a = self.buf[i];
        let b = self.buf[(i + n - 1) % n];
        a + frac * (b - a)
    }

    #[inline]
    fn push(&mut self, x: f32) {
        self.pos = (self.pos + 1) % self.buf.len();
        self.buf[self.pos] = x;
        self.len += (self.target - self.len).clamp(-GLIDE, GLIDE);
    }
}

struct Allpass {
    buf: Vec<f32>,
    pos: usize,
}

impl Allpass {
    fn new(len: usize) -> Self {
        Allpass { buf: vec![0.0; len.max(1)], pos: 0 }
    }

    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        const G: f32 = 0.6;
        let d = self.buf[self.pos];
        let v = x + G * d;
        self.buf[self.pos] = v;
        self.pos = (self.pos + 1) % self.buf.len();
        d - G * v
    }
}

/// A stereo reverb: eight delay loops mixed by a Householder matrix, each loop darkened by a
/// one-pole filter, after four diffusing all-passes. Values: tone, size, damping, mix.
pub struct Reverb {
    lines: Vec<Line>,
    diffuse: [Allpass; 4],
    lows: [f32; LINES],
    tone: [f32; 2],
    tone_coef: f32,
    mix: Smooth,
    mix_target: f32,
    rate: f32,
}

impl Reverb {
    pub fn new(rate: f32) -> Self {
        let max = (LENGTHS_MS[LINES - 1] * LARGEST * rate / 1000.0) as usize + 2;
        let ms = |m: f32| (m * rate / 1000.0) as usize;
        Reverb {
            lines: (0..LINES).map(|_| Line::new(max)).collect(),
            diffuse: DIFFUSE_MS.map(|m| Allpass::new(ms(m))),
            lows: [0.0; LINES],
            tone: [0.0; 2],
            tone_coef: 0.0,
            mix: Smooth::new(0.02, rate),
            mix_target: 0.0,
            rate,
        }
    }

    pub fn clear(&mut self) {
        for l in &mut self.lines {
            l.buf.fill(0.0);
        }
        for a in &mut self.diffuse {
            a.buf.fill(0.0);
        }
        self.lows = [0.0; LINES];
        self.tone = [0.0; 2];
        self.mix.value = 0.0;
        for l in &mut self.lines {
            l.len = -1.0;
        }
    }

    pub fn set(&mut self, p: [f32; 4]) {
        let tone_hz = log_scale(p[0], 1_200.0, 18_000.0).min(0.45 * self.rate);
        self.tone_coef = (-std::f32::consts::TAU * tone_hz / self.rate).exp();
        let scale = log_scale(p[1], SMALLEST, LARGEST);
        let rt = reverb_seconds(p[1]);
        let damp = p[2].clamp(0.0, 1.0) * 0.75;
        for (l, ms) in self.lines.iter_mut().zip(LENGTHS_MS) {
            l.target = (ms * scale * self.rate / 1000.0).clamp(1.0, (l.buf.len() - 3) as f32);
            if l.len < 0.0 {
                l.len = l.target;
            }
            l.gain = 10f32.powf(-3.0 * l.target / (rt * self.rate));
            l.damp = damp;
        }
        self.mix_target = p[3].clamp(0.0, 1.0);
    }

    /// Moves the mix to its target at once, for a reverb heard wet only.
    pub(super) fn settle_mix(&mut self) {
        self.mix.value = self.mix_target;
    }

    pub fn process(&mut self, buf: &mut [Frame]) {
        let scale = 2.0 / LINES as f32;
        for f in buf.iter_mut() {
            let [a, b, c, d] = &mut self.diffuse;
            let left = b.tick(a.tick(f[0]));
            let right = d.tick(c.tick(f[1]));
            let mut outs = [0.0f32; LINES];
            for (k, l) in self.lines.iter().enumerate() {
                let y = l.out();
                self.lows[k] = y + l.damp * (self.lows[k] - y);
                outs[k] = self.lows[k] * l.gain;
            }
            let sum: f32 = outs.iter().sum::<f32>() * scale;
            let (mut wl, mut wr) = (0.0, 0.0);
            for (k, l) in self.lines.iter_mut().enumerate() {
                let input = if k % 2 == 0 { left } else { right };
                l.push(outs[k] - sum + input);
                if k % 2 == 0 { wl += outs[k] } else { wr += outs[k] }
            }
            self.tone[0] = wl + self.tone_coef * (self.tone[0] - wl);
            self.tone[1] = wr + self.tone_coef * (self.tone[1] - wr);
            let mix = self.mix.next(self.mix_target);
            f[0] = f[0] * (1.0 - mix) + 0.3 * self.tone[0] * mix;
            f[1] = f[1] * (1.0 - mix) + 0.3 * self.tone[1] * mix;
        }
    }
}
