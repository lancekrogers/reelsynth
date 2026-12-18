//! How the open sound input reaches the engines that work on it, inside the audio callback. The
//! input runs on its own clock, often at another rate and in blocks of another size, so what
//! arrives is kept a little behind and read at the output's rate. A replaced input is handed
//! back to the panel to free.

use reel_dsp::Frame;
use reel_dsp::interp::{Interp, Reader, Source};
use reel_dsp::vocoder::MAX_BANDS;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Frames of input kept to read from: over half a second at any rate used.
const KEPT: usize = 1 << 16;
/// Frames the reader looks at either side of its place.
const REACH: usize = 18;
/// Frames over which the input fades in, and out when it runs dry.
const FADE: usize = 64;
/// Seconds kept in hand beyond what the input's and output's blocks need, at first.
const MARGIN: f64 = 0.003;
const MOST_MARGIN: f64 = 0.1;
/// The most the reading speed leaves the two rates' ratio to follow the input's clock: under a
/// cent.
const MOST_DRIFT: f64 = 0.0005;
/// Seconds the distance behind is averaged over before the speed follows it.
const SETTLE: f64 = 1.0;
/// How quickly a turn of the gain is followed, as a share a frame.
const GAIN_STEP: f32 = 0.002;

/// An open input's frames, and the rate it runs at.
pub struct Live {
    pub frames: Consumer<Frame>,
    pub rate: u32,
}

/// A way to hand an engine frames without a device, for tests and offline renders.
pub fn live(rate: u32, seconds: f32) -> (Producer<Frame>, Live) {
    let (tx, frames) = RingBuffer::new((rate as f32 * seconds) as usize + 1);
    (tx, Live { frames, rate })
}

/// How the input is heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hearing {
    pub gain: f32,
    /// Both channels mixed onto both sides.
    pub mono: bool,
    /// The input processor is heard without a key held.
    pub always: bool,
}

impl Default for Hearing {
    fn default() -> Self {
        Hearing { gain: 1.0, mono: true, always: false }
    }
}

/// What the callback reports about the input engines.
#[derive(Default)]
pub struct IntakeShared {
    reduction: AtomicU32,
    bands: [AtomicU32; MAX_BANDS],
    gaps: AtomicU32,
}

impl IntakeShared {
    /// How many dB the input processor's compressor is taking off.
    pub fn reduction(&self) -> f32 {
        f32::from_bits(self.reduction.load(Ordering::Relaxed))
    }

    /// The input's level in the vocoder's first `n` bands.
    pub fn bands(&self, n: usize) -> Vec<f32> {
        self.bands.iter().take(n).map(|b| f32::from_bits(b.load(Ordering::Relaxed))).collect()
    }

    /// How many times the input ran dry while it was being heard.
    pub fn gaps(&self) -> u32 {
        self.gaps.load(Ordering::Relaxed)
    }

    pub(crate) fn note_reduction(&self, db: f32) {
        self.reduction.store(db.to_bits(), Ordering::Relaxed);
    }

    pub(crate) fn note_bands(&self, levels: impl Iterator<Item = f32>) {
        for (b, l) in self.bands.iter().zip(levels) {
            b.store(l.to_bits(), Ordering::Relaxed);
        }
    }
}

type Swap = Option<Live>;

/// The panel's end: gives the engines an input, or takes it away.
pub struct IntakeLink {
    tx: Producer<Swap>,
    back: Consumer<Swap>,
    shared: Arc<IntakeShared>,
}

/// The callback's end.
pub struct IntakeFeed {
    rx: Consumer<Swap>,
    back: Producer<Swap>,
    pub(crate) shared: Arc<IntakeShared>,
}

pub fn intake_link() -> (IntakeLink, IntakeFeed) {
    let (tx, rx) = RingBuffer::new(8);
    let (back_tx, back) = RingBuffer::new(16);
    let shared = Arc::new(IntakeShared::default());
    (IntakeLink { tx, back, shared: shared.clone() }, IntakeFeed { rx, back: back_tx, shared })
}

impl IntakeLink {
    /// Sends the input the engines hear from now on; false when the queue is full.
    pub fn send(&mut self, live: Option<Live>) -> bool {
        while self.back.pop().is_ok() {}
        self.tx.push(live).is_ok()
    }

    pub fn shared(&self) -> Arc<IntakeShared> {
        self.shared.clone()
    }
}

/// The last frames that arrived, by their number since the input opened.
struct Kept {
    frames: Vec<Frame>,
    end: i64,
}

impl Source for Kept {
    fn frame(&self, i: i64) -> Frame {
        if i < 0 || i >= self.end || i < self.end - KEPT as i64 {
            return [0.0; 2];
        }
        self.frames[i as usize % KEPT]
    }
}

/// Reads the open input at the output's rate.
pub(crate) struct Intake {
    feed: Option<IntakeFeed>,
    live: Swap,
    kept: Kept,
    reader: Reader,
    rate: f64,
    ratio: f64,
    at: f64,
    playing: bool,
    /// The first frame not yet read when the input last ran dry.
    from: f64,
    /// How far in the sound is faded, in frames.
    faded: usize,
    /// The most frames that arrived at once, and the most read before more came.
    burst: usize,
    read_since: f64,
    most_read: f64,
    margin: f64,
    /// The average distance behind the newest frame, where it stood once settled, and for how
    /// many frames it has been averaged.
    behind: f64,
    wanted: Option<f64>,
    averaged: f64,
    speed: f64,
    pub hearing: Hearing,
    gain: f32,
    out: Vec<Frame>,
}

impl Intake {
    pub fn new(rate: f32, block: usize) -> Intake {
        Intake {
            feed: None,
            live: None,
            kept: Kept { frames: vec![[0.0; 2]; KEPT], end: 0 },
            reader: Reader::with_max_stretch(8.0),
            rate: rate as f64,
            ratio: 1.0,
            at: 0.0,
            playing: false,
            from: 0.0,
            faded: 0,
            burst: 0,
            read_since: 0.0,
            most_read: 0.0,
            margin: MARGIN,
            behind: 0.0,
            wanted: None,
            averaged: 0.0,
            speed: 1.0,
            hearing: Hearing::default(),
            gain: 1.0,
            out: vec![[0.0; 2]; block],
        }
    }

    pub fn set_feed(&mut self, feed: IntakeFeed) {
        self.feed = Some(feed);
    }

    pub fn shared(&self) -> Option<&IntakeShared> {
        self.feed.as_ref().map(|f| &*f.shared)
    }

    /// Takes a waiting input once the one before has faded out, if there is room to hand the old
    /// one back.
    fn poll(&mut self) {
        let Some(feed) = &mut self.feed else { return };
        if feed.rx.slots() == 0 || feed.back.slots() < feed.rx.slots() {
            return;
        }
        if self.faded > 0 {
            self.playing = false;
            return;
        }
        while let Ok(mut next) = feed.rx.pop() {
            if let Some(l) = &mut next {
                while l.frames.pop().is_ok() {}
            }
            let old = std::mem::replace(&mut self.live, next);
            let _ = feed.back.push(old);
        }
        self.kept.end = 0;
        self.at = 0.0;
        self.playing = false;
        self.from = 0.0;
        self.burst = 0;
        self.read_since = 0.0;
        self.most_read = 0.0;
        self.margin = MARGIN;
        self.ratio = self.live.as_ref().map_or(1.0, |l| l.rate.max(1) as f64 / self.rate);
        self.settle();
    }

    fn settle(&mut self) {
        self.wanted = None;
        self.averaged = 0.0;
        self.behind = 0.0;
        self.speed = self.ratio;
    }

    /// Moves everything that arrived into `kept`.
    fn gather(&mut self) {
        let Some(live) = &mut self.live else { return };
        let mut came = 0;
        while let Ok(f) = live.frames.pop() {
            let sane = f.map(|x| if x.is_finite() { x } else { 0.0 });
            self.kept.frames[self.kept.end as usize % KEPT] = sane;
            self.kept.end += 1;
            came += 1;
        }
        if came > 0 {
            self.burst = self.burst.max(came.min(KEPT / 8));
            self.most_read = self.most_read.max(self.read_since);
            self.read_since = 0.0;
        }
    }

    /// Frames to be behind just after a block arrives, to last until the next one.
    fn cushion(&self) -> f64 {
        let need = self.most_read.max(self.burst as f64);
        need + self.margin * self.rate * self.ratio + (REACH + FADE) as f64 * self.ratio.max(1.0)
    }

    /// The frames the last `read` left, with the callback's reports and how the input is heard.
    pub fn heard(&self, n: usize) -> (&[Frame], Option<&IntakeShared>, Hearing) {
        (&self.out[..n], self.shared(), self.hearing)
    }

    /// Reads the next `n` frames of input at the output's rate; silence while there is none.
    pub fn read(&mut self, n: usize) {
        self.poll();
        self.gather();
        self.out[..n].fill([0.0; 2]);
        if self.live.is_none() {
            return;
        }
        let end = self.kept.end as f64;
        let reach = (REACH as f64 * self.ratio.max(1.0)).ceil();
        if self.playing && end - self.at > 4.0 * self.cushion() + self.burst as f64 {
            self.playing = false;
        }
        if !self.playing && self.faded == 0 && end - self.from >= self.cushion() {
            self.at = (end - self.cushion()).floor();
            self.playing = true;
            self.settle();
        }
        let after = (n + FADE) as f64 * self.speed + reach;
        if self.playing && end - self.at < after {
            self.playing = false;
            self.from = self.at;
            self.margin = (2.0 * self.margin).min(MOST_MARGIN);
            if let Some(s) = self.shared() {
                s.gaps.fetch_add(1, Ordering::Relaxed);
            }
        }
        if self.playing {
            self.follow_clock(end - self.at, n);
        }
        let mut g = self.gain;
        for o in &mut self.out[..n] {
            self.faded = if self.playing { (self.faded + 1).min(FADE) } else { self.faded.saturating_sub(1) };
            g += (self.hearing.gain - g) * GAIN_STEP;
            if self.faded > 0 {
                let f = self.reader.read_with(&self.kept, self.at, self.ratio, Interp::BandLimited);
                let f = if self.hearing.mono { [0.5 * (f[0] + f[1]); 2] } else { f };
                let level = g * self.faded as f32 / FADE as f32;
                *o = f.map(|x| x * level);
                self.at += self.speed;
                self.read_since += self.speed;
            }
        }
        self.gain = if (g - self.hearing.gain).abs() < 1e-4 { self.hearing.gain } else { g };
    }

    /// Keeps the distance behind the input where it settled, however the two clocks differ.
    fn follow_clock(&mut self, behind: f64, n: usize) {
        let span = SETTLE * self.rate;
        if self.averaged < span {
            self.behind = (self.behind * self.averaged + behind * n as f64) / (self.averaged + n as f64);
            self.averaged += n as f64;
            return;
        }
        let wanted = *self.wanted.get_or_insert(self.behind);
        self.behind += (behind - self.behind) * (n as f64 / span);
        let off = self.behind - wanted;
        let free = 0.25 * self.burst as f64 + 32.0;
        let past = (off.abs() - free).max(0.0) * off.signum();
        self.speed = self.ratio * (1.0 + (past / self.rate * 0.5).clamp(-MOST_DRIFT, MOST_DRIFT));
    }
}
