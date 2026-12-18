//! The tuner against tones whose pitch is known, in cents, and against what is not a note.

use reel_dsp::tuner::{Pitch, pitch, window};
use std::f64::consts::TAU;

const RATES: [f64; 3] = [44_100.0, 48_000.0, 96_000.0];

fn sound(hz: f64, rate: f64, partials: &[(f64, f64)], start: f64) -> Vec<f32> {
    (0..window(rate))
        .map(|i| {
            let t = i as f64 / rate + start;
            partials
                .iter()
                .filter(|p| p.0 * hz < 0.45 * rate)
                .map(|(h, a)| a * (TAU * h * hz * t + 0.7 * h).sin())
                .sum::<f64>() as f32
        })
        .collect()
}

struct Noise(u64);

impl Noise {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}

/// The largest error in cents over every key from `low` to `high`, each in tune, a third of a
/// semitone sharp and a fifth flat.
fn worst(low: i32, high: i32, partials: &[(f64, f64)]) -> f64 {
    let mut worst = 0.0f64;
    for rate in RATES {
        for note in low..=high {
            for off in [0.0, 33.0, -20.0] {
                let hz = 440.0 * 2f64.powf((note as f64 - 69.0 + off / 100.0) / 12.0);
                let x = sound(hz, rate, partials, note as f64 * 0.013);
                let got = pitch(&x, rate).unwrap_or_else(|| panic!("{hz:.2} Hz at {rate} is a note"));
                assert_eq!(got.note, note, "{hz:.2} Hz at {rate}: {got:?}");
                worst = worst.max((got.cents - off).abs());
            }
        }
    }
    worst
}

#[test]
fn the_tuner_reads_plain_tones_within_a_twentieth_of_a_cent() {
    let w = worst(23, 107, &[(1.0, 0.3)]);
    println!("plain tones, B0 to B7: {w:.4} cents at most");
    assert!(w < 0.05, "{w:.4} cents");
}

#[test]
fn the_tuner_reads_rich_tones_and_ones_with_a_weak_fundamental() {
    let saw: Vec<(f64, f64)> = (1..=30).map(|h| (h as f64, 0.2 / h as f64)).collect();
    let weak = [(1.0, 0.02), (2.0, 0.3), (3.0, 0.2), (4.0, 0.15), (5.0, 0.1)];
    let none = [(2.0, 0.3), (3.0, 0.2), (4.0, 0.15), (5.0, 0.1)];
    for (name, partials, high) in [("saw", &saw[..], 100), ("weak", &weak[..], 88), ("missing", &none[..], 88)] {
        let w = worst(23, high, partials);
        println!("{name}: {w:.4} cents at most");
        assert!(w < 0.1, "{name}: {w:.4} cents");
    }
}

#[test]
fn the_tuner_reads_a_string_with_hiss_and_hum_under_it() {
    let mut noise = Noise(77);
    for (note, open) in [(28, "E1"), (40, "E2"), (45, "A2"), (50, "D3"), (55, "G3"), (59, "B3"), (64, "E4")] {
        let hz = 440.0 * 2f64.powf((note as f64 - 69.0) / 12.0);
        let rate = 48_000.0;
        let x: Vec<f32> = (0..window(rate))
            .map(|i| {
                let t = i as f64 / rate;
                let string: f64 = (1..=12)
                    .map(|h| 0.2 / h as f64 * (-t * (1.0 + h as f64)).exp() * (TAU * h as f64 * hz * t).sin())
                    .sum();
                (string + 0.006 * noise.next() + 0.002 * (TAU * 50.0 * t).sin()) as f32
            })
            .collect();
        let got = pitch(&x, rate).unwrap_or_else(|| panic!("{open} is a note"));
        assert_eq!(got.note, note, "{open}: {got:?}");
        assert!(got.cents.abs() < 1.0, "{open}: {:.3} cents", got.cents);
    }
}

#[test]
fn the_tuner_says_nothing_for_silence_noise_or_too_little_sound() {
    for rate in RATES {
        let n = window(rate);
        assert_eq!(pitch(&vec![0.0; n], rate), None, "silence");
        assert_eq!(pitch(&vec![0.4; n], rate), None, "a level that never moves");
        let quiet = sound(440.0, rate, &[(1.0, 1e-4)], 0.0);
        assert_eq!(pitch(&quiet, rate), None, "far too quiet");
        for seed in 1..40 {
            let mut noise = Noise(seed * 7919);
            let white: Vec<f32> = (0..n).map(|_| 0.3 * noise.next() as f32).collect();
            assert_eq!(pitch(&white, rate), None, "white noise, seed {seed}");
            let mut low = 0.0;
            let dark: Vec<f32> = (0..n)
                .map(|_| {
                    low += 0.05 * (noise.next() - low);
                    low as f32
                })
                .collect();
            assert_eq!(pitch(&dark, rate), None, "dark noise, seed {seed}");
        }
        assert_eq!(pitch(&[0.1; 64], rate), None, "too short");
        assert_eq!(pitch(&[], rate), None);
        assert_eq!(pitch(&vec![f32::NAN; n], rate), None);
    }
}

#[test]
fn a_pitch_is_named_by_its_nearest_key() {
    let p = Pitch::of(440.0);
    assert_eq!((p.note, p.cents.abs() < 1e-9), (69, true));
    let p = Pitch::of(440.0 * 2f64.powf(0.6 / 12.0));
    assert!(p.note == 70 && (p.cents + 40.0).abs() < 1e-6, "{p:?}");
}
