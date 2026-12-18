//! The newest output frames, for a picture of the sound: written by the audio callback with
//! atomics only, read by the panel at its own pace.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// Frames kept: about 12 ms at 44.1 kHz.
pub const SCOPE_FRAMES: usize = 512;

pub struct Scope {
    frames: [AtomicU64; SCOPE_FRAMES],
    at: AtomicUsize,
}

impl std::fmt::Debug for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scope").field("at", &self.at).finish_non_exhaustive()
    }
}

impl Default for Scope {
    fn default() -> Self {
        Scope { frames: std::array::from_fn(|_| AtomicU64::new(0)), at: AtomicUsize::new(0) }
    }
}

impl Scope {
    /// Keeps the first two channels of interleaved `out` (one channel is copied to both).
    pub fn write(&self, out: &[f32], channels: usize) {
        let channels = channels.max(1);
        let mut at = self.at.load(Ordering::Relaxed);
        for f in out.chunks_exact(channels) {
            let (l, r) = (f[0], if channels > 1 { f[1] } else { f[0] });
            let bits = (l.to_bits() as u64) << 32 | r.to_bits() as u64;
            self.frames[at % SCOPE_FRAMES].store(bits, Ordering::Relaxed);
            at = at.wrapping_add(1);
        }
        self.at.store(at, Ordering::Release);
    }

    /// The newest frames, oldest first, into `out`.
    pub fn read(&self, out: &mut [[f32; 2]; SCOPE_FRAMES]) {
        let at = self.at.load(Ordering::Acquire);
        for (k, o) in out.iter_mut().enumerate() {
            let bits = self.frames[at.wrapping_add(k) % SCOPE_FRAMES].load(Ordering::Relaxed);
            *o = [f32::from_bits((bits >> 32) as u32), f32::from_bits(bits as u32)];
        }
    }
}
