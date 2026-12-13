use reel_dsp::analysis::*;
use reel_dsp::{Frame, SR, left};
use reel_tape::interp::{self, Reader, Slice};
use reel_tape::*;

mod common;
use common::Maker;

const SRD: f64 = SR as f64;

fn sine(freq: f64, secs: f64, amp: f32) -> Vec<Frame> {
    let n = (secs * SRD) as usize;
    (0..n)
        .map(|i| {
            let v = amp * (std::f64::consts::TAU * freq * i as f64 / SRD).sin() as f32;
            [v, 0.5 * v]
        })
        .collect()
}

fn noise(secs: f64, seed: u32) -> Vec<Frame> {
    let mut s = seed;
    let mut r = || {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (s >> 8) as f32 / (1u32 << 24) as f32 - 0.5
    };
    (0..(secs * SRD) as usize).map(|_| [r(), r()]).collect()
}

fn tape_with(m: &Maker, input: &[Frame]) -> Tape {
    let mut t = m.tape(60 * RATE as i64);
    t.record(0, 0.0, input, |_| 1.0, WriteModel::Resampled);
    t
}

fn sounding_len(x: &[Frame]) -> usize {
    x.iter().rposition(|f| f[0].abs() > 0.01).map(|i| i + 1).unwrap_or(0)
}

fn sinc_and_hermite_return_stored_frames_at_integer_positions(_: &Maker) {
    let x = noise(0.1, 1);
    let s = Slice(&x);
    let mut reader = Reader::new();
    for i in [5i64, 100, 2000] {
        assert_eq!(interp::read_direct(&s, i as f64, 1.0), x[i as usize]);
        assert_eq!(reader.read(&s, i as f64, 1.0), x[i as usize]);
        assert_eq!(interp::read_hermite(&s, i as f64), x[i as usize]);
    }
}

fn record_at_one_play_at_two_is_octave_up_and_half_duration(m: &Maker) {
    let t = tape_with(m, &sine(440.0, 1.0, 0.5));
    let out = t.play(0.0, 44_100, |_| 2.0);
    let len = sounding_len(&out);
    assert!((len as i64 - 22_050).abs() < 40, "length {len}");
    let f = peak_freq(&left(&out[2000..20_000]), 700.0, 1100.0, SRD);
    assert!(cents(f, 880.0).abs() < 1.0, "{f}");
}

fn record_at_two_play_at_one_is_octave_down_and_double_duration(m: &Maker) {
    let mut t = m.tape(60 * RATE as i64);
    let end = t.record(0, 0.0, &sine(440.0, 1.0, 0.5), |_| 2.0, WriteModel::Resampled);
    assert!((end - 88_200.0).abs() < 1e-6);
    let out = t.play(0.0, 100_000, |_| 1.0);
    let len = sounding_len(&out);
    assert!((len as i64 - 88_200).abs() < 40, "length {len}");
    let f = peak_freq(&left(&out[5000..80_000]), 150.0, 300.0, SRD);
    assert!(cents(f, 220.0).abs() < 1.0, "{f}");
}

fn reverse_play_reads_frames_backwards_sample_exact(m: &Maker) {
    let x = noise(0.5, 2);
    let t = tape_with(m, &x);
    let end = t.last_end(0);
    let out = t.play((end - 1) as f64, x.len(), |_| -1.0);
    for (i, f) in out.iter().enumerate() {
        assert_eq!(*f, x[x.len() - 1 - i], "frame {i}");
    }
}

fn record_in_reverse_then_play_forward_reverses_the_material(m: &Maker) {
    let x = noise(0.2, 3);
    let mut t = m.tape(60 * RATE as i64);
    let start = x.len() as f64;
    t.record(0, start, &x, |_| -1.0, WriteModel::Resampled);
    let out = t.play(1.0, x.len(), |_| 1.0);
    for (i, f) in out.iter().enumerate() {
        assert_eq!(*f, x[x.len() - 1 - i], "frame {i}");
    }
}

fn lift_then_drop_at_same_place_round_trips_sample_exact(m: &Maker) {
    let x = noise(1.0, 4);
    let mut t = m.tape(60 * RATE as i64);
    t.record(0, 1000.0, &x, |_| 1.0, WriteModel::Resampled);
    let before = t.play(0.0, 50_000, |_| 1.0);
    let takes = t.tracks[0].takes.clone();
    assert!(t.lift(0, 5000));
    assert!(t.tracks[0].takes.is_empty());
    assert!(t.play(0.0, 50_000, |_| 1.0).iter().all(|f| *f == [0.0; 2]));
    assert_eq!(t.drop_at(0, 1000), Some(1000 + x.len() as i64));
    assert_eq!(t.tracks[0].takes, takes);
    assert_eq!(t.play(0.0, 50_000, |_| 1.0), before);
}

fn drop_elsewhere_shifts_the_audio_exactly_and_repeated_drop_advances(m: &Maker) {
    let x = noise(0.1, 5);
    let n = x.len() as i64;
    let mut t = tape_with(m, &x);
    t.lift(0, 0);
    let head = t.drop_at(0, 10_000).unwrap();
    let head2 = t.drop_at(0, head).unwrap();
    assert_eq!(head2, 10_000 + 2 * n);
    for i in 0..n {
        assert_eq!(t.frame_at(0, 10_000 + i), x[i as usize]);
        assert_eq!(t.frame_at(0, 10_000 + n + i), x[i as usize]);
    }
}

fn split_then_join_is_identity(m: &Maker) {
    let x = noise(1.0, 6);
    let mut t = tape_with(m, &x);
    let takes = t.tracks[0].takes.clone();
    assert!(t.split(0, 12_345));
    assert_eq!(t.tracks[0].takes.len(), 2);
    assert!(t.join(0, 100));
    assert_eq!(t.tracks[0].takes, takes);
}

fn join_across_a_gap_renders_the_same_audio(m: &Maker) {
    let x = noise(0.5, 7);
    let mut t = tape_with(m, &x);
    t.split(0, 8000);
    t.lift(0, 9000);
    t.drop_at(0, 30_000);
    let before = t.play(0.0, 60_000, |_| 1.0);
    assert!(t.join(0, 10));
    assert_eq!(t.tracks[0].takes.len(), 1);
    assert_eq!(t.play(0.0, 60_000, |_| 1.0), before);
}

fn undo_restores_after_record_overdub_and_edits(m: &Maker) {
    let mut t = m.tape(60 * RATE as i64);
    let a = noise(0.3, 8);
    t.record(0, 0.0, &a, |_| 1.0, WriteModel::Resampled);
    let s1 = t.tracks[0].takes.clone();
    let r1 = t.play(0.0, 20_000, |_| 1.0);
    t.record(0, 2000.0, &noise(0.1, 9), |_| 1.0, WriteModel::Resampled);
    assert_ne!(t.play(0.0, 20_000, |_| 1.0), r1);
    t.split(0, 100);
    t.lift(0, 50);
    t.drop_at(0, 40_000);
    let s_edit = t.tracks[0].takes.clone();
    t.join(0, 3000);
    assert!(t.undo());
    assert_eq!(t.tracks[0].takes, s_edit);
    for _ in 0..3 {
        assert!(t.undo());
    }
    assert!(t.undo());
    assert_eq!(t.tracks[0].takes, s1);
    assert_eq!(t.play(0.0, 20_000, |_| 1.0), r1);
    assert!(t.undo());
    assert!(t.tracks[0].takes.is_empty());
    assert!(!t.undo());
}

fn overdub_sums_with_what_is_on_tape(m: &Maker) {
    let a = sine(300.0, 0.5, 0.3);
    let b = sine(700.0, 0.5, 0.3);
    let mut t = tape_with(m, &a);
    t.record(0, 0.0, &b, |_| 1.0, WriteModel::Resampled);
    for i in [0usize, 777, 15_000] {
        let f = t.frame_at(0, i as i64);
        assert!((f[0] - (a[i][0] + b[i][0])).abs() < 1e-6);
    }
    assert_eq!(t.tracks[0].takes.len(), 1);
}

fn ramped_record_replayed_with_the_same_ramp_recovers_the_input(m: &Maker) {
    let x = sine(1000.0, 2.0, 0.5);
    let ramp = |n: usize| 0.75 + 0.75 * n as f64 / 88_200.0;
    let mut t = m.tape(60 * RATE as i64);
    t.record(0, 0.0, &x, ramp, WriteModel::Resampled);
    let out = t.play(0.0, x.len(), ramp);
    let e = error_db(&left(&out[2000..86_000]), &left(&x[2000..86_000]));
    assert!(e < -40.0, "round trip error {e:.1} dB");
    let flat = t.play(0.0, 120_000, |_| 1.0);
    // Tape frame 3000 was written when input frame n satisfied 0.75 n + 0.75 n^2 / (2 * 88200) = 3000.
    let (a, b, c): (f64, f64, f64) = (0.75 / (2.0 * 88_200.0), 0.75, -3000.0);
    let n = (-b + (b * b - 4.0 * a * c).sqrt()) / (2.0 * a);
    let expected = 1000.0 / ramp(n as usize);
    let early = peak_freq(&left(&flat[1000..5000]), 900.0, 1500.0, SRD);
    assert!(cents(early, expected).abs() < 10.0, "replay at 1 near frame 3000: {early:.1} Hz, expected {expected:.1}");
    let late = peak_freq(&left(&flat[100_000..110_000]), 400.0, 900.0, SRD);
    assert!(late < 750.0, "replay at 1 near the end should be below the input pitch: {late:.1}");
}

fn slow_record_band_limits_like_tape(m: &Maker) {
    // 15 kHz recorded at half speed cannot fit on the tape; it must not fold into the audio band.
    let mut t = m.tape(60 * RATE as i64);
    t.record(0, 0.0, &sine(15_000.0, 1.0, 0.5), |_| 0.5, WriteModel::Resampled);
    let on_tape: Vec<f32> = (2000..20_000).map(|p| t.frame_at(0, p)[0]).collect();
    assert!(rms(&on_tape) < 0.005, "rms {}", rms(&on_tape));
    let mut n = m.tape(60 * RATE as i64);
    n.record(0, 0.0, &sine(15_000.0, 1.0, 0.5), |_| 0.5, WriteModel::Nearest);
    let naive: Vec<f32> = (2000..20_000).map(|p| n.frame_at(0, p)[0]).collect();
    assert!(rms(&naive) > 0.1, "nearest model should alias, rms {}", rms(&naive));
}

fn fast_read_band_limits_with_sinc(m: &Maker) {
    let t = tape_with(m, &sine(15_000.0, 1.0, 0.5));
    let alias = 44_100.0 - 30_000.0;
    let sinc = tone(&left(&t.play(0.0, 20_000, |_| 2.0)[1000..19_000]), alias, SRD);
    let mut h = tape_with(m, &sine(15_000.0, 1.0, 0.5));
    h.interp = interp::Interp::Hermite;
    let herm = tone(&left(&h.play(0.0, 20_000, |_| 2.0)[1000..19_000]), alias, SRD);
    assert!(db(sinc / 0.5) < -60.0, "sinc alias {:.1} dB", db(sinc / 0.5));
    assert!(db(herm / 0.5) > -20.0, "hermite alias only {:.1} dB", db(herm / 0.5));
}

fn tape_is_stereo_end_to_end(m: &Maker) {
    let x: Vec<Frame> = noise(0.1, 10).iter().map(|f| [f[0], -f[1]]).collect();
    let t = tape_with(m, &x);
    assert_eq!(t.play(0.0, x.len(), |_| 1.0), x);
}

fn four_tracks_record_apart_and_play_together(m: &Maker) {
    let mut t = m.tape(60 * RATE as i64);
    assert_eq!(t.tracks.len(), 4);
    let parts: Vec<Vec<Frame>> = (0..4).map(|k| noise(0.05, 20 + k as u32)).collect();
    for (k, x) in parts.iter().enumerate() {
        t.record(k, 0.0, x, |_| 1.0, WriteModel::Resampled);
    }
    for (k, x) in parts.iter().enumerate() {
        for p in [0, 100, x.len() - 1] {
            assert_eq!(t.frame_at(k, p as i64), x[p], "track {k} frame {p}");
        }
    }
    let n = parts[0].len();
    let sum: Vec<Frame> =
        (0..n).map(|i| parts.iter().fold([0.0; 2], |a, x| [a[0] + x[i][0], a[1] + x[i][1]])).collect();
    let out = t.play(0.0, n, |_| 1.0);
    assert!(out.iter().zip(&sum).all(|(a, b)| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6));
    let before = t.history_len();
    t.record(4, 0.0, &parts[0], |_| 1.0, WriteModel::Resampled);
    assert_eq!(t.history_len(), before, "a fifth track was recorded");
}

fn memory_counts_history_once_per_chunk(m: &Maker) {
    let mut t = m.tape(60 * RATE as i64);
    let x = noise(1.0, 11);
    t.record(0, 0.0, &x, |_| 1.0, WriteModel::Resampled);
    let one = x.len() * 8;
    assert_eq!(t.memory(), (one, one));
    t.record(0, 0.0, &x, |_| 1.0, WriteModel::Resampled);
    assert_eq!(t.memory(), (one, 2 * one));
    t.split(0, 500);
    assert_eq!(t.memory(), (one, 2 * one));
}

fn styles_are_deterministic_and_clean_is_transparent(m: &Maker) {
    let x = sine(440.0, 0.3, 0.4);
    let mut t = tape_with(m, &x);
    assert_eq!(t.play(0.0, x.len(), |_| 1.0), x);
    t.style = Style::WORN;
    let a = t.play(0.0, x.len(), |_| 1.0);
    assert_eq!(a, t.play(0.0, x.len(), |_| 1.0));
    assert_ne!(a, x);
    assert!(a.iter().all(|f| f[0].is_finite() && f[0].abs() < 1.0));
}

on_both_stores!(
    sinc_and_hermite_return_stored_frames_at_integer_positions,
    record_at_one_play_at_two_is_octave_up_and_half_duration,
    record_at_two_play_at_one_is_octave_down_and_double_duration,
    reverse_play_reads_frames_backwards_sample_exact,
    record_in_reverse_then_play_forward_reverses_the_material,
    lift_then_drop_at_same_place_round_trips_sample_exact,
    drop_elsewhere_shifts_the_audio_exactly_and_repeated_drop_advances,
    split_then_join_is_identity,
    join_across_a_gap_renders_the_same_audio,
    undo_restores_after_record_overdub_and_edits,
    overdub_sums_with_what_is_on_tape,
    ramped_record_replayed_with_the_same_ramp_recovers_the_input,
    slow_record_band_limits_like_tape,
    fast_read_band_limits_with_sinc,
    tape_is_stereo_end_to_end,
    four_tracks_record_apart_and_play_together,
    memory_counts_history_once_per_chunk,
    styles_are_deterministic_and_clean_is_transparent,
);

#[test]
fn the_tape_runs_at_44_1_khz() {
    assert_eq!(RATE, 44_100);
    let mut t = Tape::default();
    let second = vec![[0.1f32; 2]; RATE as usize];
    let head = t.record(0, 0.0, &second, |_| 1.0, WriteModel::Resampled);
    assert!((head - 44_100.0).abs() < 1.0, "a second recorded at speed 1 is 44 100 frames of tape: {head}");
    assert!((t.last_end(0) - 44_100).abs() <= 1, "{}", t.last_end(0));
}
