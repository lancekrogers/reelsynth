use std::f64::consts::PI;

/// Amplitude of a sinusoid at `freq` in `x`, Hann-windowed (a unit sine reads ~1.0).
pub fn tone(x: &[f32], freq: f64, sr: f64) -> f64 {
    let n = x.len();
    if n < 2 {
        return 0.0;
    }
    let w = 2.0 * PI * freq / sr;
    let (mut re, mut im, mut wsum) = (0.0, 0.0, 0.0);
    for (i, &v) in x.iter().enumerate() {
        let h = 0.5 - 0.5 * (2.0 * PI * i as f64 / (n - 1) as f64).cos();
        let a = w * i as f64;
        re += h * v as f64 * a.cos();
        im -= h * v as f64 * a.sin();
        wsum += h;
    }
    2.0 * (re * re + im * im).sqrt() / wsum
}

/// Frequency of the strongest component in [lo, hi].
pub fn peak_freq(x: &[f32], lo: f64, hi: f64, sr: f64) -> f64 {
    let steps = 200;
    let mut best = (lo, 0.0);
    for i in 0..=steps {
        let f = lo + (hi - lo) * i as f64 / steps as f64;
        let m = tone(x, f, sr);
        if m > best.1 {
            best = (f, m);
        }
    }
    let step = (hi - lo) / steps as f64;
    let (mut a, mut b) = ((best.0 - step).max(lo), (best.0 + step).min(hi));
    for _ in 0..60 {
        let m1 = a + (b - a) / 3.0;
        let m2 = b - (b - a) / 3.0;
        if tone(x, m1, sr) < tone(x, m2, sr) {
            a = m1;
        } else {
            b = m2;
        }
    }
    0.5 * (a + b)
}

pub fn cents(f: f64, reference: f64) -> f64 {
    1200.0 * (f / reference).log2()
}

/// Amplitude-weighted mean harmonic number over the first `n` harmonics of `f0`.
pub fn harmonic_centroid(x: &[f32], f0: f64, n: usize, sr: f64) -> f64 {
    let (mut num, mut den) = (0.0, 0.0);
    for k in 1..=n {
        let f = f0 * k as f64;
        if f >= sr / 2.0 {
            break;
        }
        let m = tone(x, f, sr);
        num += k as f64 * m;
        den += m;
    }
    if den == 0.0 { 0.0 } else { num / den }
}

pub fn rms(x: &[f32]) -> f64 {
    if x.is_empty() {
        return 0.0;
    }
    (x.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
}

pub fn db(v: f64) -> f64 {
    20.0 * v.max(1e-12).log10()
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, &v| m.max(v.abs()))
}

pub fn max_step(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()))
}

/// Time in seconds after `from` at which the short-term RMS first falls `drop_db` below its level at `from`.
pub fn decay_time(x: &[f32], from: usize, drop_db: f64, sr: f64) -> Option<f64> {
    let win = (0.02 * sr) as usize;
    let level = |i: usize| rms(&x[i..(i + win).min(x.len())]);
    let start = level(from);
    let mut i = from;
    while i + win < x.len() {
        if db(level(i)) < db(start) - drop_db {
            return Some((i - from) as f64 / sr);
        }
        i += win / 2;
    }
    None
}

/// Windowed-sinc low-pass FIR, odd length, cutoff as a fraction of the sample rate.
pub fn lowpass_fir(cutoff: f64, taps: usize) -> Vec<f64> {
    let m = (taps - 1) as f64;
    let h: Vec<f64> = (0..taps)
        .map(|i| {
            let x = i as f64 - m / 2.0;
            let s = if x == 0.0 { 2.0 * cutoff } else { (2.0 * PI * cutoff * x).sin() / (PI * x) };
            let w = 0.42 - 0.5 * (2.0 * PI * i as f64 / m).cos() + 0.08 * (4.0 * PI * i as f64 / m).cos();
            s * w
        })
        .collect();
    let sum: f64 = h.iter().sum();
    h.into_iter().map(|v| v / sum).collect()
}

/// Filters and keeps every `step`-th sample, compensating the filter delay.
pub fn filter_decimate(x: &[f32], h: &[f64], step: usize) -> Vec<f32> {
    let delay = (h.len() - 1) / 2;
    (0..x.len() / step)
        .map(|o| {
            let c = o * step + delay;
            let mut acc = 0.0;
            for (j, &hv) in h.iter().enumerate() {
                if c >= j && c - j < x.len() {
                    acc += hv * x[c - j] as f64;
                }
            }
            acc as f32
        })
        .collect()
}

/// Ratio in dB of the difference between `x` and `reference` to `reference`.
pub fn error_db(x: &[f32], reference: &[f32]) -> f64 {
    let n = x.len().min(reference.len());
    let diff: Vec<f32> = (0..n).map(|i| x[i] - reference[i]).collect();
    db(rms(&diff) / rms(&reference[..n]).max(1e-12))
}
