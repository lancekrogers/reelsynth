mod fx_common;
use fx_common::*;
use reel_dsp::analysis::{db, decay_time, rms};
use reel_dsp::fx::FxKind::Plate;
use reel_dsp::fx::{plate_feedback, plate_seconds};

#[test]
fn each_size_sets_one_echo_and_feedback_adds_their_sums() {
    let sizes = [0.010, 0.023].map(|s| value_of(plate_seconds, s));
    for rate in RATES {
        let near = |x: &[f32], t: f32| {
            let i = at(t, rate);
            x[i - 3..i + 8].iter().fold(0.0f32, |m, v| m.max(v.abs()))
        };
        let bare = run(Plate, rate, [sizes[0], sizes[1], 0.0, 1.0], &impulse(0.1, rate));
        let loud: Vec<f32> = (0..bare.len()).filter(|&i| bare[i].abs() > 0.1).map(|i| 1e3 * i as f32 / rate).collect();
        println!("{rate} Hz, no feedback: echoes at {loud:.2?} ms");
        assert!(loud.iter().all(|t| (t - 10.0).abs() < 0.1 || (t - 23.0).abs() < 0.1), "{loud:?}");
        assert!(near(&bare, 0.010) > 0.2 && near(&bare, 0.023) > 0.2);
        let fed = run(Plate, rate, [sizes[0], sizes[1], 0.8, 1.0], &impulse(0.1, rate));
        for t in [0.020, 0.033, 0.046] {
            assert!(near(&bare, t) < 0.005, "nothing at {t} s without feedback: {}", near(&bare, t));
            assert!(near(&fed, t) > 0.03, "an echo at {t} s with it: {}", near(&fed, t));
        }
    }
}

#[test]
fn feedback_sets_how_long_the_plate_rings() {
    for rate in RATES {
        let mut last = 0.0;
        for z in [0.3, 0.6, 0.9] {
            let size = 0.02;
            let v = value_of(plate_seconds, size);
            let x = run(Plate, rate, [v, v, z, 1.0], &noise(0.2, 4.0, rate));
            let fall = decay_time(&x, at(0.2, rate), 30.0, rate as f64).expect("falls 30 dB");
            let want = (size * 1.035 * 1.5 / -plate_feedback(z).log10()) as f64;
            println!(
                "{rate} Hz, feedback {z}: 30 dB in {:.0} ms, from the size and feedback {:.0} ms",
                1e3 * fall,
                1e3 * want
            );
            assert!((fall - want).abs() < 0.3 * want + 0.02, "{fall:.3} s against {want:.3} s");
            assert!(fall > 1.5 * last);
            last = fall;
        }
    }
}

#[test]
fn plate_mix_runs_from_the_dry_sound_to_the_plate_alone() {
    let rate = 44_100.0;
    let input = noise(0.3, 0.3, rate);
    assert_eq!(run_in(256, Plate, rate, [0.5, 0.6, 0.5, 0.0], &input), input);
    let v = value_of(plate_seconds, 0.05);
    let before = |mix: f32| rms(&run(Plate, rate, [v, v, 0.5, mix], &input)[..at(0.045, rate)]);
    assert!(before(1.0) < 1e-4, "the plate alone is silent until a wave has crossed it");
    let half = db(before(0.5) / before(0.0));
    assert!((half + 6.02).abs() < 0.1, "{half:.2} dB");
}
