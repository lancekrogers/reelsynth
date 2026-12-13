use reel_dsp::Frame;
use reel_dsp::analysis::db;
use reel_tape::interp::{Reader, Slice, read_direct};
use reel_tape::{RATE, Tape, WriteModel};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::SeqCst);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn noise(frames: usize, seed: u32) -> Vec<Frame> {
    let mut s = seed;
    let mut r = || {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (s >> 8) as f32 / (1u32 << 24) as f32 - 0.5
    };
    (0..frames).map(|_| [r(), r()]).collect()
}

#[test]
fn table_reader_matches_the_direct_kernel_within_minus_90_db() {
    let x = noise(20_000, 7);
    let src = Slice(&x);
    let mut reader = Reader::new();
    for stretch in [1.0, 1.5, 2.0, 4.0] {
        let (mut err, mut sig) = (0.0f64, 0.0f64);
        for k in 0..4000 {
            let pos = 1000.0 + k as f64 * 3.37 + 0.123;
            let a = reader.read(&src, pos, stretch);
            let b = read_direct(&src, pos, stretch);
            for c in 0..2 {
                err += ((a[c] - b[c]) as f64).powi(2);
                sig += (b[c] as f64).powi(2);
            }
        }
        let e = db((err / sig).sqrt());
        assert!(e < -90.0, "stretch {stretch}: {e:.1} dB");
    }
}

#[test]
fn reading_a_tape_allocates_nothing_per_frame() {
    let mut tape = Tape::new(10 * RATE as i64);
    let x = noise(40_000, 3);
    tape.record(0, 0.0, &x[..20_000], |_| 1.0, WriteModel::Resampled);
    tape.record(0, 25_000.0, &x[20_000..], |_| 1.0, WriteModel::Resampled);
    let track = &tape.tracks[0];
    let mut reader = Reader::new();
    let mut sum = 0.0f32;
    let before = ALLOCATIONS.load(Ordering::SeqCst);
    for speed in [0.7, 1.0, 2.0, 4.0, -1.3] {
        let mut h = 30_000.0 + 0.25;
        for _ in 0..2000 {
            sum += reader.read(track, h, f64::abs(speed))[0];
            h += speed;
        }
    }
    let after = ALLOCATIONS.load(Ordering::SeqCst);
    assert!(sum.is_finite());
    assert_eq!(after - before, 0, "allocations while reading");
}
