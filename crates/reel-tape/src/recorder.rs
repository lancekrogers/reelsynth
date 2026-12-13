use crate::interp::{MAX_WRITE_STRETCH, Reader, Source, ZERO_CROSSINGS};
use reel_dsp::Frame;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteModel {
    /// Fixed tape rate; each tape frame the head crosses is interpolated from the input
    /// with a band-limit of |speed| x Nyquist when the tape moves slower than 1.
    Resampled,
    /// Each input frame is written to the nearest tape frame under the head. Folds high
    /// frequencies and leaves holes above speed 1; kept only for comparison.
    Nearest,
}

/// Input frames the writer waits for before writing a tape frame: the kernel's reach at the
/// slowest band-limited speed.
pub const WRITE_LATENCY: usize = ZERO_CROSSINGS * MAX_WRITE_STRETCH as usize;
const RING: usize = (2 * WRITE_LATENCY + 4).next_power_of_two();
const MASK: u64 = RING as u64 - 1;

struct Ring<'a> {
    buf: &'a [Frame],
    pushed: u64,
}

impl Source for Ring<'_> {
    fn frame(&self, i: i64) -> Frame {
        if i < 0 || i as u64 >= self.pushed { [0.0; 2] } else { self.buf[(i as u64 & MASK) as usize] }
    }

    fn fill(&self, start: i64, out: &mut [Frame]) {
        let end = start + out.len() as i64;
        let (a, b) = (start.max(0), end.min(self.pushed as i64));
        out.fill([0.0; 2]);
        let mut p = a;
        while p < b {
            let i = (p as u64 & MASK) as usize;
            let n = ((b - p) as usize).min(RING - i);
            let d = (p - start) as usize;
            out[d..d + n].copy_from_slice(&self.buf[i..i + n]);
            p += n as i64;
        }
    }
}

/// The recording side of the tape. Input arrives in blocks with the head speed for each
/// frame; every tape frame the head crosses is handed to a sink as `(position, frame)`, a fixed
/// `WRITE_LATENCY` input frames later. Buffers are allocated once, in `new`.
pub struct Recorder {
    model: WriteModel,
    reader: Reader,
    input: Vec<Frame>,
    heads: Vec<f64>,
    pushed: u64,
    done: u64,
    head: f64,
    range: (i64, i64),
}

/// Default bound on written positions, far beyond any tape.
const FAR: i64 = 1 << 40;

impl Recorder {
    pub fn new(model: WriteModel) -> Self {
        Recorder {
            model,
            reader: Reader::with_max_stretch(MAX_WRITE_STRETCH),
            input: vec![[0.0; 2]; RING],
            heads: vec![0.0; RING],
            pushed: 0,
            done: 0,
            head: 0.0,
            range: (0, FAR),
        }
    }

    /// Writes only tape positions in `lo..hi`; crossings outside are skipped, not computed.
    pub fn limit(&mut self, lo: i64, hi: i64) {
        self.range = (lo, hi);
    }

    /// Starts a pass with the head at `head`. Anything not yet written is discarded.
    pub fn start(&mut self, head: f64) {
        self.pushed = 0;
        self.done = 0;
        self.head = head;
        self.heads[0] = head;
    }

    /// Head after the last input frame.
    pub fn head(&self) -> f64 {
        self.head
    }

    /// Input frames received but not yet written.
    pub fn pending(&self) -> u64 {
        self.pushed - self.done
    }

    pub fn write_block(
        &mut self,
        input: &[Frame],
        mut speed: impl FnMut(usize) -> f64,
        mut sink: impl FnMut(i64, Frame),
    ) {
        for (k, f) in input.iter().enumerate() {
            let n = self.pushed;
            self.input[(n & MASK) as usize] = *f;
            self.head += speed(k);
            self.heads[((n + 1) & MASK) as usize] = self.head;
            self.pushed += 1;
            while self.done + (WRITE_LATENCY as u64) < self.pushed {
                self.step(&mut sink);
            }
        }
    }

    /// Writes what is still waiting, treating input after the last frame as silence.
    pub fn finish(&mut self, mut sink: impl FnMut(i64, Frame)) {
        while self.done < self.pushed {
            self.step(&mut sink);
        }
    }

    fn step(&mut self, sink: &mut impl FnMut(i64, Frame)) {
        let n = self.done;
        self.done += 1;
        let h0 = self.heads[(n & MASK) as usize];
        let h1 = self.heads[((n + 1) & MASK) as usize];
        let (min, max) = self.range;
        if self.model == WriteModel::Nearest {
            let p = h0.round() as i64;
            if p >= min && p < max {
                sink(p, self.input[(n & MASK) as usize]);
            }
            return;
        }
        let s = h1 - h0;
        if s == 0.0 {
            return;
        }
        let stretch = (1.0 / s.abs()).max(1.0);
        let (lo, hi) = if s > 0.0 {
            (h0.ceil() as i64, (h1.ceil() as i64).saturating_sub(1))
        } else {
            ((h1.floor() as i64).saturating_add(1), h0.floor() as i64)
        };
        let (lo, hi) = (lo.max(min), hi.min(max - 1));
        let src = Ring { buf: &self.input, pushed: self.pushed };
        for k in 0..=(hi - lo).max(-1) {
            let p = if s > 0.0 { lo + k } else { hi - k };
            let t = n as f64 + (p as f64 - h0) / s;
            sink(p, self.reader.read(&src, t, stretch));
        }
    }
}

/// The frames one recording pass wrote, by tape position; a later write to the same frame
/// replaces the earlier one.
#[derive(Default)]
pub struct Pass {
    lo: i64,
    frames: VecDeque<Option<Frame>>,
}

impl Pass {
    pub fn put(&mut self, p: i64, f: Frame) {
        if self.frames.is_empty() {
            self.lo = p;
        }
        while p < self.lo {
            self.frames.push_front(None);
            self.lo -= 1;
        }
        let i = (p - self.lo) as usize;
        if i >= self.frames.len() {
            self.frames.resize(i + 1, None);
        }
        self.frames[i] = Some(f);
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Tape range the pass covers.
    pub fn range(&self) -> (i64, i64) {
        (self.lo, self.lo + self.frames.len() as i64)
    }

    pub fn frames(&self) -> impl Iterator<Item = &Option<Frame>> {
        self.frames.iter()
    }
}
