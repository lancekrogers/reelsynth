mod fx_common;
use fx_common::*;
use reel_dsp::Frame;
use reel_dsp::analysis::{db, peak_freq, tone};
use reel_dsp::fx::FxKind::SidebandDelay;
use reel_dsp::fx::{delay_seconds, shift_hz, sideband_feedback};

const DELAY: f32 = 0.25;

fn seconds(v: f32) -> f32 {
    delay_seconds(v, None).0
}

/// A tenth of a second of `hz`, faded at both ends, then silence.
fn blip(hz: f32, rate: f32) -> Vec<Frame> {
    let n = at(0.1, rate);
    let mut x = sine(hz, 0.5, 1.3, rate);
    for (i, f) in x.iter_mut().enumerate() {
        let w = if i < n { (std::f32::consts::PI * i as f32 / n as f32).sin().powi(2) } else { 0.0 };
        *f = [f[0] * w, f[1] * w];
    }
    x
}

/// The `n`th repeat of a blip of 1 kHz moved by `shift` Hz.
fn repeat(rate: f32, n: usize, shift: f32, feedback: f32, sideband: f32) -> Vec<f32> {
    let p = [value_of(shift_hz, shift), value_of(seconds, DELAY), feedback, sideband];
    let out = run(SidebandDelay, rate, p, &blip(1_000.0, rate));
    let from = at(n as f32 * DELAY, rate);
    out[from..from + at(0.1, rate)].to_vec()
}

#[test]
fn every_repeat_is_the_same_number_of_hz_further_along() {
    for rate in RATES {
        for (sideband, way) in [(1.0, 1.0), (0.0, -1.0)] {
            for n in 1..=4 {
                let x = repeat(rate, n, 60.0, 0.9, sideband);
                let want = 1_000.0 + way * 60.0 * n as f64;
                let got = peak_freq(&x, 500.0, 1_500.0, rate as f64);
                println!("{rate} Hz, sideband {sideband}: repeat {n} at {got:.1} Hz");
                assert!((got - want).abs() < 1.0, "repeat {n}: {got:.1} Hz, not {want}");
            }
        }
    }
}

#[test]
fn sideband_goes_from_down_through_both_to_up() {
    for rate in RATES {
        let sides = |s: f32| {
            let x = repeat(rate, 1, 200.0, 0.0, s);
            [800.0, 1_200.0].map(|hz| tone(&x, hz, rate as f64))
        };
        let (down, both, up) = (sides(0.0), sides(0.5), sides(1.0));
        let ratios = [down, both, up].map(|[a, b]| db(b / a));
        println!("{rate} Hz: up against down {ratios:.1?} dB");
        assert!(ratios[0] < -40.0 && ratios[1].abs() < 0.5 && ratios[2] > 40.0, "{ratios:?}");
    }
}

#[test]
fn delay_sets_when_the_repeat_comes_and_feedback_how_loud_the_next_is() {
    for rate in RATES {
        for v in [0.2, 0.5, 0.8] {
            let want = seconds(v);
            let x = run(SidebandDelay, rate, [0.0, v, 0.0, 1.0], &impulse(want + 0.1, rate));
            let late = at(0.005, rate);
            let (i, _) = x[late..]
                .iter()
                .enumerate()
                .fold((0, 0.0f32), |b, (i, v)| if v.abs() > b.1 { (i, v.abs()) } else { b });
            let got = (i + late) as f32 / rate;
            println!("{rate} Hz, delay {v}: {:.2} ms, set {:.2} ms", 1e3 * got, 1e3 * want);
            assert!((got - want).abs() < 0.0005, "{got} s, set {want} s");
        }
        for feedback in [0.4, 0.8] {
            let level = |n| {
                let x = repeat(rate, n, 60.0, feedback, 1.0);
                tone(&x, 1_000.0 + 60.0 * n as f64, rate as f64)
            };
            let fall = db(level(2) / level(1));
            let want = db(sideband_feedback(feedback) as f64);
            assert!((fall - want).abs() < 0.3, "{fall:.2} dB a repeat, set {want:.2}");
        }
    }
}

#[test]
fn no_shift_is_a_plain_echo() {
    let x = repeat(44_100.0, 3, 0.0, 0.9, 1.0);
    let got = peak_freq(&x, 900.0, 1_100.0, 44_100.0);
    assert!((got - 1_000.0).abs() < 0.5, "{got}");
}

#[test]
fn low_notes_move_one_way_too() {
    for rate in RATES {
        for hz in [30.0, 60.0, 120.0] {
            let p = [value_of(shift_hz, 200.0), value_of(seconds, 0.05), 0.0, 1.0];
            let out = run(SidebandDelay, rate, p, &sine(hz, 0.5, 2.0, rate));
            let tail = &out[at(1.0, rate)..];
            let [up, down] = [200.0 + hz as f64, 200.0 - hz as f64].map(|f| tone(tail, f, rate as f64));
            println!("{rate} Hz: {hz} Hz goes up {:.1} dB over down", db(up / down));
            assert!(db(up / down) > 30.0, "{hz} Hz: {:.1} dB", db(up / down));
        }
    }
}
