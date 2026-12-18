//! The tape's speed taken from a MIDI clock: the clock's tempo over the tempo set, corrected a
//! little so the tape neither gains nor loses on the clock over a long run.

/// How much of a beat's difference is made up each beat, and the most it may add or take.
const PULL: f64 = 0.1;
const MOST: f64 = 0.05;
/// Seconds the speed takes to settle, so the jitter of the clocks is not heard as wow.
const SETTLE: f64 = 1.0;
/// A difference past this many beats is a jump of the clock, not drift: it is let go.
const LOST: f64 = 1.0;

#[derive(Default)]
pub struct TapeFollow {
    speed: f64,
    /// Beats the clock has moved more than the tape.
    ahead: f64,
}

impl TapeFollow {
    /// A MIDI clock arrived.
    pub fn clock(&mut self) {
        self.ahead += 1.0 / 24.0;
    }

    pub fn reset(&mut self) {
        *self = TapeFollow::default();
    }

    /// The speed for the next `seconds`, with the clock at `bpm` and the tape made at `set` BPM.
    pub fn speed(&mut self, bpm: f64, set: f64, seconds: f64, rolling: bool) -> f64 {
        let base = bpm / set;
        if self.speed == 0.0 {
            self.speed = base;
        }
        self.ahead -= self.speed * set / 60.0 * seconds;
        if !rolling || self.ahead.abs() > LOST {
            self.ahead = 0.0;
        }
        let target = base * (1.0 + (PULL * self.ahead).clamp(-MOST, MOST));
        self.speed += (target - self.speed) * (1.0 - (-seconds / SETTLE).exp());
        self.speed
    }
}
