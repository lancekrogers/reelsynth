use super::{Smooth, log_scale};
use crate::Frame;

/// Longest echo time in seconds.
pub const MAX_DELAY: f32 = 2.0;
const SHORTEST: f32 = 0.01;
const LONGEST: f32 = 1.5;
/// Deepest wobble of the echo time, in seconds.
const WOBBLE: f32 = 0.0015;
const MAX_FEEDBACK: f32 = 0.95;

/// Echo times in beats when the time follows the tempo, with their names.
pub const DIVISIONS: [(f64, &str); 11] = [
    (0.125, "1/32"),
    (1.0 / 6.0, "1/16 triplet"),
    (0.25, "1/16"),
    (1.0 / 3.0, "1/8 triplet"),
    (0.5, "1/8"),
    (2.0 / 3.0, "1/4 triplet"),
    (0.75, "dotted 1/8"),
    (1.0, "1/4"),
    (1.5, "dotted 1/4"),
    (2.0, "1/2"),
    (4.0, "1 bar"),
];

/// The echo time a time value stands for: free in seconds, or a tempo division at `tempo` BPM.
/// Returns the seconds and, when synced, the division's index.
pub fn delay_seconds(time: f32, tempo: Option<f64>) -> (f32, Option<usize>) {
    match tempo {
        Some(bpm) => {
            let n = DIVISIONS.len();
            let i = ((time.clamp(0.0, 1.0) * (n as f32 - 0.001)) as usize).min(n - 1);
            let s = DIVISIONS[i].0 * 60.0 / bpm.max(1.0);
            ((s as f32).min(MAX_DELAY), Some(i))
        }
        None => (log_scale(time, SHORTEST, LONGEST), None),
    }
}

/// A stereo delay whose echoes alternate between left and right. Values: time, speed of the
/// time's wobble, feedback, level of the echoes.
pub struct Delay {
    left: Vec<f32>,
    right: Vec<f32>,
    pos: usize,
    rate: f32,
    time: Smooth,
    /// Fades the input in after a clear, so the first echo does not start mid-wave.
    opening: Smooth,
    fresh: bool,
    target: f32,
    feedback: f32,
    level: f32,
    wobble_rate: f32,
    wobble_depth: f32,
    phase: f32,
}

impl Delay {
    pub fn new(rate: f32) -> Self {
        let len = (MAX_DELAY * rate) as usize + 4;
        Delay {
            left: vec![0.0; len],
            right: vec![0.0; len],
            pos: 0,
            rate,
            time: Smooth::new(0.05, rate),
            opening: Smooth { value: 1.0, ..Smooth::new(0.005, rate) },
            fresh: true,
            target: 0.0,
            feedback: 0.0,
            level: 0.0,
            wobble_rate: 0.0,
            wobble_depth: 0.0,
            phase: 0.0,
        }
    }

    pub fn clear(&mut self) {
        self.left.fill(0.0);
        self.right.fill(0.0);
        self.fresh = true;
        self.phase = 0.0;
        self.opening.value = 0.0;
    }

    /// Sets the four values (each 0 to 1); with `tempo`, the time is a division of the beat.
    pub fn set(&mut self, p: [f32; 4], tempo: Option<f64>) {
        let (secs, _) = delay_seconds(p[0], tempo);
        self.target = secs * self.rate;
        let speed = p[1].clamp(0.0, 1.0);
        self.wobble_depth = if speed > 0.005 { WOBBLE * self.rate } else { 0.0 };
        self.wobble_rate = log_scale(speed, 0.1, 8.0) / self.rate;
        self.feedback = p[2].clamp(0.0, 1.0) * MAX_FEEDBACK;
        self.level = p[3].clamp(0.0, 1.0);
        if self.fresh {
            self.time.value = self.target;
            self.fresh = false;
        }
    }

    fn read(line: &[f32], pos: usize, delay: f32) -> f32 {
        let n = line.len();
        let d = delay.clamp(1.0, (n - 2) as f32);
        let i = d.floor() as usize;
        let f = d - i as f32;
        let a = line[(pos + n - i) % n];
        let b = line[(pos + n - i - 1) % n];
        a + (b - a) * f
    }

    pub fn process(&mut self, buf: &mut [Frame]) {
        let n = self.left.len();
        for f in buf.iter_mut() {
            let wobble = if self.wobble_depth > 0.0 {
                self.phase = (self.phase + self.wobble_rate).fract();
                self.wobble_depth * (0.5 - 0.5 * (self.phase * std::f32::consts::TAU).cos())
            } else {
                0.0
            };
            let d = self.time.next(self.target) + wobble;
            self.pos = (self.pos + 1) % n;
            let l = Self::read(&self.left, self.pos, d);
            let r = Self::read(&self.right, self.pos, d);
            let input = 0.5 * (f[0] + f[1]) * self.opening.next(1.0);
            self.left[self.pos] = input + self.feedback * r;
            self.right[self.pos] = self.feedback * l;
            f[0] += self.level * l;
            f[1] += self.level * r;
        }
    }
}
