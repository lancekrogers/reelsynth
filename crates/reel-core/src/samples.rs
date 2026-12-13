//! How recordings reach the samplers in the audio callback, and how the callback's output is
//! heard back for resampling. A replaced recording is handed back to the panel to free.

use crate::instrument::Instrument;
use reel_dsp::Frame;
use reel_dsp::sample::Sample;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const SLOTS: usize = 8;
/// Seconds of output the resampling tap holds before the panel reads it.
const TAP_SECONDS: usize = 2;

type Swap = Option<Arc<Sample>>;

/// The panel's end: sends recordings, frees replaced ones, reads the output tap.
pub struct SampleLink {
    tx: Producer<Swap>,
    back: Consumer<Swap>,
    tap: Consumer<Frame>,
    shared: Arc<Shared>,
}

/// The callback's end.
pub struct SampleFeed {
    rx: Consumer<Swap>,
    back: Producer<Swap>,
    tap: Producer<Frame>,
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    tapping: AtomicBool,
    dropped: AtomicUsize,
}

pub fn sample_link(rate: u32) -> (SampleLink, SampleFeed) {
    let (tx, rx) = RingBuffer::new(SLOTS);
    let (back_tx, back) = RingBuffer::new(SLOTS * 2);
    let (tap_tx, tap) = RingBuffer::new(rate as usize * TAP_SECONDS);
    let shared = Arc::new(Shared::default());
    (SampleLink { tx, back, tap, shared: shared.clone() }, SampleFeed { rx, back: back_tx, tap: tap_tx, shared })
}

impl SampleLink {
    /// Sends the recording the samplers play from now on; false when the queue is full.
    pub fn send(&mut self, sample: Option<Arc<Sample>>) -> bool {
        self.collect();
        self.tx.push(sample).is_ok()
    }

    /// Frees recordings the callback has finished with.
    pub fn collect(&mut self) {
        while self.back.pop().is_ok() {}
    }

    /// Starts or stops copying the output to the tap.
    pub fn set_tapping(&mut self, on: bool) {
        self.shared.tapping.store(on, Ordering::Relaxed);
        if !on {
            while self.tap.pop().is_ok() {}
        }
    }

    /// The output frames since the last call.
    pub fn read_tap(&mut self, out: &mut Vec<Frame>) {
        while let Ok(f) = self.tap.pop() {
            out.push(f);
        }
    }

    /// Output frames the tap could not hold because the panel read too late.
    pub fn tap_dropped(&self) -> usize {
        self.shared.dropped.load(Ordering::Relaxed)
    }
}

impl SampleFeed {
    /// Installs a waiting recording, if there is room to hand the old one back.
    pub fn poll(&mut self, instrument: &mut Instrument) {
        while self.back.slots() > 0 {
            let Ok(next) = self.rx.pop() else { break };
            let old = instrument.install(next);
            let _ = self.back.push(old);
        }
    }

    /// Copies `frames` to the tap while the panel is resampling.
    pub fn tap(&mut self, frames: &[Frame]) {
        if !self.shared.tapping.load(Ordering::Relaxed) {
            return;
        }
        for f in frames {
            if self.tap.push(*f).is_err() {
                self.shared.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}
