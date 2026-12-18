use super::drive::knee;
use super::log_scale;
use crate::Frame;
use std::f32::consts::{PI, TAU};

const STAGES: i32 = 6;
const MAX_FEEDBACK: f32 = 0.85;
const MAX_SWING: f32 = 2.0;
/// Frames between new frequencies; the stages glide from one to the next.
const STEP: usize = 8;

/// The middle notch's resting place in Hz: 100 Hz to 6 kHz.
pub fn phaser_hz(x: f32) -> f32 {
    log_scale(x, 100.0, 6_000.0)
}

/// Sweeps a second: 0.05 to 8 Hz.
pub fn phaser_speed(x: f32) -> f32 {
    log_scale(x, 0.05, 8.0)
}

/// How far the notches swing each way, in octaves.
pub fn phaser_octaves(depth: f32) -> f32 {
    MAX_SWING * depth.clamp(0.0, 1.0)
}

fn feedback(x: f32) -> f32 {
    MAX_FEEDBACK * x.clamp(0.0, 1.0)
}

/// The gain in dB at `hz` with the middle notch at `notch` Hz.
pub fn phaser_response_db(hz: f32, notch: f32, resonance: f32) -> f32 {
    let g = feedback(resonance);
    let turn = -2.0 * STAGES as f32 * (hz / notch).atan();
    let (s, c) = turn.sin_cos();
    let above = (1.0 + c).hypot(s);
    let below = (1.0 - g * c).hypot(g * s);
    20.0 * (0.5 * (1.0 - g).sqrt() * above / below).max(1e-6).log10()
}

/// Six all-pass stages added to the sound, which cut three notches that swing up and down. The
/// right side swings a quarter of a sweep later. Values: frequency, feedback, speed, depth.
pub struct Phaser {
    rate: f32,
    state: [[f32; STAGES as usize]; 2],
    base: f32,
    octaves: f32,
    feedback: f32,
    phase: f64,
    speed: f64,
    a: [f32; 2],
    a_step: [f32; 2],
    wait: usize,
    fresh: bool,
}

impl Phaser {
    pub fn new(rate: f32) -> Self {
        Phaser {
            rate,
            state: Default::default(),
            base: 1_000.0,
            octaves: 0.0,
            feedback: 0.0,
            phase: 0.0,
            speed: 0.0,
            a: [0.0; 2],
            a_step: [0.0; 2],
            wait: 0,
            fresh: true,
        }
    }

    pub fn clear(&mut self) {
        self.state = Default::default();
        self.phase = 0.0;
        self.wait = 0;
        self.fresh = true;
    }

    pub fn set(&mut self, p: [f32; 4]) {
        self.base = phaser_hz(p[0]);
        self.feedback = feedback(p[1]);
        self.speed = phaser_speed(p[2]) as f64 / self.rate as f64;
        self.octaves = phaser_octaves(p[3]);
    }

    pub fn process(&mut self, buf: &mut [Frame]) {
        let g = self.feedback;
        let level = (1.0 - g).sqrt();
        for f in buf.iter_mut() {
            if self.wait == 0 {
                self.aim();
            }
            self.wait -= 1;
            self.phase = (self.phase + self.speed).fract();
            for (c, x) in f.iter_mut().enumerate() {
                self.a[c] += self.a_step[c];
                let a = self.a[c];
                let state = &mut self.state[c];
                let rest = state.iter().fold(0.0, |y, s| a * y + s);
                let into = (*x + g * rest) / (1.0 - g * a.powi(STAGES));
                let mut y = into;
                for s in state.iter_mut() {
                    let next = a * y + *s;
                    *s = y - a * next;
                    y = next;
                }
                *x = knee(0.5 * level * (into + y));
            }
        }
    }

    fn aim(&mut self) {
        for c in 0..2 {
            let swing = (TAU * (self.phase as f32 - 0.25 * c as f32)).sin();
            let hz = (self.base * (self.octaves * swing).exp2()).min(0.45 * self.rate);
            let t = (PI * hz / self.rate).tan();
            let a = (t - 1.0) / (t + 1.0);
            if self.fresh {
                self.a[c] = a;
            }
            self.a_step[c] = (a - self.a[c]) / STEP as f32;
        }
        self.fresh = false;
        self.wait = STEP;
    }
}
