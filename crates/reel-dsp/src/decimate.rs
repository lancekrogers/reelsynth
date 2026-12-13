use std::f64::consts::PI;

/// Passband edge and stopband start as fractions of the output rate (20 kHz and 24.1 kHz at 44.1 kHz).
const PASS_EDGE: f64 = 20_000.0 / 44_100.0;
const STOP_EDGE: f64 = 24_100.0 / 44_100.0;
const ATTENUATION_DB: f64 = 90.0;

/// Linear-phase low-pass FIR that turns `factor` input samples into one output sample.
/// Its delay is a whole number of output samples.
pub struct Decimator {
    factor: usize,
    taps: Vec<f32>,
    hist: Vec<f32>,
    pos: usize,
}

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..60 {
        term *= (x / (2.0 * k as f64)).powi(2);
        sum += term;
        if term < 1e-17 * sum {
            break;
        }
    }
    sum
}

fn design(factor: usize) -> Vec<f32> {
    let width = (STOP_EDGE - PASS_EDGE) / factor as f64;
    let cutoff = 0.5 * (PASS_EDGE + STOP_EDGE) / factor as f64;
    let beta = 0.1102 * (ATTENUATION_DB - 8.7);
    let min_len = ((ATTENUATION_DB - 7.95) / (2.285 * 2.0 * PI * width)).ceil() as usize;
    let half = min_len.div_ceil(2 * factor) * factor;
    let n = 2 * half + 1;
    let mut taps: Vec<f64> = (0..n)
        .map(|i| {
            let x = i as f64 - half as f64;
            let s = if x == 0.0 { 2.0 * cutoff } else { (2.0 * PI * cutoff * x).sin() / (PI * x) };
            let r = x / half as f64;
            s * bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / bessel_i0(beta)
        })
        .collect();
    let sum: f64 = taps.iter().sum();
    taps.iter_mut().for_each(|t| *t /= sum);
    taps.into_iter().map(|t| t as f32).collect()
}

impl Decimator {
    pub fn new(factor: usize) -> Self {
        let factor = factor.max(1);
        let taps = if factor == 1 { vec![1.0] } else { design(factor) };
        let hist = vec![0.0; 2 * taps.len()];
        Decimator { factor, taps, hist, pos: 0 }
    }

    pub fn factor(&self) -> usize {
        self.factor
    }

    /// Delay in output samples.
    pub fn latency(&self) -> usize {
        (self.taps.len() - 1) / 2 / self.factor
    }

    pub fn taps(&self) -> &[f32] {
        &self.taps
    }

    fn push(&mut self, x: f32) {
        let n = self.taps.len();
        self.hist[self.pos] = x;
        self.hist[self.pos + n] = x;
        self.pos = (self.pos + 1) % n;
    }

    fn output(&self) -> f32 {
        let n = self.taps.len();
        let window = &self.hist[self.pos..self.pos + n];
        self.taps.iter().zip(window).map(|(t, x)| t * x).sum()
    }

    /// `input.len()` must be `out.len() * factor`.
    pub fn process(&mut self, input: &[f32], out: &mut [f32]) {
        debug_assert_eq!(input.len(), out.len() * self.factor);
        if self.factor == 1 {
            out.copy_from_slice(input);
            return;
        }
        for (o, chunk) in out.iter_mut().zip(input.chunks_exact(self.factor)) {
            self.push(chunk[0]);
            *o = self.output();
            for &x in &chunk[1..] {
                self.push(x);
            }
        }
    }
}
