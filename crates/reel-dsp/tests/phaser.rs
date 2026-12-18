mod fx_common;
use fx_common::*;
use reel_dsp::analysis::rms;
use reel_dsp::fx::FxKind::Phaser;
use reel_dsp::fx::{phaser_hz, phaser_octaves, phaser_response_db, phaser_speed};

const NOTCH: f32 = 800.0;

fn value() -> f32 {
    value_of(phaser_hz, NOTCH)
}

#[test]
fn three_notches_sit_around_the_frequency_and_feedback_sharpens_the_peaks_between() {
    let spread = (5.0 * std::f32::consts::PI / 12.0).tan();
    for rate in RATES {
        for feedback in [0.0, 0.5, 1.0] {
            let level = |hz: f32| gain(Phaser, rate, [value(), feedback, 0.0, 0.0], hz, 0.1);
            for notch in [NOTCH / spread, NOTCH, NOTCH * spread] {
                let warped =
                    rate / std::f32::consts::PI * ((std::f32::consts::PI * NOTCH / rate).tan() * notch / NOTCH).atan();
                let got = level(warped);
                println!("{rate} Hz, feedback {feedback}: {got:.1} dB at {warped:.0} Hz");
                assert!(got < -80.0, "a notch at {warped:.0} Hz: {got:.1} dB");
            }
            for hz in [100.0, 300.0, 500.0, 1_100.0, 1_400.0] {
                let (got, want) = (level(hz), phaser_response_db(hz, NOTCH, feedback) as f64);
                assert!((got - want).abs() < 0.8, "{got:.2} dB at {hz} Hz, drawn {want:.2}");
            }
        }
        let peak = NOTCH * (std::f32::consts::PI / 6.0).tan();
        let over = |f: f32| {
            let p = [value(), f, 0.0, 0.0];
            gain(Phaser, rate, p, peak, 0.1) - gain(Phaser, rate, p, 0.8 * peak, 0.1)
        };
        assert!(over(1.0) > over(0.0) + 6.0, "peak {:.1} dB over its skirt, {:.1} at none", over(1.0), over(0.0));
    }
}

/// The level of a tone at `hz`, every 5 ms for four seconds.
fn levels(rate: f32, p: [f32; 4], hz: f32) -> Vec<f64> {
    let out = run(Phaser, rate, p, &sine(hz, 0.5, 4.0, rate));
    out.chunks_exact(at(0.005, rate)).map(rms).collect()
}

#[test]
fn the_notches_pass_the_frequency_twice_a_sweep_at_the_speed_set() {
    for rate in RATES {
        for hz in [0.5, 2.0, 4.0] {
            let depth = 0.25;
            let l = levels(rate, [value(), 0.0, value_of(phaser_speed, hz), depth], NOTCH);
            let top = l.iter().fold(0.0f64, |a, b| a.max(*b));
            let below: Vec<bool> = l.iter().map(|x| *x < 0.35 * top).collect();
            let passes = below.windows(2).filter(|w| !w[0] && w[1]).count() as f32;
            println!("{rate} Hz, {hz} sweeps a second: {passes} passes in 4 s");
            assert!((passes - 8.0 * hz).abs() <= 1.0, "{passes} passes");
        }
    }
}

#[test]
fn depth_is_how_far_the_notches_swing() {
    for rate in RATES {
        for depth in [0.1, 0.25] {
            let reach = phaser_octaves(depth);
            let quietest = |octaves: f32| {
                let l = levels(rate, [value(), 0.0, value_of(phaser_speed, 1.0), depth], NOTCH * octaves.exp2());
                20.0 * (l.iter().fold(f64::MAX, |a, b| a.min(*b)) / 0.354).log10()
            };
            for way in [-1.0, 1.0] {
                let (inside, outside) = (quietest(way * 0.95 * reach), quietest(way * (reach + 0.4)));
                println!("{rate} Hz, depth {depth}: {inside:.1} dB inside, {outside:.1} dB past it");
                assert!(inside < -22.0 && outside > -16.0, "{inside:.1} {outside:.1}");
            }
        }
    }
}
