#![allow(dead_code)]

use reel_dsp::Frame;
use reel_tape::Tape;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A folder under the system temp dir, removed when dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(tag: &str) -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!("reelsynth-test-{tag}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&p).expect("temp dir");
        TempDir(p)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Makes tapes kept in memory or in tape folders on disk.
pub struct Maker {
    dir: Option<TempDir>,
    n: Cell<usize>,
}

impl Maker {
    pub fn memory() -> Self {
        Maker { dir: None, n: Cell::new(0) }
    }

    pub fn disk() -> Self {
        Maker { dir: Some(TempDir::new("disk")), n: Cell::new(0) }
    }

    pub fn tape(&self, capacity: i64) -> Tape {
        let Some(dir) = &self.dir else { return Tape::new(capacity) };
        self.n.set(self.n.get() + 1);
        let mut t = Tape::create(&dir.path().join(format!("tape-{}", self.n.get())), "test").expect("create tape");
        t.capacity = capacity;
        t
    }
}

pub fn noise(frames: usize, seed: u32) -> Vec<Frame> {
    let mut s = seed;
    let mut r = || {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (s >> 8) as f32 / (1u32 << 24) as f32 - 0.5
    };
    (0..frames).map(|_| [r(), r()]).collect()
}

pub fn sine(freq: f64, secs: f64, amp: f32) -> Vec<Frame> {
    let n = (secs * 44_100.0) as usize;
    (0..n)
        .map(|i| {
            let v = amp * (std::f64::consts::TAU * freq * i as f64 / 44_100.0).sin() as f32;
            [v, 0.5 * v]
        })
        .collect()
}

/// Runs each named test body once on a memory tape and once on a disk tape.
#[macro_export]
macro_rules! on_both_stores {
    ($($name:ident),* $(,)?) => {
        mod memory {
            $( #[test] fn $name() { super::$name(&super::common::Maker::memory()); } )*
        }
        mod disk {
            $( #[test] fn $name() { super::$name(&super::common::Maker::disk()); } )*
        }
    };
}
