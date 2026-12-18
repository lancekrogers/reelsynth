#![allow(dead_code)]

use reel_dsp::Frame;
use reel_dsp::analysis::{db, tone};
use reel_dsp::fx::{Effects, FxKind};

pub const RATES: [f32; 2] = [44_100.0, 48_000.0];

/// Frames of silence an effect settles in before it is measured.
pub const SETTLE: usize = 51_200;

pub fn at(secs: f32, rate: f32) -> usize {
    (secs * rate).round() as usize
}

/// `input` through `kind` once it is fully faded in, `chunk` frames at a time.
pub fn run_in(chunk: usize, kind: FxKind, rate: f32, p: [f32; 4], input: &[Frame]) -> Vec<Frame> {
    let mut fx = Effects::new(rate);
    for quiet in vec![[0.0; 2]; SETTLE].chunks_mut(chunk) {
        fx.process(Some(kind), p, 120.0, false, quiet);
    }
    let mut out = input.to_vec();
    for c in out.chunks_mut(chunk) {
        fx.process(Some(kind), p, 120.0, false, c);
    }
    out
}

pub fn run(kind: FxKind, rate: f32, p: [f32; 4], input: &[Frame]) -> Vec<f32> {
    run_in(256, kind, rate, p, input).iter().map(|f| f[0]).collect()
}

pub fn sine(hz: f32, peak: f32, secs: f32, rate: f32) -> Vec<Frame> {
    (0..at(secs, rate))
        .map(|i| peak * (std::f64::consts::TAU * hz as f64 * i as f64 / rate as f64).sin() as f32)
        .map(|x| [x, x])
        .collect()
}

pub fn impulse(secs: f32, rate: f32) -> Vec<Frame> {
    let mut x = vec![[0.0; 2]; at(secs, rate)];
    x[0] = [1.0, 1.0];
    x
}

/// Noise for `on` seconds, then silence up to `secs`.
pub fn noise(on: f32, secs: f32, rate: f32) -> Vec<Frame> {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    (0..at(secs, rate))
        .map(|i| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let x = if i < at(on, rate) { (seed >> 40) as f32 / (1u64 << 23) as f32 - 1.0 } else { 0.0 };
            [0.5 * x, 0.5 * x]
        })
        .collect()
}

/// The steady gain in dB at `hz` for a sine of `level`.
pub fn gain(kind: FxKind, rate: f32, p: [f32; 4], hz: f32, level: f32) -> f64 {
    let out = run(kind, rate, p, &sine(hz, level, 1.5, rate));
    db(tone(&out[at(0.5, rate)..], hz as f64, rate as f64) / level as f64)
}

/// The value that a mapping growing with it puts at `want`.
pub fn value_of(map: impl Fn(f32) -> f32, want: f32) -> f32 {
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if map(mid) < want { lo = mid } else { hi = mid }
    }
    0.5 * (lo + hi)
}
