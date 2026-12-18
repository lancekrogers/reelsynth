//! Bouncing notes: every key drops a ball into a turning container and plays its note each time
//! the ball hits a wall, louder for a harder hit. The motion is worked out in ticks of the tempo
//! and nothing else, so it is the same whatever the sample rate and the block size.

use super::{Command, Ordering, Sequencer};
use std::f64::consts::TAU;

pub const BALLS: usize = 16;
/// Ticks of the motion in a sixteenth.
const TICKS: u64 = 128;
const TICK: f64 = 1.0 / TICKS as f64;
/// The size of a ball; the container's corners are at 1.
pub const BALL: f64 = 0.07;
/// The container's fastest turning, in sixteenths of a turn a bar. Much faster and the balls
/// would ride round pressed to the wall, silent.
pub const FASTEST: i8 = 24;
/// How far one step of the encoder turns it by hand.
const DETENT: f64 = TAU / 24.0;
/// Ticks looked ahead for the next hit at a time.
const LOOK: u64 = TICKS / 2;
/// The softest hit that plays, in container sizes a sixteenth.
const SOFTEST: f64 = 0.09;
/// The hit that plays at full level.
const HARDEST: f64 = 1.1;
/// The fastest a ball moves.
const TOP_SPEED: f64 = 2.0;
/// How fast a ball of full weight gains speed, in container sizes a sixteenth, each sixteenth.
const PULL: f64 = 1.6;
/// How much of the wall's sideways motion a hit passes on at no bounciness; none at full, so
/// a ball in a still container then never slows.
const GRIP: f64 = 0.3;
/// Ticks a ball is followed for once it is outside.
const OUTSIDE: u16 = 100;

/// The containers: name, sides, and how much of the first side is open.
pub const SHAPES: [(&str, usize, f64); 6] = [
    ("triangle", 3, 0.0),
    ("square", 4, 0.0),
    ("hexagon", 6, 0.0),
    ("octagon", 8, 0.0),
    ("half open", 6, 0.5),
    ("wide open", 6, 1.0),
];

/// The settings of the bouncing notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tumble {
    /// In sixteenths of a turn a bar, below 0 to the left.
    pub speed: i8,
    /// 0 to 100: from floating to falling fast.
    pub weight: u8,
    /// Index into `SHAPES`.
    pub shape: u8,
    /// 0 to 100: how much speed a hit leaves.
    pub bounce: u8,
    /// Turned by the encoder instead of the tempo.
    pub by_hand: bool,
}

impl Default for Tumble {
    fn default() -> Tumble {
        Tumble { speed: 8, weight: 35, shape: 2, bounce: 70, by_hand: false }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Ball {
    note: u8,
    level: f32,
    at: [f64; 2],
    speed: [f64; 2],
    /// Ticks since it left the container.
    outside: u16,
}

/// The container and the balls in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Tumbler {
    balls: [Ball; BALLS],
    n: usize,
    /// How far the container has turned, anticlockwise in radians.
    turned: f64,
    /// Turning by hand still to be done.
    owed: f64,
    /// Ticks done since the first ball dropped.
    tick: u64,
    rng: u32,
}

type Hits = [(u8, f32); BALLS];

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

impl Tumbler {
    pub(super) fn new() -> Tumbler {
        Tumbler { balls: [Ball::default(); BALLS], n: 0, turned: 0.0, owed: 0.0, tick: 0, rng: 0x1f12_3bb5 }
    }

    fn chance(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng as f64 / u32::MAX as f64 * 2.0 - 1.0
    }

    /// Drops a ball in near the middle; the oldest goes when the container is full.
    fn drop_in(&mut self, note: u8, level: f32) {
        if self.n == BALLS {
            self.balls.copy_within(1.., 0);
            self.n -= 1;
        }
        let at = [0.12 * self.chance(), 0.12 * self.chance()];
        let speed = [0.08 * self.chance(), 0.02 * self.chance()];
        self.balls[self.n] = Ball { note, level, at, speed, outside: 0 };
        self.n += 1;
    }

    /// Moves everything on by a tick; the notes hit and how loud, and how many.
    fn step(&mut self, t: &Tumble, hits: &mut Hits) -> usize {
        self.tick += 1;
        let turn = if t.by_hand {
            let turn = (self.owed * 0.05).clamp(-0.02, 0.02);
            self.owed -= turn;
            turn
        } else {
            -(t.speed as f64) / 16.0 * TAU / 16.0 * TICK
        };
        self.turned = (self.turned + turn) % TAU;
        let (_, sides, open) = SHAPES[t.shape as usize % SHAPES.len()];
        let spring = t.bounce.min(100) as f64 / 100.0;
        let wall = Walls::new(sides, open, self.turned, turn / TICK);
        let pull = PULL * (t.weight as f64 / 100.0).powi(2) * TICK;
        let (keeps, grip) = (0.2 + 0.8 * spring, GRIP * (1.0 - spring));
        let mut n = 0;
        for b in &mut self.balls[..self.n] {
            if let Some(hard) = wall.carry(b, pull, keeps, grip) {
                let level = (hard / HARDEST).min(1.0).powf(0.7) as f32;
                hits[n] = (b.note, (level * b.level).clamp(0.05, 1.0));
                n += 1;
            }
        }
        self.let_out();
        n
    }

    /// Forgets the balls that have been outside long enough.
    fn let_out(&mut self) {
        let mut n = 0;
        for i in 0..self.n {
            if self.balls[i].outside < OUTSIDE {
                self.balls[n] = self.balls[i];
                n += 1;
            }
        }
        self.n = n;
    }

    /// The tick of the next hit or of the next ball gone, or the last one looked at.
    fn next_event(&self, t: &Tumble) -> u64 {
        let mut ahead = *self;
        let mut hits = [(0, 0.0); BALLS];
        while ahead.tick < self.tick + LOOK {
            if ahead.step(t, &mut hits) > 0 || ahead.n != self.n {
                break;
            }
        }
        ahead.tick
    }
}

/// The container's sides as they are at one tick.
struct Walls {
    out: [[f64; 2]; 8],
    sides: usize,
    /// How far the middle of a side is from the centre, and half its length.
    near: f64,
    half: f64,
    open: f64,
    /// Radians a sixteenth, anticlockwise.
    turning: f64,
}

impl Walls {
    fn new(sides: usize, open: f64, turned: f64, turning: f64) -> Walls {
        let mut out = [[0.0; 2]; 8];
        for (i, o) in out[..sides].iter_mut().enumerate() {
            let (s, c) = (turned + TAU * i as f64 / sides as f64).sin_cos();
            *o = [s, -c];
        }
        let (half, near) = (TAU / 2.0 / sides as f64).sin_cos();
        Walls { out, sides, near, half, open, turning }
    }

    /// Moves a ball for a tick and bounces it off the walls; how hard it hit, if it did.
    fn carry(&self, b: &mut Ball, pull: f64, keeps: f64, grip: f64) -> Option<f64> {
        b.speed[1] -= pull;
        let fast = dot(b.speed, b.speed).sqrt();
        if fast > TOP_SPEED {
            b.speed = b.speed.map(|v| v * TOP_SPEED / fast);
        }
        b.at = [b.at[0] + b.speed[0] * TICK, b.at[1] + b.speed[1] * TICK];
        if b.outside > 0 {
            b.outside += 1;
            return None;
        }
        let reach = self.near - BALL;
        if dot(b.at, b.at) < reach * reach {
            return None;
        }
        let mut hard = 0.0f64;
        for (i, &o) in self.out[..self.sides].iter().enumerate() {
            let deep = dot(b.at, o) - reach;
            if deep <= 0.0 {
                continue;
            }
            let along = [-o[1], o[0]];
            if i == 0 && dot(b.at, along).abs() < self.half * self.open {
                if dot(b.at, o) > self.near {
                    b.outside = 1;
                    return None;
                }
                continue;
            }
            b.at = [b.at[0] - o[0] * deep, b.at[1] - o[1] * deep];
            let wall = [-self.turning * b.at[1], self.turning * b.at[0]];
            let past = [b.speed[0] - wall[0], b.speed[1] - wall[1]];
            let into = dot(past, o);
            if into <= 0.0 {
                continue;
            }
            let back = if into < SOFTEST { into } else { into * (1.0 + keeps) };
            let drag = dot(past, along) * if into < SOFTEST { 0.0 } else { grip };
            b.speed = [b.speed[0] - o[0] * back - along[0] * drag, b.speed[1] - o[1] * back - along[1] * drag];
            hard = hard.max(into);
        }
        (hard >= SOFTEST).then_some(hard)
    }
}

impl Sequencer {
    pub(super) fn drop_note(&mut self, note: u8, velocity: f32, out: &mut impl FnMut(Command)) {
        if !self.playing {
            self.reset(out);
            self.tumbler.tick = 0;
        }
        self.tumbler.drop_in(note, velocity.max(0.05));
        self.look_ahead();
        self.publish_keys();
        self.publish_balls();
    }

    /// Turns the container by hand.
    pub fn spin(&mut self, steps: i8) {
        if self.phrase.kind != super::SeqKind::Bounce || !self.phrase.tumble.by_hand {
            return;
        }
        let by = -(steps as f64) * DETENT;
        if self.playing {
            self.tumbler.owed = (self.tumbler.owed + by).clamp(-TAU, TAU);
            self.look_ahead();
        } else {
            self.tumbler.turned = (self.tumbler.turned + by) % TAU;
            self.publish_balls();
        }
    }

    pub(super) fn look_ahead(&mut self) {
        self.next_hit = self.tumbler.next_event(&self.phrase.tumble);
    }

    pub(super) fn empty_container(&mut self) {
        self.tumbler.n = 0;
        self.tumbler.owed = 0.0;
        self.publish_balls();
    }

    /// The sixteenths from the start to the next hit known of.
    pub(super) fn hit_at(&self) -> f64 {
        self.next_hit as f64 * TICK
    }

    /// `advance` for the balls: tick by tick, playing each hit on its tick.
    pub(super) fn advance_balls(&mut self, steps: f64, out: &mut impl FnMut(Command)) {
        let end = self.phase + steps;
        let mut hits = [(0, 0.0); BALLS];
        loop {
            let next_off = self.sounding[..self.sounding_n].iter().map(|s| s.1).fold(f64::INFINITY, f64::min);
            let tick = (self.tumbler.tick + 1) as f64 * TICK;
            let at = tick.min(next_off);
            if at > end + 1e-9 {
                break;
            }
            self.phase = at.max(self.phase);
            self.end_notes(out);
            if tick <= self.phase + 1e-9 {
                let n = self.tumbler.step(&self.phrase.tumble, &mut hits);
                for (note, level) in &hits[..n] {
                    self.sound(*note, *level, out);
                    self.show(*note as i32);
                }
            }
        }
        self.phase = end;
        if self.tumbler.tick >= self.next_hit {
            self.look_ahead();
        }
        if self.tumbler.n == 0 && self.sounding_n == 0 {
            self.stop(out);
        }
        self.publish_keys();
        self.publish_balls();
    }

    /// Tells the panel where the container and the balls are.
    fn publish_balls(&self) {
        let Some(s) = &self.shared else { return };
        s.turned.store(self.tumbler.turned.to_bits(), Ordering::Relaxed);
        for (b, to) in self.tumbler.balls[..self.tumbler.n].iter().zip(&s.balls) {
            let [x, y] = b.at.map(|v| (v as f32).to_bits() as u64);
            to.store(x << 32 | y, Ordering::Relaxed);
        }
    }

    pub(super) fn ball_notes(&self) -> impl Iterator<Item = u8> {
        self.tumbler.balls[..self.tumbler.n].iter().map(|b| b.note)
    }
}
