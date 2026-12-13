use reel_dsp::Frame;
use reel_dsp::analysis::db;
use reel_tape::interp::{Reader, Slice, read_direct};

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
