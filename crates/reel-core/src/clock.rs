//! The tempo the sequencers and tempo-following sounds share: set by hand, following the tape's
//! speed, or taken from MIDI clock. It also counts beats for the metronome click.

use crate::seq::{PULSES_PER_STEP, STEPS_PER_BEAT};
use reel_dsp::Frame;

pub const SLOWEST_BPM: f64 = 20.0;
pub const FASTEST_BPM: f64 = 400.0;
const DEFAULT_BPM: f64 = 120.0;
/// The fewest clock pulses the tempo shown is measured over when following MIDI clock.
const PULSES_AVERAGED: f64 = 24.0;
const CLICK_SECONDS: f32 = 0.03;
/// The shortest span of clocks the tempo is measured over.
const WINDOW_SECONDS: f64 = 1.0;
const BEATS_PER_BAR: u64 = 4;

pub struct Clock {
    rate: f64,
    pub bpm: f64,
    pub follows_tape: bool,
    pub midi_clock: bool,
    pub metronome: f32,
    /// Steps still owed to a nudge back.
    debt: f64,
    /// Frames since the last clock pulse, and the frames between pulses measured over a window
    /// of clocks (several often arrive in one block, so single gaps say little).
    since_pulse: f64,
    per_pulse: f64,
    /// Clocks counted in the window and the frames they span; negative before the first clock.
    window_frames: f64,
    window_pulses: f64,
    /// Steps since the beat count started.
    steps: f64,
    running: bool,
    click: Click,
}

impl Clock {
    pub fn new(rate: f32) -> Clock {
        Clock {
            rate: rate as f64,
            bpm: DEFAULT_BPM,
            follows_tape: false,
            midi_clock: false,
            metronome: 0.0,
            debt: 0.0,
            since_pulse: 0.0,
            per_pulse: 0.0,
            window_frames: 0.0,
            window_pulses: -1.0,
            steps: 0.0,
            running: false,
            click: Click::new(rate),
        }
    }

    /// The tempo in use: the one set, times the tape's speed when following it, or the
    /// clock's when following MIDI clock.
    pub fn effective(&self, tape_speed: f64) -> f64 {
        let bpm = if self.midi_clock && self.per_pulse > 0.0 {
            self.rate * 60.0 / (self.per_pulse * 24.0)
        } else if self.follows_tape {
            self.bpm * tape_speed.abs()
        } else {
            self.bpm
        };
        if bpm.is_finite() { bpm.clamp(SLOWEST_BPM, FASTEST_BPM) } else { DEFAULT_BPM }
    }

    /// Steps per frame at `bpm`, or 0 while MIDI clock moves the steps.
    pub fn steps_per_frame(&self, bpm: f64) -> f64 {
        if self.midi_clock { 0.0 } else { bpm / 60.0 * STEPS_PER_BEAT / self.rate }
    }

    /// A clock pulse arrived: the steps it moves.
    pub fn pulse(&mut self) -> f64 {
        if self.since_pulse >= self.rate || self.window_pulses < 0.0 {
            self.window_frames = 0.0;
            self.window_pulses = 0.0;
        } else {
            self.window_frames += self.since_pulse;
            self.window_pulses += 1.0;
        }
        self.since_pulse = 0.0;
        if self.window_pulses >= PULSES_AVERAGED && self.window_frames >= self.rate * WINDOW_SECONDS {
            let gap = self.window_frames / self.window_pulses;
            self.per_pulse = if self.per_pulse == 0.0 { gap } else { 0.5 * (self.per_pulse + gap) };
            self.window_frames = 0.0;
            self.window_pulses = 0.0;
        }
        self.pay(1.0 / PULSES_PER_STEP)
    }

    pub fn frames_passed(&mut self, frames: usize) {
        self.since_pulse += frames as f64;
    }

    /// Moves the beat by `pulses` clocks: forward at once, back by holding the next steps.
    pub fn nudge(&mut self, pulses: i8) -> f64 {
        let steps = pulses as f64 / PULSES_PER_STEP;
        if steps < 0.0 {
            self.debt -= steps;
            0.0
        } else {
            self.pay(steps)
        }
    }

    pub fn clear_nudge(&mut self) {
        self.debt = 0.0;
    }

    /// What is left of `steps` once any nudge back is paid.
    pub fn pay(&mut self, steps: f64) -> f64 {
        let paid = steps.min(self.debt);
        self.debt -= paid;
        steps - paid
    }

    /// Starts or stops counting beats; counting starts on a beat with a click.
    pub fn run(&mut self, on: bool) {
        if on && !self.running {
            self.restart();
        }
        self.running = on;
    }

    pub fn restart(&mut self) {
        self.steps = 0.0;
        self.running = true;
        self.click.start(true);
    }

    pub fn running(&self) -> bool {
        self.running
    }

    /// Steps until the next beat while counting.
    pub fn until_beat(&self) -> f64 {
        if !self.running {
            return f64::INFINITY;
        }
        let next = (self.steps / STEPS_PER_BEAT).floor() * STEPS_PER_BEAT + STEPS_PER_BEAT;
        next - self.steps
    }

    /// Counts `steps`, clicking on each beat reached.
    pub fn count(&mut self, steps: f64) {
        if !self.running || steps <= 0.0 {
            return;
        }
        let before = (self.steps / STEPS_PER_BEAT + 1e-9).floor() as u64;
        self.steps += steps;
        let after = (self.steps / STEPS_PER_BEAT + 1e-9).floor() as u64;
        if after > before {
            self.click.start(after.is_multiple_of(BEATS_PER_BAR));
        }
    }

    pub fn beats(&self) -> u64 {
        (self.steps / STEPS_PER_BEAT + 1e-9).floor() as u64
    }

    /// Adds the click, if the metronome is on, to `out`.
    pub fn mix_click(&mut self, out: &mut [Frame]) {
        self.click.mix(out, self.metronome.clamp(0.0, 1.0));
    }
}

/// A short tone on each beat, higher on the first of a bar.
struct Click {
    rate: f32,
    phase: f32,
    step: f32,
    left: usize,
    length: usize,
}

impl Click {
    fn new(rate: f32) -> Click {
        Click { rate, phase: 0.0, step: 0.0, left: 0, length: (CLICK_SECONDS * rate) as usize }
    }

    fn start(&mut self, first: bool) {
        let hz = if first { 1_760.0 } else { 1_320.0 };
        self.step = std::f32::consts::TAU * hz / self.rate;
        self.phase = 0.0;
        self.left = self.length;
    }

    fn mix(&mut self, out: &mut [Frame], level: f32) {
        for o in out.iter_mut() {
            if self.left == 0 {
                return;
            }
            let env = self.left as f32 / self.length as f32;
            let x = self.phase.sin() * env * env * 0.5 * level;
            o[0] += x;
            o[1] += x;
            self.phase = (self.phase + self.step) % std::f32::consts::TAU;
            self.left -= 1;
        }
    }
}
