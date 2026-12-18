mod fx_common;
use fx_common::*;
use reel_dsp::analysis::{db, peak_freq, rms, tone};
use reel_dsp::fx::FxKind::Codec;
use reel_dsp::fx::{DATA_HZ, baud_rate, codec_band, codec_bits, codec_loss};

#[test]
fn tone_moves_the_band_the_line_carries() {
    for rate in RATES {
        for t in [0.0, 0.5, 1.0] {
            let [low, high] = codec_band(t);
            let level = |hz: f32| gain(Codec, rate, [t, 0.0, 1.0, 0.0], hz, 0.3);
            let middle = level((low * high).sqrt());
            let at_edges = [level(low) - middle, level(high.min(4_000.0)) - middle];
            let outside = [level(low / 4.0) - middle, level(2.0 * high) - middle];
            println!(
                "{rate} Hz, tone {t}: {low:.0} to {high:.0} Hz; edges {at_edges:.1?} dB, outside {outside:.1?} dB"
            );
            assert!((-4.5..-1.5).contains(&at_edges[0]), "{at_edges:?}");
            assert!((-11.0..0.5).contains(&at_edges[1]), "{at_edges:?}");
            assert!(outside.iter().all(|o| *o < -20.0), "{outside:?}");
        }
    }
}

#[test]
fn baud_sets_how_many_symbols_a_second_are_sent() {
    for rate in RATES {
        for baud in [2_400.0, 3_000.0, 4_000.0] {
            let v = value_of(baud_rate, baud);
            let out = run(Codec, rate, [0.5, 0.0, v, 0.0], &sine(700.0, 0.5, 1.5, rate));
            let tail = &out[at(0.5, rate)..at(0.6, rate)];
            let image = peak_freq(tail, 1_200.0, 3_400.0, rate as f64);
            println!("{rate} Hz, {baud} baud: 700 Hz comes back at {image:.1} Hz too");
            assert!((image - (baud as f64 - 700.0)).abs() < 3.0, "{image}");
        }
    }
}

/// The steady error in dB against a sine sent down the line.
fn error(rate: f32, degradation: f32) -> f64 {
    let out = run(Codec, rate, [0.5, degradation, 1.0, 0.0], &sine(617.3, 0.5, 1.5, rate));
    let tail = &out[at(0.5, rate)..];
    let a = tone(tail, 617.3, rate as f64);
    db((rms(tail).powi(2) / (a * a / 2.0) - 1.0).max(1e-12).sqrt())
}

#[test]
fn degradation_first_leaves_fewer_levels() {
    for rate in RATES {
        let e: Vec<f64> = [0.0, 0.25, 0.5].iter().map(|&d| error(rate, d)).collect();
        println!("{rate} Hz: error {e:.1?} dB at 8, 6.5 and 5 bits");
        assert!(e[0] < -28.0 && e.windows(2).all(|w| w[1] > w[0] + 1.0) && e[2] > e[0] + 6.0, "{e:?}");
    }
    assert_eq!([0.0, 1.0].map(codec_bits), [8.0, 2.0]);
}

#[test]
fn degradation_then_loses_pieces_and_fills_each_with_the_one_before() {
    for rate in RATES {
        let lost = |d: f32| {
            let out = run(Codec, rate, [0.5, d, 1.0, 0.0], &noise(10.0, 10.0, rate));
            let n = at(0.02, rate);
            let same = |i: usize| {
                let (a, b) = (&out[i - n..i], &out[i..i + n]);
                let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
                dot as f64 / (n as f64 * rms(a) * rms(b)) > 0.7
            };
            let offset = n - SETTLE % n;
            let pieces: Vec<bool> = (1..480).map(|k| same(offset + k * n)).collect();
            pieces.iter().filter(|s| **s).count() as f32 / pieces.len() as f32
        };
        let got = [0.5, 0.75, 1.0].map(lost);
        println!("{rate} Hz: pieces repeated {got:.2?}, set {:.2?}", [0.5, 0.75, 1.0].map(codec_loss));
        assert!(got[0] < 0.01);
        assert!((got[1] - codec_loss(0.75)).abs() < 0.06 && (got[2] - codec_loss(1.0)).abs() < 0.07, "{got:?}");
    }
}

#[test]
fn telemetry_sends_two_data_tones_while_there_is_sound() {
    for rate in RATES {
        let run_at = |t: f32| run(Codec, rate, [0.5, 0.0, 1.0, t], &sine(500.0, 0.5, 2.0, rate));
        let data = |x: &[f32]| DATA_HZ.map(|hz| rms(&band(&x[at(0.5, rate)..], hz as f64, rate as f64)));
        let (off, on) = (data(&run_at(0.0)), data(&run_at(1.0)));
        println!("{rate} Hz: data bands {off:.4?} off, {on:.4?} on");
        assert!((0..2).all(|i| on[i] > 0.05 && on[i] > 10.0 * off[i]), "{off:?} {on:?}");
        let mut stopped = sine(500.0, 0.5, 1.0, rate);
        stopped.resize(at(2.0, rate), [0.0; 2]);
        let after = rms(&run(Codec, rate, [0.5, 0.0, 1.0, 1.0], &stopped)[at(1.6, rate)..]);
        assert!(after < 1e-3, "the data stops with the sound: {after:e}");
        let silent = run(Codec, rate, [0.5, 0.0, 1.0, 1.0], &vec![[0.0; 2]; at(1.0, rate)]);
        assert!(rms(&silent) < 1e-4, "no data in silence: {:e}", rms(&silent));
    }
}

/// The level around `hz`, 10 ms at a time.
fn band(x: &[f32], hz: f64, rate: f64) -> Vec<f32> {
    x.chunks_exact((0.01 * rate) as usize).map(|c| tone(c, hz, rate) as f32).collect()
}
