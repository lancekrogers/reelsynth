mod fx_common;
use fx_common::*;
use reel_dsp::analysis::{db, tone};
use reel_dsp::fx::FxKind::DualFilter as Kind;
use reel_dsp::fx::{DualFilter, dual_high_hz, dual_low_hz, dual_octaves, dual_response_db};

fn values(low: f32, high: f32) -> [f32; 2] {
    [value_of(dual_low_hz, low), value_of(dual_high_hz, high)]
}

#[test]
fn each_frequency_has_its_own_peak_which_feedback_raises() {
    let (low, high) = (150.0, 3_000.0);
    let [l, h] = values(low, high);
    for rate in RATES {
        for feedback in [0.0, 0.5, 1.0] {
            for hz in [40.0, 75.0, low, 700.0, high, 6_000.0] {
                let got = gain(Kind, rate, [l, 0.0, feedback, h], hz, 1e-4);
                let want = dual_response_db(hz, low, high, feedback) as f64;
                println!("{rate} Hz, feedback {feedback}: {got:+.1} dB at {hz} Hz, drawn {want:+.1}");
                assert!((got - want).abs() < 1.2, "{got:.2} dB at {hz} Hz, drawn {want:.2}");
            }
        }
        let over = |hz: f32, f: f32| {
            gain(Kind, rate, [l, 0.0, f, h], hz, 1e-4) - gain(Kind, rate, [l, 0.0, f, h], 700.0, 1e-4)
        };
        assert!(over(low, 1.0) > 18.0 && over(high, 1.0) > 18.0, "both peaks stand up at full feedback");
        assert!(over(low, 0.0) < 0.0 && over(high, 0.0) < 0.0, "no peaks at none");
    }
}

#[test]
fn a_loud_sound_lifts_both_filters_by_the_follow_and_lets_them_back() {
    for rate in RATES {
        for follow in [0.0, 0.5, 1.0] {
            let mut d = DualFilter::new(rate);
            let [l, h] = values(100.0, 800.0);
            d.set([l, follow, 0.3, h]);
            let lift = |d: &DualFilter| [d.frequencies()[0] / 100.0, d.frequencies()[1] / 800.0].map(f32::log2);
            d.process(&mut sine(400.0, 0.8, 0.5, rate));
            let loud = lift(&d);
            let want = dual_octaves(follow);
            println!("{rate} Hz, follow {follow}: up {loud:.2?} octaves, set {want}");
            assert!(loud.iter().all(|o| (o - want).abs() < 0.02), "{loud:?} octaves, set {want}");
            d.process(&mut vec![[0.0; 2]; at(1.5, rate)]);
            assert!(lift(&d).iter().all(|o| o.abs() < 0.02), "back at rest: {:?}", lift(&d));
        }
    }
}

#[test]
fn feedback_also_pushes_a_loud_sound_into_distortion() {
    let [l, h] = values(40.0, 12_000.0);
    let third = |feedback: f32| {
        let out = run(Kind, 44_100.0, [l, 0.0, feedback, h], &sine(300.0, 0.5, 1.0, 44_100.0));
        db(tone(&out[22_050..], 900.0, 44_100.0) / tone(&out[22_050..], 300.0, 44_100.0))
    };
    let (none, full) = (third(0.0), third(1.0));
    println!("third harmonic {none:.1} dB at no feedback, {full:.1} dB at full");
    assert!(full > none + 10.0 && full > -20.0);
}
