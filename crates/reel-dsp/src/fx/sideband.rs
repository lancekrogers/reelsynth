use super::drive::knee;
use super::parts::{Cut, Glide, Ring, Svf};
use super::{Smooth, delay_seconds};
use crate::Frame;

const MAX_SHIFT: f32 = 2_000.0;
const MAX_FEEDBACK: f32 = 0.95;
const LONGEST: f32 = 1.5;
/// How loud the first repeat is against the dry sound.
const ECHO: f32 = 0.8;
/// The high cut inside the loop, so repeats that climb fade out below the top of the range.
const LOOP_CUT_HZ: f32 = 12_000.0;

/// How far each repeat moves, in Hz, from a frequency value: 0 to 2 kHz, finest near zero.
pub fn shift_hz(x: f32) -> f32 {
    MAX_SHIFT * x.clamp(0.0, 1.0).powi(3)
}

/// Which way repeats move: -1 all down, 0 both ways at once, 1 all up.
pub fn sideband_balance(x: f32) -> f32 {
    2.0 * x.clamp(0.0, 1.0) - 1.0
}

/// How much of each repeat makes the next.
pub fn sideband_feedback(x: f32) -> f32 {
    MAX_FEEDBACK * x.clamp(0.0, 1.0)
}

/// Two chains of all-pass stages whose outputs are a quarter turn apart from 20 Hz to nearly
/// half the rate (Olli Niemitalo's published coefficients).
const CHAINS: [[f32; 4]; 2] =
    [[0.692_387_8, 0.936_065_4, 0.988_229_5, 0.998_748_8], [0.402_192_1, 0.856_171_1, 0.972_291, 0.995_288_5]];

#[derive(Clone, Copy, Default)]
struct Stage {
    x: [f32; 2],
    y: [f32; 2],
}

impl Stage {
    #[inline]
    fn tick(&mut self, a: f32, x: f32) -> f32 {
        let y = a * a * (x + self.y[1]) - self.x[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

#[derive(Default)]
struct QuarterTurn {
    stages: [[Stage; 4]; 2],
    late: f32,
}

impl QuarterTurn {
    /// `x` and itself a quarter turn behind.
    #[inline]
    fn tick(&mut self, x: f32) -> (f32, f32) {
        let mut out = [x; 2];
        for ((y, stages), coefs) in out.iter_mut().zip(&mut self.stages).zip(&CHAINS) {
            for (s, a) in stages.iter_mut().zip(coefs) {
                *y = s.tick(*a, *y);
            }
        }
        let a = std::mem::replace(&mut self.late, out[0]);
        (a, out[1])
    }
}

struct Side {
    line: Ring,
    turn: QuarterTurn,
    cut: Svf,
}

/// A delay with a frequency shifter in its loop: every repeat is moved by the same number of Hz
/// again. Values: frequency (the shift), delay, feedback, sideband (down, both ways, or up).
pub struct SidebandDelay {
    rate: f32,
    sides: [Side; 2],
    cut: Cut,
    time: Glide,
    feedback: Glide,
    balance: Glide,
    /// Fades the input in after a clear, so the first repeat does not start mid-wave.
    opening: Smooth,
    step: f32,
    phase: f64,
    fresh: bool,
}

impl SidebandDelay {
    pub fn new(rate: f32) -> Self {
        let side = || Side {
            line: Ring::new((LONGEST * rate) as usize + 4),
            turn: QuarterTurn::default(),
            cut: Svf::default(),
        };
        SidebandDelay {
            rate,
            sides: [side(), side()],
            cut: Cut::new(LOOP_CUT_HZ, std::f32::consts::FRAC_1_SQRT_2, rate),
            time: Glide::new(0.05, rate),
            feedback: Glide::new(0.02, rate),
            balance: Glide::new(0.02, rate),
            opening: Smooth::new(0.005, rate),
            step: 0.0,
            phase: 0.0,
            fresh: true,
        }
    }

    pub fn clear(&mut self) {
        for s in &mut self.sides {
            s.line.clear();
            s.turn = QuarterTurn::default();
            s.cut = Svf::default();
        }
        self.phase = 0.0;
        self.opening.value = 0.0;
        self.fresh = true;
    }

    pub fn set(&mut self, p: [f32; 4]) {
        let fresh = std::mem::take(&mut self.fresh);
        self.step = shift_hz(p[0]) / self.rate;
        self.time.aim(delay_seconds(p[1], None).0 * self.rate, fresh);
        self.feedback.aim(sideband_feedback(p[2]), fresh);
        self.balance.aim(sideband_balance(p[3]), fresh);
    }

    pub fn process(&mut self, buf: &mut [Frame]) {
        for f in buf.iter_mut() {
            self.phase = (self.phase + self.step as f64).fract();
            let (sin, cos) = (self.phase as f32 * std::f32::consts::TAU).sin_cos();
            let time = self.time.next();
            let feedback = self.feedback.next();
            let sin = self.balance.next() * sin;
            let opening = self.opening.next(1.0);
            for (x, s) in f.iter_mut().zip(&mut self.sides) {
                let echo = s.line.read(time);
                let (a, b) = s.turn.tick(s.cut.low(&self.cut, opening * *x + feedback * echo));
                s.line.write(a * cos + b * sin);
                *x = knee(*x + ECHO * echo);
            }
        }
    }
}
