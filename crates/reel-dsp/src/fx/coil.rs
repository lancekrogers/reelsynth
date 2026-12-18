use super::{Smooth, log_scale};
use crate::Frame;

/// The turning point of each all-pass stage: frequencies below it are held back longest.
const STAGE_HZ: f32 = 1_553.35;
const MIN_STAGES: f32 = 40.0;
const MAX_STAGES: f32 = 200.0;
/// The plain travel time of the shortest and longest coil, in seconds.
const MIN_TRAVEL: f32 = 0.015;
const MAX_TRAVEL: f32 = 0.06;
/// The second coil is this much longer, so left and right do not ring together.
const SPREAD: f32 = 1.11;
/// The fixed losses: a high cut inside the loop and a low cut on the way in.
const LOOP_CUT_HZ: f32 = 9_000.0;
const INPUT_CUT_HZ: f32 = 100.0;

/// The coefficient of each all-pass stage, so it turns at `STAGE_HZ` at any rate.
fn stage_coef(rate: f32) -> f32 {
    let t = (std::f32::consts::PI * STAGE_HZ / rate).tan();
    (t - 1.0) / (t + 1.0)
}

/// How many all-pass stages a wave crosses, between whole numbers so a turn glides.
fn stages(turns: f32) -> f32 {
    MIN_STAGES + (MAX_STAGES - MIN_STAGES) * turns.clamp(0.0, 1.0)
}

fn travel(turns: f32) -> f32 {
    MIN_TRAVEL + (MAX_TRAVEL - MIN_TRAVEL) * turns.clamp(0.0, 1.0)
}

/// The time in seconds a wave at `hz` takes to cross the first coil once, at a turns value:
/// the coil's travel time and the delay its all-pass stages give that frequency.
pub fn coil_delay(turns: f32, hz: f32, rate: f32) -> f32 {
    let w = std::f32::consts::TAU * hz / rate;
    let a = stage_coef(rate);
    let per_stage = (1.0 - a * a) / (1.0 + 2.0 * a * w.cos() + a * a);
    travel(turns) + stages(turns) * per_stage / rate
}

/// The tail's 60 dB fall in seconds, from a damping value: 6 s down to 0.4 s.
pub fn coil_seconds(damping: f32) -> f32 {
    log_scale(damping, 6.0, 0.4)
}

/// The high cut on the coil's sound in Hz, from a tone value: 1 kHz to 12 kHz.
pub fn coil_tone_hz(tone: f32) -> f32 {
    log_scale(tone, 1_000.0, 12_000.0)
}

/// A one-pole low-pass coefficient for `hz`.
fn pole(hz: f32, rate: f32) -> f32 {
    (-std::f32::consts::TAU * hz / rate).exp()
}

/// A value that moves to where it is aimed over 50 ms.
struct Glide {
    now: Smooth,
    target: f32,
}

impl Glide {
    fn new(rate: f32) -> Self {
        Glide { now: Smooth::new(0.05, rate), target: 0.0 }
    }

    fn aim(&mut self, target: f32, at_once: bool) {
        self.target = target;
        if at_once {
            self.now.value = target;
        }
    }

    fn next(&mut self) -> f32 {
        self.now.next(self.target)
    }
}

struct Line {
    buf: Vec<f32>,
    pos: usize,
    stages: Vec<f32>,
    cut: f32,
    tone: f32,
}

impl Line {
    fn new(len: usize) -> Self {
        Line { buf: vec![0.0; len], pos: 0, stages: vec![0.0; MAX_STAGES as usize + 1], cut: 0.0, tone: 0.0 }
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.stages.fill(0.0);
        self.cut = 0.0;
        self.tone = 0.0;
    }

    /// The wave `delay` samples ago, between samples.
    fn read(&self, delay: f32) -> f32 {
        let n = self.buf.len();
        let d = delay.clamp(1.0, (n - 2) as f32);
        let whole = d as usize;
        let frac = d - whole as f32;
        let a = self.buf[(self.pos + n - whole) % n];
        let b = self.buf[(self.pos + n - whole - 1) % n];
        a + frac * (b - a)
    }

    /// `x` after `depth` stages. Every stage runs, so moving the depth meets no stale ones.
    fn disperse(&mut self, mut x: f32, depth: f32, coef: f32) -> f32 {
        let whole = (depth as usize).min(self.stages.len() - 1);
        let (before, after) = self.stages.split_at_mut(whole);
        for s in before {
            x = all_pass(s, x, coef);
        }
        let near = x;
        let mut far = x;
        for (i, s) in after.iter_mut().enumerate() {
            x = all_pass(s, x, coef);
            if i == 0 {
                far = x;
            }
        }
        near + (depth - whole as f32) * (far - near)
    }
}

#[inline]
fn all_pass(s: &mut f32, x: f32, coef: f32) -> f32 {
    let y = coef * x + *s;
    *s = x - coef * y;
    y
}

/// A reverb of two coils: a wave runs along each, through a chain of all-pass stages that holds
/// low frequencies back longer than high ones, so every return is a falling chirp. Values: tone
/// (high cut), turns (coil length and chirp), damping (how fast it dies), mix.
pub struct Coil {
    rate: f32,
    lines: [Line; 2],
    depth: Glide,
    travel: Glide,
    feedback: Glide,
    level: Glide,
    /// Set on clear: the next values are taken at once instead of glided to.
    fresh: bool,
    input: f32,
    input_coef: f32,
    cut_coef: f32,
    stage_coef: f32,
    tone_coef: f32,
    mix: Smooth,
    mix_target: f32,
}

impl Coil {
    pub fn new(rate: f32) -> Self {
        let len = (MAX_TRAVEL * SPREAD * rate) as usize + 4;
        let mut c = Coil {
            rate,
            lines: [Line::new(len), Line::new(len)],
            depth: Glide::new(rate),
            travel: Glide::new(rate),
            feedback: Glide::new(rate),
            level: Glide::new(rate),
            fresh: true,
            input: 0.0,
            input_coef: pole(INPUT_CUT_HZ, rate),
            cut_coef: pole(LOOP_CUT_HZ, rate),
            stage_coef: stage_coef(rate),
            tone_coef: 0.0,
            mix: Smooth::new(0.02, rate),
            mix_target: 0.0,
        };
        c.set([0.6, 0.5, 0.4, 0.0]);
        c.fresh = true;
        c
    }

    pub fn clear(&mut self) {
        for l in &mut self.lines {
            l.clear();
        }
        self.input = 0.0;
        self.fresh = true;
        self.mix.value = 0.0;
    }

    pub fn set(&mut self, p: [f32; 4]) {
        self.tone_coef = pole(coil_tone_hz(p[0]), self.rate);
        let turns = p[1].clamp(0.0, 1.0);
        let trip = coil_delay(turns, 1_000.0, self.rate);
        let feedback = 10f32.powf(-3.0 * trip / coil_seconds(p[2]));
        let fresh = std::mem::take(&mut self.fresh);
        self.depth.aim(stages(turns), fresh);
        self.travel.aim(travel(turns) * self.rate, fresh);
        self.feedback.aim(feedback, fresh);
        self.level.aim((1.0 - feedback * feedback).sqrt(), fresh);
        self.mix_target = p[3].clamp(0.0, 1.0);
    }

    pub fn process(&mut self, buf: &mut [Frame]) {
        for f in buf.iter_mut() {
            let mono = 0.5 * (f[0] + f[1]);
            self.input = mono + self.input_coef * (self.input - mono);
            let x = mono - self.input;
            let travel = self.travel.next();
            let depth = self.depth.next();
            let feedback = self.feedback.next();
            let level = self.level.next();
            let mix = self.mix.next(self.mix_target);
            for (c, l) in self.lines.iter_mut().enumerate() {
                let back = l.read(if c == 0 { travel } else { travel * SPREAD });
                let y = l.disperse(back, depth, self.stage_coef);
                l.cut = y + self.cut_coef * (l.cut - y);
                l.buf[l.pos] = x + feedback * l.cut;
                l.pos = (l.pos + 1) % l.buf.len();
                l.tone = l.cut + self.tone_coef * (l.tone - l.cut);
                f[c] = f[c] * (1.0 - mix) + l.tone * level * mix;
            }
        }
    }
}
