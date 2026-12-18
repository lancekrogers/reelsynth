//! A nudge of the rolling tape: it runs a little fast or slow until it has made up the distance,
//! as when a record is pushed or held back by hand.

/// The most a nudge changes the speed, as a share of it: about a semitone.
const MOST: f64 = 0.06;

#[derive(Default)]
pub(crate) struct Bend {
    left: f64,
}

impl Bend {
    /// Adds `frames` of tape to make up, the way the tape runs when positive.
    pub fn add(&mut self, frames: f64) {
        self.left += frames;
    }

    pub fn clear(&mut self) {
        self.left = 0.0;
    }

    /// What to add to the next frame's `motion`; a stopped tape forgets the rest.
    pub fn next(&mut self, motion: f64) -> f64 {
        if self.left == 0.0 {
            return 0.0;
        }
        if motion == 0.0 {
            self.left = 0.0;
            return 0.0;
        }
        let step = self.left.signum() * (MOST * motion.abs()).min(self.left.abs());
        self.left -= step;
        step * motion.signum()
    }
}
