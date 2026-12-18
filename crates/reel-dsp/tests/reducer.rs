mod fx_common;
use fx_common::*;
use reel_dsp::analysis::{db, rms, tone};
use reel_dsp::fx::FxKind::Reducer;
use reel_dsp::fx::{REDUCER_MODELS, reducer_bits, reducer_hz, reducer_model};

/// The middle of state `i` of `n`.
fn pick(i: usize, n: usize) -> f32 {
    (i as f32 + 0.5) / n as f32
}

fn bits(b: usize) -> f32 {
    pick(b - 1, 16)
}

fn model(name: &str) -> f32 {
    pick(REDUCER_MODELS.iter().position(|m| *m == name).unwrap(), REDUCER_MODELS.len())
}

#[test]
fn rate_is_how_often_the_sound_is_sampled_again() {
    for rate in RATES {
        for v in [0.0, 0.3, 0.7, 1.0] {
            let want = reducer_hz(v, rate);
            let out = run(Reducer, rate, [v, 1.0, 0.0, 1.0], &noise(2.0, 2.0, rate));
            let steps = out.windows(2).filter(|w| (w[0] - w[1]).abs() > 1e-4).count() as f32 / 2.0;
            println!("{rate} Hz, rate {v}: {steps:.0} new samples a second, set {want:.0}");
            assert!((steps - want).abs() < 0.005 * want + 2.0, "{steps} a second, set {want}");
        }
    }
}

fn error(rate: f32, p: [f32; 4], hz: f32, level: f32) -> f64 {
    let x = run(Reducer, rate, p, &sine(hz, level, 1.5, rate));
    let tail = &x[at(0.5, rate)..];
    let a = tone(tail, hz as f64, rate as f64);
    db((rms(tail).powi(2) / (a * a / 2.0) - 1.0).max(1e-14).sqrt())
}

#[test]
fn each_bit_lowers_the_error_by_6_db_at_any_level() {
    for rate in RATES {
        for b in [4, 6, 8, 10] {
            for level in [0.9, 0.05] {
                let got = error(rate, [1.0, bits(b), 0.0, 1.0], 997.0, level);
                let want = -(6.02 * b as f64 + 1.76);
                println!("{rate} Hz, {b} bits at {level}: error {got:.1} dB, ideal {want:.1}");
                assert!((got - want).abs() < 2.0, "{b} bits: {got:.1} dB, ideal {want:.1}");
            }
        }
    }
    assert_eq!([0.0, 1.0].map(reducer_bits), [1, 16]);
    assert_eq!([0.0, 0.3, 0.6, 1.0].map(reducer_model), [0, 1, 2, 3]);
}

#[test]
fn one_bit_is_still_heard_at_the_level_it_came_in_at() {
    for level in [0.8, 0.02] {
        let input = sine(200.0, level, 1.0, 44_100.0);
        let out = run(Reducer, 44_100.0, [1.0, 0.0, 0.0, 1.0], &input);
        let change = db(rms(&out) / (level as f64 / 2f64.sqrt()));
        assert!(change.abs() < 3.5, "{change:.1} dB at {level}");
    }
}

#[test]
fn the_smooth_model_filters_the_images_the_plain_one_leaves() {
    for rate in RATES {
        let v = value_of(|v| reducer_hz(v, rate), 6_000.0);
        let image = |m: &str| {
            let x = run(Reducer, rate, [v, 1.0, model(m), 1.0], &sine(1_000.0, 0.5, 1.5, rate));
            let tail = &x[at(0.5, rate)..];
            db(tone(tail, 5_000.0, rate as f64) / tone(tail, 1_000.0, rate as f64))
        };
        let (plain, smooth) = (image("plain"), image("smooth"));
        println!("{rate} Hz: image at 5 kHz {plain:.1} dB plain, {smooth:.1} dB smooth");
        assert!((plain + 14.0).abs() < 1.0 && smooth < plain - 15.0, "{plain:.1} {smooth:.1}");
    }
}

#[test]
fn the_curved_model_keeps_quiet_detail_and_the_wrapped_one_folds_the_peaks_over() {
    let rate = 44_100.0;
    let mut falling = sine(500.0, 0.9, 0.5, rate);
    let from = at(0.1, rate);
    falling[from..].iter_mut().for_each(|f| *f = f.map(|x| 0.02 * x));
    let quiet = |m: &str| {
        let x = run(Reducer, rate, [1.0, bits(5), model(m), 1.0], &falling);
        tone(&x[from + 100..from + 8_000], 500.0, rate as f64)
    };
    let (plain, curved) = (quiet("plain"), quiet("curved"));
    println!("a quiet tone after a loud one, 5 bits: {plain:.4} plain, {curved:.4} curved");
    assert!(plain < 1e-3 && curved > 0.01);
    let jump = |m: &str| {
        let x = run(Reducer, rate, [1.0, 1.0, model(m), 1.0], &sine(200.0, 0.9, 0.3, rate));
        x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
    };
    let (plain, wrapped) = (jump("plain"), jump("wrapped"));
    println!("largest step {plain:.2} plain, {wrapped:.2} wrapped");
    assert!(plain < 0.05 && wrapped > 1.5);
}

#[test]
fn reducer_mix_runs_from_the_dry_sound_to_the_reduced_one() {
    let input = sine(500.0, 0.5, 0.2, 44_100.0);
    let at_mix = |m: f32| run_in(256, Reducer, 44_100.0, [0.4, bits(3), 0.0, m], &input);
    assert_eq!(at_mix(0.0), input);
    let (half, wet) = (at_mix(0.5), at_mix(1.0));
    let off = (0..input.len()).map(|i| (half[i][0] - 0.5 * (input[i][0] + wet[i][0])).abs()).fold(0.0, f32::max);
    assert!(off < 1e-3, "{off}");
}
