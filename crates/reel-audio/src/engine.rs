use crate::priority::Priority;
use reel_core::{MAX_BLOCK, Render};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

/// Commands each queue holds before a push is refused and counted as dropped.
pub const COMMAND_CAPACITY: usize = 1024;

/// What the audio thread reports back, by atomics only.
#[derive(Debug, Default)]
pub struct Status {
    peak: AtomicU32,
    dropped: AtomicU64,
    callbacks: AtomicU64,
    frames: AtomicU64,
    stream_errors: AtomicU64,
    max_render_ns: AtomicU64,
    /// Callbacks that took longer than the audio they made lasts.
    late: AtomicU64,
    rate: AtomicU32,
    priority: AtomicU8,
    scope: crate::scope::Scope,
}

/// The callback's timing, for a readout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    pub callbacks: u64,
    pub late: u64,
    pub stream_errors: u64,
    pub longest_ms: f64,
    pub priority: Priority,
}

impl Status {
    pub fn note_dropped(&self) {
        self.dropped.fetch_add(1, Ordering::Relaxed);
    }

    pub fn note_stream_error(&self) {
        self.stream_errors.fetch_add(1, Ordering::Relaxed);
    }

    /// The loudest sample since the last call, then starts over.
    pub fn take_peak(&self) -> f32 {
        f32::from_bits(self.peak.swap(0, Ordering::Relaxed))
    }

    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    pub fn callbacks(&self) -> u64 {
        self.callbacks.load(Ordering::Relaxed)
    }

    pub fn frames(&self) -> u64 {
        self.frames.load(Ordering::Relaxed)
    }

    pub fn stream_errors(&self) -> u64 {
        self.stream_errors.load(Ordering::Relaxed)
    }

    /// The longest time one callback spent rendering, in nanoseconds.
    pub fn max_render_ns(&self) -> u64 {
        self.max_render_ns.load(Ordering::Relaxed)
    }

    /// The stream's rate, so a late callback can be told from an on-time one.
    pub fn set_rate(&self, rate: u32) {
        self.rate.store(rate, Ordering::Relaxed);
    }

    pub fn late(&self) -> u64 {
        self.late.load(Ordering::Relaxed)
    }

    pub fn note_priority(&self, p: Priority) {
        p.store(&self.priority);
    }

    pub fn priority(&self) -> Priority {
        Priority::load(&self.priority)
    }

    pub fn timing(&self) -> Timing {
        Timing {
            callbacks: self.callbacks(),
            late: self.late(),
            stream_errors: self.stream_errors(),
            longest_ms: self.max_render_ns() as f64 / 1e6,
            priority: self.priority(),
        }
    }

    /// The newest output frames, oldest first.
    pub fn scope(&self, out: &mut [[f32; 2]; crate::scope::SCOPE_FRAMES]) {
        self.scope.read(out);
    }

    fn note_block(&self, frames: usize, peak: f32, ns: u64) {
        let rate = self.rate.load(Ordering::Relaxed) as u64;
        if rate > 0 && ns * rate > frames as u64 * 1_000_000_000 {
            self.late.fetch_add(1, Ordering::Relaxed);
        }
        self.callbacks.fetch_add(1, Ordering::Relaxed);
        self.frames.fetch_add(frames as u64, Ordering::Relaxed);
        self.peak.fetch_max(peak.to_bits(), Ordering::Relaxed);
        self.max_render_ns.fetch_max(ns, Ordering::Relaxed);
    }
}

/// The sending end of one command queue. Pushing never blocks or allocates.
pub struct Sender<C> {
    tx: rtrb::Producer<C>,
    status: Arc<Status>,
}

impl<C> Sender<C> {
    /// False if the queue is full: the command is dropped and counted.
    pub fn send(&mut self, cmd: C) -> bool {
        let ok = self.tx.push(cmd).is_ok();
        if !ok {
            self.status.note_dropped();
        }
        ok
    }

    pub fn status(&self) -> &Arc<Status> {
        &self.status
    }
}

/// The audio side: owns what renders and drains both queues at the start of every block.
pub struct Engine<R: Render> {
    render: R,
    ui: rtrb::Consumer<R::Command>,
    aux: rtrb::Consumer<R::Command>,
    status: Arc<Status>,
}

/// The two senders of an engine: one for the panel, one for another thread (MIDI input).
pub struct Senders<C> {
    pub ui: Sender<C>,
    pub aux: Sender<C>,
}

pub fn engine_pair<R: Render>(render: R) -> (Senders<R::Command>, Engine<R>) {
    let status = Arc::new(Status::default());
    let (ui_tx, ui) = rtrb::RingBuffer::new(COMMAND_CAPACITY);
    let (aux_tx, aux) = rtrb::RingBuffer::new(COMMAND_CAPACITY);
    let senders = Senders {
        ui: Sender { tx: ui_tx, status: status.clone() },
        aux: Sender { tx: aux_tx, status: status.clone() },
    };
    (senders, Engine { render, ui, aux, status })
}

impl<R: Render> Engine<R> {
    /// One device callback: apply queued commands, render `out`, report the peak.
    pub fn process(&mut self, out: &mut [f32], channels: usize) {
        let start = Instant::now();
        while let Ok(c) = self.ui.pop() {
            self.render.apply(c);
        }
        while let Ok(c) = self.aux.pop() {
            self.render.apply(c);
        }
        let mut peak = 0.0f32;
        for block in out.chunks_mut(MAX_BLOCK * channels.max(1)) {
            self.render.render(block, channels);
            self.status.scope.write(block, channels);
            peak = block.iter().fold(peak, |m, x| m.max(x.abs()));
            self.render.finish(block, channels);
        }
        let peak = if peak.is_finite() { peak } else { f32::MAX };
        let ns = start.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        self.status.note_block(out.len() / channels.max(1), peak, ns);
    }

    pub fn status(&self) -> &Arc<Status> {
        &self.status
    }

    pub fn inner(&self) -> &R {
        &self.render
    }
}
