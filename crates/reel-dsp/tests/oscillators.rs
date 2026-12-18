//! What each value of the stacked, shaped, pulse, spectral and bit-pattern engines does,
//! measured on a held note.

use reel_dsp::analysis::{cents, db, harmonic_centroid, max_step, peak, peak_freq, rms, tone};
use reel_dsp::measure::demo_settings;
use reel_dsp::shaper::{Beside, MAX_DETUNE_CENTS, OCTAVES, beside};
use reel_dsp::spectral::LENGTHS;
use reel_dsp::stack::{MAX_ENTRY, MAX_WANDER_CENTS, MAX_WAVES, stack_spread, wave_cents};
use reel_dsp::{Env, Kind, Params, Play, PlayMode, SR, Synth, bits, note_hz, pulse_pair, spectral};

const SRD: f64 = SR as f64;
const A4: u8 = 69;
const A2: u8 = 45;

fn synth(kind: Kind, p: Params) -> Synth {
    Synth::new(kind, p, Env { attack: 0.0, decay: 0.1, sustain: 1.0, release: 0.1 }, SR)
}

/// A held note from its start.
fn note(kind: Kind, p: Params, note: u8, secs: f32) -> Vec<f32> {
    let mut s = synth(kind, p);
    s.note_on(note, 1.0);
    let mut out = vec![0.0; (secs * SR) as usize];
    s.render(&mut out);
    out
}

/// A held note once it has settled, after a quarter second.
fn held(kind: Kind, p: Params, n: u8, secs: f32) -> Vec<f32> {
    note(kind, p, n, secs + 0.25).split_off((0.25 * SR) as usize)
}

fn hz(n: u8) -> f64 {
    note_hz(n as f32) as f64
}

/// The level of `f` against `reference`, in dB.
fn against(x: &[f32], f: f64, reference: f64) -> f64 {
    db(tone(x, f, SRD) / tone(x, reference, SRD))
}

/// The value that puts state `i` of `n` on an encoder.
fn at(i: usize, n: usize) -> f32 {
    (i as f32 + 0.5) / n as f32
}

#[test]
fn every_oscillator_engine_plays_a4_within_a_cent_of_440_hz() {
    for kind in [Kind::Stack, Kind::Shaper, Kind::PulsePair, Kind::Spectral, Kind::Bits] {
        let x = held(kind, demo_settings(kind)[0].params, A4, 1.0);
        let c = cents(peak_freq(&x, 436.0, 444.0, SRD), 440.0);
        assert!(c.abs() < 1.0, "{}: {c:.2} cents off", kind.name());
    }
}

#[test]
fn the_wave_stack_plays_one_to_six_waves_across_its_spread() {
    let f0 = hz(A4);
    for n in 1..=MAX_WAVES {
        let x = held(Kind::Stack, [at(n - 1, MAX_WAVES), 0.0, 1.0, 0.0], A4, 4.0);
        let level = |cents: f64| tone(&x, f0 * 2f64.powf(cents / 1200.0), SRD);
        let waves: Vec<f64> = (0..n).map(|k| level(wave_cents(k, n, stack_spread(1.0)))).collect();
        let top = waves.iter().copied().fold(0.0, f64::max);
        assert!(waves.iter().all(|w| db(w / top) > -2.0), "{n} waves, all alike: {waves:?}");
        let outside = [-70.0, 70.0].map(|c| db(level(c) / top));
        assert!(outside.iter().all(|d| *d < -30.0), "{n} waves: nothing past the spread, {outside:?}");
        if n > 1 {
            let gap = wave_cents(1, n, stack_spread(1.0)) - wave_cents(0, n, stack_spread(1.0));
            let between = level(wave_cents(0, n, stack_spread(1.0)) + gap / 2.0);
            assert!(db(between / top) < -20.0, "{n} waves: {:.1} dB between two of them", db(between / top));
        }
    }
}

#[test]
fn spread_sets_the_distance_between_the_lowest_and_highest_wave() {
    for v in [0.5f32, 1.0] {
        let x = held(Kind::Stack, [at(1, MAX_WAVES), 0.0, v, 0.0], A4, 4.0);
        let half = stack_spread(v) / 2.0;
        let near = |c: f64| {
            let f = 440.0 * 2f64.powf(c / 1200.0);
            peak_freq(&x, f * 0.998, f * 1.002, SRD)
        };
        let spread = cents(near(half), near(-half));
        assert!((spread - stack_spread(v)).abs() < 0.5, "spread {v}: {spread:.2} cents apart");
    }
}

#[test]
fn the_wave_envelope_brings_the_waves_in_one_after_another() {
    let x = note(Kind::Stack, [at(2, MAX_WAVES), 1.0, 1.0, 0.0], A4 + 12, 2.0);
    let f0 = hz(A4 + 12);
    let levels = |from: f64, to: f64| {
        let s = &x[(from * SRD) as usize..(to * SRD) as usize];
        [0, 1, 2].map(|k| tone(s, f0 * 2f64.powf(wave_cents(k, 3, stack_spread(1.0)) / 1200.0), SRD))
    };
    let early = levels(0.15 * MAX_ENTRY, 0.85 * MAX_ENTRY);
    let half = db(early[1] / early[0]);
    assert!((half + 6.0).abs() < 1.5, "halfway in, the second wave is at half: {half:.1} dB");
    assert!(db(early[2] / early[0]) < -25.0, "the third has not started: {:.1} dB", db(early[2] / early[0]));
    let late = levels(1.3, 2.0);
    assert!(late.iter().all(|l| db(l / late[0]).abs() < 1.0), "all in after both entries: {late:?}");
}

#[test]
fn striking_again_brings_the_waves_in_again_without_a_click() {
    let p = [at(2, MAX_WAVES), 1.0, 1.0, 0.0];
    let mut s = synth(Kind::Stack, p);
    s.set_play(Play { mode: PlayMode::Mono, ..Play::default() });
    let mut x = vec![0.0; (4.0 * SRD) as usize];
    let struck = (2.0 * SRD) as usize;
    s.note_on(81, 1.0);
    s.render(&mut x[..struck]);
    s.note_on(81, 1.0);
    s.render(&mut x[struck..]);
    let third = |from: f64| {
        let y = &x[(from * SRD) as usize..((from + 0.3) * SRD) as usize];
        let wave = |k| tone(y, hz(81) * 2f64.powf(wave_cents(k, 3, stack_spread(1.0)) / 1200.0), SRD);
        db(wave(2) / wave(0))
    };
    assert!(third(1.5).abs() < 1.5, "in before the second strike: {:.1} dB", third(1.5));
    assert!(third(2.05) < -20.0, "gone just after it: {:.1} dB", third(2.05));
    assert!(third(3.5).abs() < 1.5, "and in again: {:.1} dB", third(3.5));
    let step = |r: std::ops::Range<usize>| max_step(&x[r]);
    assert!(step(struck..struck + 2_000) < 1.5 * step(struck - 40_000..struck), "no jump at the strike");
}

#[test]
fn unison_lets_a_wave_wander_in_pitch() {
    let swing = |v: f32| {
        let x = held(Kind::Stack, [0.0, 0.0, 0.0, v], A4, 4.0);
        let w = (0.2 * SRD) as usize;
        let pitches: Vec<f64> = x.chunks_exact(w).map(|c| cents(peak_freq(c, 430.0, 450.0, SRD), 440.0)).collect();
        (pitches.iter().copied().fold(f64::MAX, f64::min), pitches.iter().copied().fold(f64::MIN, f64::max))
    };
    let (lo, hi) = swing(1.0);
    assert!((hi - MAX_WANDER_CENTS).abs() < 1.5 && (lo + MAX_WANDER_CENTS).abs() < 1.5, "{lo:.1} to {hi:.1} cents");
    let (lo, hi) = swing(0.0);
    assert!(hi - lo < 0.5, "no unison holds the pitch: {lo:.2} to {hi:.2}");
}

#[test]
fn the_shaper_folds_a_sine_into_odd_harmonics() {
    let f = hz(A2);
    let play = |v: f32| held(Kind::Shaper, [v, at(2, 5), 0.0, 0.0], A2, 1.0);
    let pure = play(0.0);
    assert!(against(&pure, 3.0 * f, f) < -40.0, "down low, close to a sine: {:.1} dB", against(&pure, 3.0 * f, f));
    let mut last = 1.0;
    for v in [0.25, 0.5, 0.75, 1.0] {
        let x = play(v);
        let c = harmonic_centroid(&x, f, 60, SRD);
        assert!(c > last + 0.5, "shaper {v}: centre at harmonic {c:.2}, not above {last:.2}");
        last = c;
        let loud = (1..20).step_by(2).map(|h| tone(&x, h as f64 * f, SRD)).fold(0.0, f64::max);
        let even = (2..20).step_by(2).map(|h| tone(&x, h as f64 * f, SRD)).fold(0.0, f64::max);
        assert!(db(even / loud) < -60.0, "shaper {v}: a symmetric fold has no even harmonics");
    }
}

#[test]
fn the_octave_steps_two_down_to_two_up() {
    for (i, o) in OCTAVES.iter().enumerate() {
        let f = 440.0 * 2f64.powi(*o);
        let x = held(Kind::Shaper, [0.1, at(i, 5), 0.0, 0.0], A4, 1.0);
        let c = cents(peak_freq(&x, f * 0.97, f * 1.03, SRD), f);
        assert!(c.abs() < 1.0, "octave {o}: {c:.2} cents off {f} Hz");
    }
}

#[test]
fn detune_adds_a_twin_and_the_top_half_rings_at_sum_and_difference() {
    let v = 0.4;
    let Beside::Detune(c) = beside(v) else { panic!("the lower half detunes") };
    assert!(c > 0.5 * MAX_DETUNE_CENTS && c < MAX_DETUNE_CENTS);
    let x = held(Kind::Shaper, [0.0, at(2, 5), v, 0.0], A4, 2.0);
    let twin = 440.0 * 2f64.powf(c / 1200.0);
    assert!(
        against(&x, twin, 440.0).abs() < 1.0,
        "a twin as loud, {c:.1} cents up: {:.1} dB",
        against(&x, twin, 440.0)
    );
    let v = 0.5 + 0.25 / 1.5;
    let Beside::Ring(r) = beside(v as f32) else { panic!("the upper half rings") };
    assert!((r - 1.75).abs() < 1e-3);
    let x = held(Kind::Shaper, [0.0, at(2, 5), v as f32, 0.0], A4, 1.0);
    let (lower, upper) = (440.0 * (r - 1.0), 440.0 * (r + 1.0));
    assert!(against(&x, lower, upper).abs() < 0.5, "equal sidebands: {:.2} dB", against(&x, lower, upper));
    assert!(against(&x, 440.0, upper) < -60.0, "the note itself is gone: {:.1} dB", against(&x, 440.0, upper));
}

#[test]
fn bit_crush_adds_harmonics_as_the_levels_run_out() {
    let dirt = |v: f32| {
        let x = held(Kind::Shaper, [0.0, at(2, 5), 0.0, v], A2, 1.0);
        let f = hz(A2);
        let power: f64 = (2..80).map(|h| tone(&x, h as f64 * f, SRD).powi(2)).sum();
        db(power.sqrt() / tone(&x, f, SRD))
    };
    let levels = [0.0, 0.5, 0.75, 1.0].map(dirt);
    assert!(levels[0] < -40.0, "no crush is clean: {:.1} dB", levels[0]);
    assert!(levels.windows(2).all(|w| w[1] > w[0] + 3.0), "more crush, more distortion: {levels:.1?}");
    assert!(levels[3] > -12.0, "a bit and a half is mostly steps: {:.1} dB", levels[3]);
}

#[test]
fn the_pulse_filter_follows_the_note_and_falls_twelve_db_an_octave() {
    let f = hz(A2);
    let v = (4.0f64.ln() / (18_000.0 / f).ln()) as f32;
    let open = held(Kind::PulsePair, [1.0, 0.0, 0.0, 0.0], A2, 1.0);
    let shut = held(Kind::PulsePair, [v, 0.0, 0.0, 0.0], A2, 1.0);
    let fall = |h: f64| db(tone(&shut, h * f, SRD) / tone(&open, h * f, SRD));
    assert!(fall(1.0).abs() < 0.5, "the note, two octaves below the cutoff: {:.2} dB", fall(1.0));
    assert!((fall(5.0) + 5.4).abs() < 1.0, "just above the cutoff at the fourth harmonic: {:.1} dB", fall(5.0));
    let slope = fall(17.0) - fall(9.0);
    assert!((slope + 11.0).abs() < 1.5, "an octave further up, {slope:.1} dB");
    let high = |n: u8| peak(&held(Kind::PulsePair, [0.0, 0.0, 0.0, 0.0], n, 0.5));
    assert!(db((high(96) / high(48)) as f64).abs() < 1.5, "shut, a high key is as loud as a low one");
}

#[test]
fn the_second_pulse_stands_at_its_interval_and_level() {
    for st in [5usize, 7, 12] {
        let x = held(Kind::PulsePair, [1.0, 0.5, at(st, pulse_pair::INTERVALS), 0.0], A2, 2.0);
        let f2 = hz(A2) * 2f64.powf(st as f64 / 12.0);
        let found = cents(peak_freq(&x, f2 * 0.99, f2 * 1.01, SRD), f2);
        assert!(found.abs() < 1.0, "{st} semitones up: {found:.2} cents off");
        let d = against(&x, f2, hz(A2));
        assert!((d + 6.0).abs() < 0.7, "at half amplitude, 6 dB below the first: {d:.1} dB");
    }
    let alone = held(Kind::PulsePair, [1.0, 0.0, at(7, pulse_pair::INTERVALS), 0.0], A2, 2.0);
    let d = against(&alone, hz(A2) * 2f64.powf(7.0 / 12.0), hz(A2));
    assert!(d < -60.0, "no amplitude, no second pulse: {d:.1} dB");
}

/// How much of each cycle `x` spends high, a window at a time.
fn duty(x: &[f32], f: f64) -> Vec<f64> {
    let w = (4.0 * SRD / f).round() as usize;
    x.chunks_exact(w).map(|c| c.iter().filter(|v| **v > 0.0).count() as f64 / w as f64).collect()
}

#[test]
fn modulation_sweeps_the_pulse_widths_from_half_to_narrow() {
    let f = hz(A2);
    let still = duty(&held(Kind::PulsePair, [1.0, 0.0, 0.0, 0.0], A2, 1.0), f);
    assert!(still.iter().all(|d| (d - 0.5).abs() < 0.02), "no modulation: a square, {still:.2?}");
    let x = note(Kind::PulsePair, [1.0, 0.0, 0.0, 1.0], A2, 3.0);
    let widths = duty(&x, f);
    let (lo, hi) = widths.iter().fold((1.0f64, 0.0f64), |(l, h), d| (l.min(*d), h.max(*d)));
    assert!((lo - 0.08).abs() < 0.02 && (hi - 0.5).abs() < 0.02, "widths from {lo:.2} to {hi:.2}");
    let half = widths.iter().position(|d| *d < 0.1).unwrap() as f64 * 4.0 / f;
    let want = 0.5 / pulse_pair::SWEEP_HZ;
    assert!((half - want).abs() < 0.1, "narrowest after {half:.2} s, half a sweep is {want:.2} s");
}

#[test]
fn spectral_wave_lengths_put_their_images_where_the_steps_are() {
    let f = hz(A2);
    for (i, len) in LENGTHS.iter().enumerate() {
        let x = held(Kind::Spectral, [at(i, 16), 1.0, 0.0, 0.0], A2, 1.0);
        let image = (len - 1) as f64;
        let want = -20.0 * image.log10();
        let got = against(&x, image * f, f);
        assert!((got - want).abs() < 1.0, "{len} steps: harmonic {image} at {got:.1} dB, steps give {want:.1}");
    }
}

#[test]
fn spectral_types_filter_and_phase_set_each_harmonic() {
    let f = hz(A2);
    let wave = |p: Params| held(Kind::Spectral, p, A2, 1.0);
    let saw = wave([at(3, 16), 1.0, 0.0, 0.0]);
    let square = wave([at(7, 16), 1.0, 0.0, 0.0]);
    assert!((against(&saw, 2.0 * f, f) + 6.0).abs() < 0.5, "saw: second harmonic half the first");
    assert!(against(&square, 2.0 * f, f) < -35.0, "square: no second harmonic");
    assert!((against(&square, 3.0 * f, f) + 9.5).abs() < 0.5, "square: third harmonic a third");
    let v = (4.0f64.ln() / 64.0f64.ln()) as f32;
    let cut = wave([at(3, 16), v, 0.0, 0.0]);
    let fall = |h: f64| against(&cut, h * f, f) - against(&saw, h * f, f);
    assert!((fall(8.0) + 12.3).abs() < 0.7, "an octave above a cutoff on the fourth: {:.1} dB", fall(8.0));
    let turned = wave([at(3, 16), 1.0, 1.0, 0.0]);
    let moved = against(&turned, 2.0 * f, f) - against(&saw, 2.0 * f, f);
    let want = db((0.9 * std::f64::consts::PI).cos().abs() / (0.45 * std::f64::consts::PI).cos().abs());
    assert!((moved - want).abs() < 0.7, "full phase lifts the second over the first by {moved:.1} dB, not {want:.1}");
}

#[test]
fn chorus_sets_copies_either_side_in_pitch() {
    for v in [0.5f32, 1.0] {
        let c = spectral::chorus_cents(v).unwrap();
        let x = held(Kind::Spectral, [at(3, 16), 1.0, 0.0, v], A4, 4.0);
        for side in [-c, c] {
            let f = 440.0 * 2f64.powf(side / 1200.0);
            let found = cents(peak_freq(&x, f * 0.9995, f * 1.0005, SRD), 440.0);
            assert!((found - side).abs() < 0.3, "chorus {v}: a copy at {found:.2} cents, not {side:.2}");
            let d = against(&x, f, 440.0);
            assert!((d - db(0.7 * v as f64)).abs() < 1.0, "chorus {v}: copies at {d:.1} dB");
        }
    }
    let dry = held(Kind::Spectral, [at(3, 16), 1.0, 0.0, 0.0], A4, 4.0);
    assert!(against(&dry, 440.0 * 2f64.powf(20.0 / 1200.0), 440.0) < -50.0, "no chorus, one pitch");
}

#[test]
fn a_bit_row_repeats_once_a_cycle_whatever_its_length() {
    let f = hz(A2);
    for (i, len) in bits::ROW_LENGTHS.iter().enumerate() {
        let x = held(Kind::Bits, [1.0, 0.0, at(i, bits::ROW_LENGTHS.len()), 0.0], A2, 1.0);
        let c = cents(peak_freq(&x, f * 0.99, f * 1.01, SRD), f);
        assert!(c.abs() < 1.0, "{len} steps: {c:.2} cents off the note");
        let null = against(&x, *len as f64 * f, f);
        assert!(null < -45.0, "{len} held steps a cycle have no harmonic {len}: {null:.1} dB");
    }
}

#[test]
fn every_row_differs_and_each_machine_has_its_own() {
    let play = |row: usize, machine: Option<u64>| {
        let mut s = synth(Kind::Bits, [1.0, at(row, bits::ROWS), at(4, 9), 0.0]);
        if let Some(m) = machine {
            s.set_machine(m);
        }
        s.note_on(A2, 1.0);
        let mut out = vec![0.0; SR as usize];
        s.render(&mut out);
        out
    };
    let f = hz(A2);
    let shape = |x: &[f32]| -> Vec<f64> { (1..8).map(|h| against(x, h as f64 * f, f)).collect() };
    let apart = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    let rows: Vec<Vec<f32>> = (0..bits::ROWS).map(|r| play(r, None)).collect();
    for (i, a) in rows.iter().enumerate() {
        let strong = db(tone(a, f, SRD) / (rms(a) * std::f64::consts::SQRT_2));
        assert!(strong > -10.0, "row {i} still sounds its note: {strong:.1} dB of all of it");
        for b in &rows[i + 1..] {
            assert!(apart(&shape(a), &shape(b)) > 1.0, "row {i} sounds like another");
        }
    }
    let (mine, again, other) = (play(0, Some(7)), play(0, Some(7)), play(0, Some(8)));
    assert!(mine == again, "one machine plays the same row every time");
    assert!(apart(&shape(&mine), &shape(&other)) > 1.0, "another machine plays another row");
    assert!(cents(peak_freq(&other, f * 0.99, f * 1.01, SRD), f).abs() < 1.0, "at the same pitch");
}

#[test]
fn noise_fills_the_gaps_between_the_harmonics() {
    let f = hz(A2);
    let floor = |v: f32| {
        let x = held(Kind::Bits, [1.0, 0.0, at(4, 9), v], A2, 2.0);
        let power: f64 = (1..40).map(|k| tone(&x, (k as f64 + 0.5) * f, SRD).powi(2)).sum();
        db((power / 39.0).sqrt() / tone(&x, f, SRD))
    };
    let levels = [0.0, 0.1, 0.4, 1.0].map(floor);
    assert!(levels[0] < -60.0, "no noise: nothing between the harmonics, {:.1} dB", levels[0]);
    assert!(levels.windows(2).all(|w| w[1] > w[0] + 3.0), "more noise, a higher floor: {levels:.1?} dB");
}

#[test]
fn the_bit_filter_follows_the_note() {
    let f = hz(A2);
    let v = (4.0f64.ln() / (18_000.0 / f).ln()) as f32;
    let open = held(Kind::Bits, [1.0, 0.0, 1.0, 0.0], A2, 1.0);
    let shut = held(Kind::Bits, [v, 0.0, 1.0, 0.0], A2, 1.0);
    let fall = |h: f64| db(tone(&shut, h * f, SRD) / tone(&open, h * f, SRD));
    assert!(fall(1.0).abs() < 0.5, "the note stays: {:.2} dB", fall(1.0));
    let slope = fall(16.0) - fall(8.0);
    assert!((slope + 11.6).abs() < 1.0, "twelve dB an octave well above the cutoff: {slope:.1}");
}
