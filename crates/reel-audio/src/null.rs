use crate::engine::{Engine, Senders, engine_pair};
use reel_core::Render;

/// A backend with no device: the caller pulls blocks through the same callback body a device
/// stream runs.
pub struct NullBackend<R: Render> {
    engine: Engine<R>,
    channels: usize,
    rate: u32,
}

impl<R: Render> NullBackend<R> {
    pub fn new(render: R, channels: usize, rate: u32) -> (Senders<R::Command>, NullBackend<R>) {
        let (senders, engine) = engine_pair(render);
        (senders, NullBackend { engine, channels: channels.max(1), rate })
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn engine(&self) -> &Engine<R> {
        &self.engine
    }

    /// Fills an interleaved buffer, as a device callback would.
    pub fn pull_into(&mut self, out: &mut [f32]) {
        self.engine.process(out, self.channels);
    }

    /// `frames` frames in blocks of `block` frames, interleaved.
    pub fn pull(&mut self, frames: usize, block: usize) -> Vec<f32> {
        let mut out = vec![0.0; frames * self.channels];
        for chunk in out.chunks_mut(block.max(1) * self.channels) {
            self.pull_into(chunk);
        }
        out
    }
}
