//! The chop: while it is on, a short stretch of the tape repeats in time while the tape runs on
//! underneath. Each repeat starts where the tempo puts it to the frame, however long it is held.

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

pub struct Chop {
    ring: Vec<Frame>,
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
        Chop {
            ring: vec![[0.0; 2]; longest.ceil() as usize + join + 4],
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

    fn at(&self, i: i64) -> Frame {
        self.ring[i.rem_euclid(self.ring.len() as i64) as usize]
    }

    /// Replaces `tape`, what the tape plays now, by the repeats; `every` is how long the next
    /// repeat lasts.
    pub fn process(&mut self, tape: &mut [Frame], every: f64) {
        let every = self.fitted(every).unwrap_or(self.longest);
        let len = self.ring.len() as i64;
        for f in tape.iter_mut() {
            let live = *f;
            let now = self.now;
            let keep = self.run.as_ref().is_none_or(|r| now - r.start < len);
            if keep {
                self.ring[now.rem_euclid(len) as usize] = live;
            }
            self.now += 1;
            let Some(mut r) = self.run.take() else { continue };
            if now as f64 >= r.next.round() {
                r.before = Some(now - r.from);
                r.from = now;
                r.next += every;
            }
            if let Some(before) = r.before {
                let k = now - r.from;
                let mut x = self.at(r.start + k);
                if (k as usize) < self.join {
                    let w = (k + 1) as f32 / (self.join + 1) as f32;
                    let old = self.at(r.start + before + k);
                    x = [old[0] + (x[0] - old[0]) * w, old[1] + (x[1] - old[1]) * w];
                }
                *f = x;
            }
            match r.leaving.as_mut() {
                Some(0) => {
                    *f = live;
                    if !keep {
                        self.valid = self.valid.max(now + 1);
                    }
                    continue;
                }
                Some(left) => {
                    let w = *left as f32 / (self.join + 1) as f32;
                    *f = [live[0] + (f[0] - live[0]) * w, live[1] + (f[1] - live[1]) * w];
                    *left -= 1;
                }
                None => {}
            }
            self.run = Some(r);
        }
    }
}
