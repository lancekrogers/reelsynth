//! A repeating row of random steps drawn from the machine's own number, played at the note's
//! pitch through a low-pass, with steps replaced by fresh noise as it plays. Values: filter,
//! wave number, wave modifier, noise.

use crate::shape::{LowPass, bipolar, mix, stair, state};
use crate::{Params, note_hz};
use std::f64::consts::TAU;

/// The number used until the app gives the machine's own.
pub const DEFAULT_MACHINE: u64 = 0x5eed_0fa7_1c7e;
/// Rows of steps to choose from.
pub const ROWS: usize = 16;
/// The lengths a row can be cut to, in steps a cycle.
pub const ROW_LENGTHS: [usize; 9] = [4, 6, 8, 12, 16, 24, 32, 48, 64];
/// How much of each row is a plain sine, so every row plays at its note.
const ROOT: f64 = 0.6;

/// The row and its length in steps that a wave number and a wave modifier value pick.
pub fn row(number: f32, modifier: f32) -> (usize, usize) {
    (state(number, ROWS), ROW_LENGTHS[state(modifier, ROW_LENGTHS.len())])
}

/// Step `i` of row `row` of machine number `machine`, `len` steps long, before the row is
/// centred and brought to full scale.
fn raw(machine: u64, row: usize, len: usize, i: usize) -> f64 {
    let random = bipolar(mix(machine ^ mix(((row as u64) << 32) | i as u64)));
    (1.0 - ROOT) * random + ROOT * (TAU * i as f64 / len as f64).sin()
}

/// What centres a row of raw steps and brings it to full scale: its middle and its scale.
fn fit(machine: u64, row: usize, len: usize) -> (f64, f64) {
    let values = || (0..len).map(|i| raw(machine, row, len, i));
    let middle = values().sum::<f64>() / len as f64;
    let top = values().map(|x| (x - middle).abs()).fold(1e-9, f64::max);
    (middle, 1.0 / top)
}

/// One cycle of a row: the steps as played, centred, full scale at the highest.
pub fn row_steps(machine: u64, number: f32, modifier: f32) -> Vec<f64> {
    let (r, len) = row(number, modifier);
    let (middle, scale) = fit(machine, r, len);
    (0..len).map(|i| (raw(machine, r, len, i) - middle) * scale).collect()
}

pub struct BitVoice {
    machine: u64,
    phase: f64,
    base: f64,
    inc: f64,
    at: usize,
    row: usize,
    len: usize,
    middle: f64,
    scale: f64,
    /// The step before, the one playing and the next.
    held: [f64; 3],
    noise: u64,
    rate: f32,
    filter: LowPass,
    key: (f32, f32),
}

impl BitVoice {
    pub fn idle(sr: f32) -> Self {
        BitVoice {
            machine: DEFAULT_MACHINE,
            phase: 0.0,
            base: 0.0,
            inc: 0.0,
            at: 0,
            row: 0,
            len: 1,
            middle: 0.0,
            scale: 0.0,
            held: [0.0; 3],
            noise: 0,
            rate: sr,
            filter: LowPass::new(),
            key: (f32::NAN, f32::NAN),
        }
    }

    /// The number every row is drawn from.
    pub fn set_machine(&mut self, machine: u64) {
        self.machine = machine;
        self.key = (f32::NAN, f32::NAN);
    }

    pub fn start(&mut self, note: u8, p: &Params, sr: f32, seed: u64) {
        let machine = self.machine;
        *self = BitVoice { machine, noise: mix(machine ^ seed ^ ((note as u64) << 56)), ..Self::idle(sr) };
        self.base = note_hz(note as f32) as f64 / sr as f64;
        self.inc = self.base;
        self.choose(p);
        self.enter(0, p[3]);
    }

    pub fn set_ratio(&mut self, ratio: f64) {
        self.inc = self.base * ratio;
    }

    pub fn offset(&mut self, cycles: f64) {
        self.phase = (self.phase + cycles).fract();
        self.at = (self.phase * self.len as f64) as usize % self.len;
        self.enter(self.at, 0.0);
    }

    fn choose(&mut self, p: &Params) {
        self.key = (p[1], p[2]);
        (self.row, self.len) = row(p[1], p[2]);
        (self.middle, self.scale) = fit(self.machine, self.row, self.len);
    }

    fn step(&self, i: usize) -> f64 {
        (raw(self.machine, self.row, self.len, i % self.len) - self.middle) * self.scale
    }

    /// Step `i` as it plays this time round: the row's own, or as often as `noise` says, a
    /// fresh random one.
    fn draw(&mut self, i: usize, noise: f32) -> f64 {
        self.noise = mix(self.noise);
        let chance = (self.noise >> 40) as f64 / (1u64 << 24) as f64;
        if chance < noise.clamp(0.0, 1.0) as f64 { bipolar(mix(self.noise ^ 1)) } else { self.step(i) }
    }

    /// Fills the held steps for the cycle's place `i`.
    fn enter(&mut self, i: usize, noise: f32) {
        self.at = i;
        self.held = [self.step(i + self.len - 1), self.step(i), self.draw(i + 1, noise)];
    }

    pub fn tick(&mut self, p: &Params) -> f32 {
        if self.key != (p[1], p[2]) {
            self.choose(p);
            self.enter((self.phase * self.len as f64) as usize % self.len, p[3]);
        }
        self.filter.follow(p[0], self.inc, self.rate);
        let n = self.len as f64;
        let place = self.phase * n;
        let i = (place as usize).min(self.len - 1);
        if i == (self.at + 1) % self.len {
            self.at = i;
            let next = self.draw(i + 1, p[3]);
            self.held = [self.held[1], self.held[2], next];
        } else if i != self.at {
            self.enter(i, p[3]);
        }
        let x = stair(self.held[0], self.held[1], self.held[2], place - i as f64, self.inc * n);
        self.phase = (self.phase + self.inc).fract();
        self.filter.tick(x as f32)
    }
}
