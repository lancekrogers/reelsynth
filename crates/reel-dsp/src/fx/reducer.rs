use super::drive::knee;
use super::parts::{Clock, Cut, FLAT, Range, Svf, compress, expand, quantise};
use super::{Smooth, log_scale};
use crate::Frame;

pub const MAX_BITS: usize = 16;
/// The converters, in the order the model value steps through them.
pub const REDUCER_MODELS: [&str; 4] = ["plain", "smooth", "curved", "wrapped"];
/// How far past full scale the wrapped converter is driven.
const WRAP_GAIN: f32 = 1.6;

fn state(x: f32, n: usize) -> usize {
    ((x.clamp(0.0, 1.0) * (n as f32 - 0.001)) as usize).min(n - 1)
}

/// Samples a second, from a rate value: 300 Hz up to the sound's own rate.
pub fn reducer_hz(x: f32, rate: f32) -> f32 {
    log_scale(x, 300.0, 48_000.0).min(rate)
}

/// Whole bits a sample keeps: 1 to 16.
pub fn reducer_bits(x: f32) -> usize {
    1 + state(x, MAX_BITS)
}

/// Which of `REDUCER_MODELS` a model value picks.
pub fn reducer_model(x: f32) -> usize {
    state(x, REDUCER_MODELS.len())
}

/// A sample from -1 to 1 as a converter of `bits` gives it back.
pub fn reducer_curve(x: f32, bits: usize, model: usize) -> f32 {
    let bits = bits as f32;
    match model {
        2 => expand(quantise(compress(x), bits)),
        3 => (quantise(x, bits) * WRAP_GAIN + 1.0).rem_euclid(2.0) - 1.0,
        _ => quantise(x, bits),
    }
}

#[derive(Default)]
struct Filters {
    into: [Svf; 2],
    out: [Svf; 2],
}

/// Holds each sample until the next tick of a slower clock and rounds it to a few bits. Values:
/// rate, bits, model (which converter), mix.
pub struct Reducer {
    rate: f32,
    clock: Clock,
    bits: usize,
    model: usize,
    cuts: [Cut; 2],
    filters: [Filters; 2],
    ranges: [Range; 2],
    held: Frame,
    mix: Smooth,
    mix_target: f32,
}

impl Reducer {
    pub fn new(rate: f32) -> Self {
        Reducer {
            rate,
            clock: Clock::new(),
            bits: MAX_BITS,
            model: 0,
            cuts: [Cut::default(); 2],
            filters: Default::default(),
            ranges: [Range::new(1.0, rate), Range::new(1.0, rate)],
            held: [0.0; 2],
            mix: Smooth::new(0.02, rate),
            mix_target: 0.0,
        }
    }

    pub fn clear(&mut self) {
        self.clock.restart();
        self.filters = Default::default();
        self.ranges.iter_mut().for_each(Range::clear);
        self.held = [0.0; 2];
        self.mix.value = 0.0;
    }

    pub fn set(&mut self, p: [f32; 4]) {
        let hz = reducer_hz(p[0], self.rate);
        self.clock.set(hz, self.rate);
        self.bits = reducer_bits(p[1]);
        self.model = reducer_model(p[2]);
        self.cuts = FLAT.map(|q| Cut::new(0.45 * hz, q, self.rate));
        self.mix_target = p[3].clamp(0.0, 1.0);
    }

    pub fn process(&mut self, buf: &mut [Frame]) {
        for f in buf.iter_mut() {
            let tick = self.clock.tick();
            let mix = self.mix.next(self.mix_target);
            for (c, x) in f.iter_mut().enumerate() {
                let Filters { into, out } = &mut self.filters[c];
                let smooth = into.iter_mut().zip(&self.cuts).fold(*x, |y, (s, cut)| s.low(cut, y));
                let y = if self.model == 1 { smooth } else { *x };
                let range = self.ranges[c].next(y.abs());
                if tick {
                    self.held[c] = reducer_curve(y / range, self.bits, self.model) * range;
                }
                let smooth = out.iter_mut().zip(&self.cuts).fold(self.held[c], |y, (s, cut)| s.low(cut, y));
                let wet = if self.model == 1 { smooth } else { self.held[c] };
                *x = *x * (1.0 - mix) + knee(wet) * mix;
            }
        }
    }
}
