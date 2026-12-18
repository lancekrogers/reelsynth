//! The chop: while it is on, a short stretch of the tape repeats in time while the tape runs on
//! underneath. Each repeat starts where the tempo puts it to the frame, however long it is held.

use crate::tape::TRACKS;
use reel_dsp::Frame;

/// The longest stretch repeated; a longer one is halved until it fits, which keeps it in time.
pub const LONGEST: f64 = 3.0;
/// Seconds a repeat takes to fade in over the end of the one before, and the tape back in.
pub const JOIN: f64 = 0.002;

/// Where the beat is when a chop starts, in frames of sound: how long the stretch is, how long
/// ago its beat line passed, and how soon the next comes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    pub every: f64,
    pub since: f64,
    pub until: f64,
}

struct Run {
    /// The first frame of the stretch, and where the repeat playing now began.
    start: i64,
    from: i64,
    /// Where the next repeat begins, exactly.
    next: f64,
    /// Length of the repeat before this one; none while the tape itself is still heard.
    before: Option<i64>,
    /// Frames left of the fade back to the tape.
    leaving: Option<usize>,
}

/// One frame's work, the same for the sum and for each track by itself.
struct Step {
    /// Where in the ring the tape's frame is kept.
    keep: Option<usize>,
    /// The place a repeat plays from, with the end of the repeat before it fading out.
    from: Option<usize>,
    old: Option<(usize, f32)>,
    /// How much of the repeat is left on the way back to the tape.
    back: Option<f32>,
}

impl Step {
    fn play(&self, ring: &mut [Frame], live: Frame) -> Frame {
        if let Some(i) = self.keep {
            ring[i] = live;
        }
        let Some(i) = self.from else { return live };
        let mut x = ring[i];
        if let Some((j, w)) = self.old {
            let old = ring[j];
            x = [old[0] + (x[0] - old[0]) * w, old[1] + (x[1] - old[1]) * w];
        }
        match self.back {
            Some(w) => [live[0] + (x[0] - live[0]) * w, live[1] + (x[1] - live[1]) * w],
            None => x,
        }
    }
}

pub struct Chop {
    ring: Vec<Frame>,
    /// The same of each track by itself, while that is asked for, and the frame it began at.
    lanes: [Vec<Frame>; TRACKS],
    lanes_from: Option<i64>,
    now: i64,
    /// The first frame the tape has run on from without a jump.
    valid: i64,
    longest: f64,
    join: usize,
    wanted: bool,
    run: Option<Run>,
}

impl Chop {
    pub fn new(rate: f64) -> Chop {
        let join = (JOIN * rate).ceil().max(1.0) as usize;
        let longest = LONGEST * rate;
        let ring = vec![[0.0; 2]; longest.ceil() as usize + join + 4];
        Chop {
            lanes: std::array::from_fn(|_| ring.clone()),
            lanes_from: None,
            ring,
            now: 0,
            valid: 0,
            longest,
            join,
            wanted: false,
            run: None,
        }
    }

    pub fn set(&mut self, on: bool) {
        self.wanted = on;
        if !on {
            self.leave();
        }
    }

    pub fn on(&self) -> bool {
        self.wanted
    }

    /// A chop was asked for and has not started.
    pub fn waiting(&self) -> bool {
        self.wanted && self.run.is_none()
    }

    /// Nothing repeats now, not even on its way out.
    pub fn idle(&self) -> bool {
        self.run.is_none()
    }

    fn leave(&mut self) {
        let join = self.join;
        if let Some(r) = self.run.as_mut().filter(|r| r.leaving.is_none()) {
            r.leaving = Some(join);
        }
    }

    /// What is heard `after` frames from now does not follow on from what came before it.
    pub fn broken(&mut self, after: usize) {
        self.valid = self.now + after as i64;
    }

    /// The tape stopped: the repeats end, and begin again with the tape.
    pub fn stopped(&mut self) {
        self.leave();
        self.broken(0);
    }

    fn fitted(&self, every: f64) -> Option<f64> {
        if !every.is_finite() || every < self.join as f64 * 2.0 {
            return None;
        }
        let mut l = every;
        while l > self.longest {
            l *= 0.5;
        }
        Some(l)
    }

    /// Starts on the beat line last passed, or on the next one when the tape was not yet
    /// running there.
    pub fn start(&mut self, b: Beat) {
        let Some(every) = self.fitted(b.every) else { return };
        let since = (b.since % every).round() as i64;
        let start =
            if self.now - since >= self.valid { self.now - since } else { self.now + (b.until % every).round() as i64 };
        self.run = Some(Run { start, from: start, next: start as f64 + every, before: None, leaving: None });
    }

    fn place(&self, i: i64) -> usize {
        i.rem_euclid(self.ring.len() as i64) as usize
    }

    /// Replaces `tape`, what the tape plays now, by the repeats; `every` is how long the next
    /// repeat lasts. `lanes` are the tracks by themselves, done the same way; a chop that began
    /// before they were asked for leaves them as the tape plays them.
    pub fn process(&mut self, tape: &mut [Frame], mut lanes: Option<[&mut [Frame]; TRACKS]>, every: f64) {
        let every = self.fitted(every).unwrap_or(self.longest);
        self.lanes_from = lanes.as_ref().map(|_| self.lanes_from.unwrap_or(self.now));
        for (k, f) in tape.iter_mut().enumerate() {
            let began = self.run.as_ref().map_or(self.now, |r| r.start);
            let step = self.step(every);
            *f = step.play(&mut self.ring, *f);
            let Some(lanes) = &mut lanes else { continue };
            let known = self.lanes_from.is_some_and(|from| began >= from);
            let step = if known { step } else { Step { from: None, ..step } };
            for (ring, lane) in self.lanes.iter_mut().zip(lanes) {
                lane[k] = step.play(ring, lane[k]);
            }
        }
    }

    fn step(&mut self, every: f64) -> Step {
        let now = self.now;
        let keep = self.run.as_ref().is_none_or(|r| now - r.start < self.ring.len() as i64);
        let mut step = Step { keep: keep.then(|| self.place(now)), from: None, old: None, back: None };
        self.now += 1;
        let Some(mut r) = self.run.take() else { return step };
        if now as f64 >= r.next.round() {
            r.before = Some(now - r.from);
            r.from = now;
            r.next += every;
        }
        if let Some(before) = r.before {
            let k = now - r.from;
            step.from = Some(self.place(r.start + k));
            if (k as usize) < self.join {
                let w = (k + 1) as f32 / (self.join + 1) as f32;
                step.old = Some((self.place(r.start + before + k), w));
            }
        }
        match r.leaving.as_mut() {
            Some(0) => {
                if !keep {
                    self.valid = self.valid.max(now + 1);
                }
                return Step { from: None, ..step };
            }
            Some(left) => {
                step.back = Some(*left as f32 / (self.join + 1) as f32);
                *left -= 1;
            }
            None => {}
        }
        self.run = Some(r);
        step
    }
}
