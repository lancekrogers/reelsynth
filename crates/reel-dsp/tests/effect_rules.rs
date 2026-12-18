//! What holds for every one of the effects built from shared parts.

mod fx_common;
use fx_common::*;
use reel_dsp::fx::FxKind::{self, *};
use reel_dsp::fx::{dual_high_hz, dual_low_hz, phaser_hz, plate_seconds};

const KINDS: [FxKind; 6] = [Plate, DualFilter, Codec, SidebandDelay, Phaser, Reducer];

#[test]
fn the_size_of_the_audio_blocks_changes_nothing() {
    for kind in KINDS {
        for p in [[0.4, 0.6, 0.55, 0.7], [0.7, 0.8, 0.9, 1.0]] {
            let input = noise(0.2, 0.5, 44_100.0);
            let whole = run_in(256, kind, 44_100.0, p, &input);
            assert!(whole.iter().any(|f| f[0].abs() > 0.01), "{kind:?} sounds");
            for chunk in [1, 64, 700] {
                assert!(run_in(chunk, kind, 44_100.0, p, &input) == whole, "{kind:?} in blocks of {chunk}");
            }
        }
    }
}

#[test]
fn the_peak_stays_under_twice_full_scale_at_every_corner_of_every_effect() {
    let rate = 44_100.0;
    for kind in KINDS {
        let mut worst = (0.0f32, [0.0; 4], String::new());
        for corner in 0..16u32 {
            let p = [0, 1, 2, 3].map(|b| if corner & (1 << b) != 0 { 1.0 } else { 0.0 });
            let own = match kind {
                Plate => [1.0 / plate_seconds(p[0]), 1.0 / plate_seconds(p[1])],
                DualFilter => [dual_low_hz(p[0]), dual_high_hz(p[3])],
                Phaser => [phaser_hz(p[0]), 0.1 * phaser_hz(p[0])],
                _ => [300.0, 3_000.0],
            };
            let mut inputs: Vec<_> = [own[0], own[1], 25.0, 110.0, 1_000.0]
                .map(|hz| (format!("{hz:.0} Hz"), sine(hz, 1.0, 2.0, rate)))
                .into();
            let loud = noise(2.0, 2.0, rate).iter().map(|f| [2.0 * f[0], 2.0 * f[1]]).collect();
            inputs.push(("noise".into(), loud));
            for (name, input) in inputs {
                let peak = run_in(256, kind, rate, p, &input)
                    .iter()
                    .flatten()
                    .fold(0.0f32, |m, x| if x.is_finite() { m.max(x.abs()) } else { f32::INFINITY });
                if peak > worst.0 {
                    worst = (peak, p, name);
                }
            }
        }
        println!("{kind:?}: loudest {:.2} at {:?} with {}", worst.0, worst.1, worst.2);
        assert!(worst.0 <= 2.0, "{kind:?}: {worst:?}");
    }
}
