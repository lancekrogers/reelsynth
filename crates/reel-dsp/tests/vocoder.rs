//! The vocoder, measured: its bands follow the input's spectrum, silence in gives silence out,
//! and the formant, bands and mix values do what they say.

use reel_dsp::analysis::{db, rms, tone};
use reel_dsp::input_proc::CEILING;
use reel_dsp::vocoder::{BAND_COUNTS, CARRIERS, Vocoder, band_count, band_hz, formant_semitones};
use reel_dsp::{Env, Frame, Kind, Synth};

const RATE: f64 = 48_000.0;
const HELD: Env = Env { attack: 0.002, decay: 0.1, sustain: 1.0, release: 0.05 };

/// The value whose state is `i` of `n`.
fn pick(i: usize, n: usize) -> f32 {
    (i as f32 + 0.5) / n as f32
}

fn sine(hz: f64, level: f32, seconds: f64) -> Vec<Frame> {
    (0..(seconds * RATE) as usize)
        .map(|i| [level * (std::f64::consts::TAU * hz * i as f64 / RATE).sin() as f32; 2])
        .collect()
}

fn run(p: [f32; 4], notes: &[u8], input: &[Frame]) -> Vec<f32> {
    let mut synth = Synth::new(Kind::Vocoder, p, HELD, RATE as f32);
    let mut v = Vocoder::new(RATE as f32);
    for n in notes {
        synth.note_on(*n, 1.0);
    }
    let mut out = vec![[0.0; 2]; input.len()];
    let mut carrier = [0.0; 64];
    for (i, o) in input.chunks(64).zip(out.chunks_mut(64)) {
        synth.render(&mut carrier[..i.len()]);
        v.process(&p, &carrier[..i.len()], synth.openness(), i, o);
    }
    out.iter().map(|f| f[0]).collect()
}

/// The power of `x` within a sixth of an octave of `hz`, in dB.
fn around(x: &[f32], hz: f64) -> f64 {
    let step = 4.0;
    let (lo, hi) = (hz * 2f64.powf(-1.0 / 6.0), hz * 2f64.powf(1.0 / 6.0));
    let n = ((hi - lo) / step).ceil() as usize;
    db((0..=n).map(|i| tone(x, lo + (hi - lo) * i as f64 / n as f64, RATE).powi(2)).sum::<f64>().sqrt())
}

#[test]
fn the_bands_follow_the_inputs_spectrum() {
    let p = [pick(0, 4), 0.5, pick(6, 8), 1.0];
    for hz in [300.0, 1_000.0, 3_200.0] {
        let x = run(p, &[45], &sine(hz, 0.25, 1.0));
        let x = &x[24_000..];
        let at = around(x, hz);
        for away in [hz / 4.0, hz * 3.0] {
            let d = at - around(x, away);
            println!("input at {hz} Hz: {d:.1} dB louder there than at {away:.0} Hz");
            assert!(d > 20.0, "{hz} Hz against {away} Hz: {d:.1} dB");
        }
    }
    let two: Vec<Frame> =
        sine(400.0, 0.2, 1.0).iter().zip(sine(2_500.0, 0.05, 1.0)).map(|(a, b)| [a[0] + b[0]; 2]).collect();
    let x = run(p, &[45], &two);
    let d = around(&x[24_000..], 400.0) - around(&x[24_000..], 2_500.0);
    assert!((d - 12.0).abs() < 4.0, "two tones 12 dB apart stay about that far apart: {d:.1} dB");
}

#[test]
fn the_output_rises_and_falls_with_the_input() {
    let p = [pick(0, 4), 0.5, pick(4, 8), 1.0];
    let x: Vec<Frame> = sine(700.0, 0.25, 2.0)
        .into_iter()
        .enumerate()
        .map(|(i, f)| if (i / 12_000) % 2 == 0 { f } else { [0.0; 2] })
        .collect();
    let y = run(p, &[45, 52], &x);
    for beat in 1..4 {
        let on = rms(&y[beat * 24_000 + 4_000..beat * 24_000 + 11_000]);
        let off = rms(&y[beat * 24_000 + 19_000..beat * 24_000 + 23_500]);
        assert!(db(on / off.max(1e-9)) > 50.0, "{:.1} dB between sound and pause", db(on / off));
    }
}

#[test]
fn silence_in_gives_silence_out_at_every_setting() {
    let quiet = vec![[0.0; 2]; 9_600];
    for corner in 0..16 {
        let p = std::array::from_fn(|i| if corner >> i & 1 == 1 { 1.0 } else { 0.0 });
        assert!(run(p, &[40, 47, 52], &quiet).iter().all(|x| *x == 0.0), "{p:?}");
        let mut then = sine(500.0, 0.5, 0.2);
        then.extend(vec![[0.0; 2]; 48_000]);
        let x = run(p, &[40, 47, 52], &then);
        assert!(x[48_000..].iter().all(|x| *x == 0.0), "{p:?}: silent again after a sound");
    }
}

#[test]
fn without_a_key_held_nothing_of_the_input_is_heard() {
    for mix in [0.0, 0.5, 1.0] {
        let x = run([0.1, 0.5, 0.5, mix], &[], &sine(500.0, 0.5, 0.3));
        assert!(x.iter().all(|x| x.abs() < 1e-6), "mix {mix}");
    }
}

#[test]
fn formant_moves_the_bands_up_and_down_by_up_to_an_octave() {
    assert_eq!([0.0, 0.5, 1.0].map(formant_semitones), [-12.0, 0.0, 12.0]);
    for (v, ratio) in [(0.0, 0.5), (0.5, 1.0), (1.0, 2.0)] {
        let x = run([pick(0, 4), v, pick(6, 8), 1.0], &[33], &sine(1_000.0, 0.25, 1.0));
        let x = &x[24_000..];
        let places = [250.0, 500.0, 1_000.0, 2_000.0, 4_000.0];
        let loudest = places.into_iter().max_by(|a, b| around(x, *a).total_cmp(&around(x, *b))).unwrap();
        assert_eq!(loudest, 1_000.0 * ratio, "formant {v}");
    }
}

#[test]
fn more_bands_follow_the_input_more_finely() {
    let spill = |i: usize| {
        let x = run([pick(0, 4), 0.5, pick(i, 8), 1.0], &[33], &sine(1_000.0, 0.25, 1.0));
        around(&x[24_000..], 1_000.0) - around(&x[24_000..], 1_700.0)
    };
    let d = [0, 3, 7].map(spill);
    println!("an input at 1 kHz against 1.7 kHz, 4, 12 and 32 bands: {d:.1?} dB");
    assert!(d[0] + 5.0 < d[1] && d[1] + 5.0 < d[2], "{d:.1?}");
    for (i, n) in BAND_COUNTS.into_iter().enumerate() {
        assert_eq!(band_count(pick(i, 8)), n);
        let mut v = Vocoder::new(RATE as f32);
        let x = sine(1_000.0, 0.2, 0.1);
        v.process(&[0.1, 0.5, pick(i, 8), 1.0], &vec![0.0; x.len()], 1.0, &x, &mut vec![[0.0; 2]; x.len()]);
        let levels: Vec<f32> = v.levels().collect();
        assert_eq!(levels.len(), n);
        let loudest = (0..n).max_by(|a, b| levels[*a].total_cmp(&levels[*b])).unwrap();
        let nearest = (0..n).min_by_key(|k| (1_000.0 * (band_hz(*k, n) / 1_000.0).log2().abs()) as i32).unwrap();
        assert_eq!(loudest, nearest, "the band reported loudest is the one the input is in");
    }
}

#[test]
fn mix_runs_from_the_input_itself_to_only_the_vocoded_sound() {
    let x = sine(500.0, 0.2, 1.0);
    let at = |mix: f32| run([pick(0, 4), 0.5, pick(6, 8), mix], &[45], &x);
    let dry = at(0.0);
    for (i, (a, b)) in x.iter().zip(&dry).enumerate().skip(24_000) {
        assert!((a[0] - b).abs() < 1e-3, "frame {i}: the input itself");
    }
    // 500 Hz lies between this note's harmonics, so only the input itself is there.
    let direct = |x: &[f32]| tone(&x[12_000..], 500.0, RATE);
    assert!(db(direct(&at(1.0)) / 0.2) < -35.0, "{:.1} dB", db(direct(&at(1.0)) / 0.2));
    assert!((db(direct(&at(0.5)) / 0.2) + 6.0).abs() < 0.7, "{:.1} dB", db(direct(&at(0.5)) / 0.2));
}

/// Something like a voice: a buzz at 120 Hz through three resonances, with hiss now and then.
fn voice(seconds: f64) -> Vec<Frame> {
    let x: Vec<f32> = (1..=40)
        .map(|h| {
            let hz = 120.0 * h as f64;
            let peak = |c: f64, w: f64| 1.0 / (1.0 + ((hz - c) / w).powi(2));
            (hz, 0.12 * (peak(600.0, 120.0) + 0.5 * peak(1_100.0, 150.0) + 0.3 * peak(2_600.0, 250.0)) as f32)
        })
        .fold(vec![0.0; (seconds * RATE) as usize], |mut acc, (hz, a)| {
            for (i, v) in acc.iter_mut().enumerate() {
                *v += a * (std::f64::consts::TAU * hz * i as f64 / RATE).sin() as f32;
            }
            acc
        });
    x.into_iter().map(|v| [v; 2]).collect()
}

#[test]
fn every_wave_and_band_count_comes_out_about_as_loud_as_the_input() {
    let x: Vec<Frame> = voice(1.0).iter().map(|f| f.map(|v| 0.25 * v)).collect();
    let input = rms(&x.iter().map(|f| f[0]).collect::<Vec<_>>());
    for (w, name) in CARRIERS.into_iter().enumerate() {
        for (b, n) in BAND_COUNTS.into_iter().enumerate() {
            let y = run([pick(w, 4), 0.5, pick(b, 8), 1.0], &[48, 55, 60], &x);
            let d = db(rms(&y[24_000..]) / input);
            println!("{name}, {n} bands: {d:+.1} dB");
            assert!(d.abs() < 4.0, "{name} with {n} bands: {d:+.1} dB");
        }
    }
}

#[test]
fn changing_anything_while_it_sounds_makes_no_click_and_the_loudest_input_stays_under_the_ceiling() {
    let x = voice(1.0);
    let mut synth = Synth::new(Kind::Vocoder, [0.1, 0.5, 0.5, 1.0], HELD, RATE as f32);
    let mut v = Vocoder::new(RATE as f32);
    synth.note_on(45, 1.0);
    let mut carrier = [0.0; 64];
    let mut y = Vec::new();
    for (k, i) in x.as_chunks::<64>().0.iter().enumerate() {
        let bands = if k < 400 { 0.5 } else { 0.95 };
        let mut o = [[0.0; 2]; 64];
        synth.render(&mut carrier);
        v.process(&[0.1, 0.5, bands, 1.0], &carrier, 1.0, i, &mut o);
        y.extend(o.map(|f| f[0]));
    }
    let jump = |x: &[f32]| x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    let (steady, turned) = (jump(&y[12_000..24_000]), jump(&y[25_000..28_000]));
    assert!(turned < 2.0 * steady, "a new band count steps {turned:.4}, the sound itself {steady:.4}");
    let loud: Vec<Frame> = voice(0.5).iter().map(|f| [f[0] * 20.0; 2]).collect();
    for corner in 0..16 {
        let p = std::array::from_fn(|i| if corner >> i & 1 == 1 { 1.0 } else { 0.0 });
        let peak = run(p, &[40, 44, 47, 52, 56], &loud).iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak <= CEILING + 1e-6 && peak > 0.05, "{p:?}: {peak}");
    }
}
