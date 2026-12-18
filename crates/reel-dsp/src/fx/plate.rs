use super::drive::knee;
use super::parts::{Glide, Ring};
use super::{Smooth, log_scale};
use crate::Frame;

/// The time a wave takes to cross the smallest and the largest size, in seconds.
const SMALLEST: f32 = 0.001;
const LARGEST: f32 = 0.1;
const MAX_FEEDBACK: f32 = 0.95;
/// The right side is this much longer each way, so the two sides ring apart.
const SPREAD: f32 = 1.07;
const LOOP_CUT_HZ: f32 = 9_000.0;

/// The seconds a wave takes to cross the plate one way, from a size value: 1 to 100 ms.
pub fn plate_seconds(size: f32) -> f32 {
    log_scale(size, SMALLEST, LARGEST)
}

/// How much of every crossing is fed back, from a feedback value.
pub fn plate_feedback(z: f32) -> f32 {
    MAX_FEEDBACK * z.clamp(0.0, 1.0)
}

/// A rectangular plate: waves cross it along x and along y, and the third dimension feeds each
/// crossing back into both, so echoes fall on every sum of the two sizes. Values: x size, y
/// size, z feedback, mix.
pub struct Plate {
    rate: f32,
    lines: [Ring; 4],
    cut: [f32; 4],
    cut_coef: f32,
    size: [Glide; 2],
    feedback: Glide,
    level: Glide,
    /// Fades the input in after a clear, so the first echo does not start mid-wave.
    opening: Smooth,
    mix: Smooth,
    mix_target: f32,
    /// Set on clear: the next values are taken at once instead of glided to.
    fresh: bool,
}

impl Plate {
    pub fn new(rate: f32) -> Self {
        let len = (LARGEST * SPREAD * rate) as usize + 4;
        Plate {
            rate,
            lines: [(); 4].map(|_| Ring::new(len)),
            cut: [0.0; 4],
            cut_coef: (-std::f32::consts::TAU * LOOP_CUT_HZ / rate).exp(),
            size: [(); 2].map(|_| Glide::new(0.05, rate)),
            feedback: Glide::new(0.05, rate),
            level: Glide::new(0.05, rate),
            opening: Smooth::new(0.005, rate),
            mix: Smooth::new(0.02, rate),
            mix_target: 0.0,
            fresh: true,
        }
    }

    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Ring::clear);
        self.cut = [0.0; 4];
        self.opening.value = 0.0;
        self.mix.value = 0.0;
        self.fresh = true;
    }

    pub fn set(&mut self, p: [f32; 4]) {
        let fresh = std::mem::take(&mut self.fresh);
        for (glide, size) in self.size.iter_mut().zip(p) {
            glide.aim(plate_seconds(size) * self.rate, fresh);
        }
        let feedback = plate_feedback(p[2]);
        self.feedback.aim(feedback, fresh);
        self.level.aim((1.0 - feedback * feedback).sqrt(), fresh);
        self.mix_target = p[3].clamp(0.0, 1.0);
    }

    pub fn process(&mut self, buf: &mut [Frame]) {
        for f in buf.iter_mut() {
            let [x, y] = [self.size[0].next(), self.size[1].next()];
            let back: [f32; 4] = {
                let delays = [x, x * SPREAD, y, y * SPREAD];
                std::array::from_fn(|i| {
                    let d = self.lines[i].read(delays[i]);
                    self.cut[i] = d + self.cut_coef * (self.cut[i] - d);
                    self.cut[i]
                })
            };
            let g = 0.5 * self.feedback.next();
            let [a, b, c, d] = back;
            let turned = [a + b + c + d, a - b + c - d, a + b - c - d, a - b - c + d];
            let opening = self.opening.next(1.0);
            for (i, line) in self.lines.iter_mut().enumerate() {
                line.write(opening * f[i % 2] + g * turned[i]);
            }
            let level = self.level.next();
            let mix = self.mix.next(self.mix_target);
            for (side, dry) in f.iter_mut().enumerate() {
                let wet = knee(0.7 * level * (back[side] + back[side + 2]));
                *dry = *dry * (1.0 - mix) + wet * mix;
            }
        }
    }
}
