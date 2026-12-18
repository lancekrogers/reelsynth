//! The input processor, measured: volume, the compressor's curve, tone, the overdrive's
//! harmonics, and what it does at full scale and when shut.

use reel_dsp::Frame;
use reel_dsp::analysis::{db, rms, tone};
use reel_dsp::input_proc::{
    CEILING, InputProcessor, MAX_TILT_DB, UNITY_VOLUME, compression, driven, reduction_db, volume_gain,
};

const RATE: f64 = 48_000.0;
const PLAIN: [f32; 4] = [UNITY_VOLUME, 0.0, 0.5, 0.0];

fn sine(hz: f64, level: f32, seconds: f64) -> Vec<Frame> {
    (0..(seconds * RATE) as usize)
        .map(|i| {
            let x = level * (std::f64::consts::TAU * hz * i as f64 / RATE).sin() as f32;
            [x, x]
        })
        .collect()
}

fn run(p: [f32; 4], input: &[Frame]) -> Vec<Frame> {
    let mut e = InputProcessor::new(RATE as f32);
    let mut out = vec![[0.0; 2]; input.len()];
    for (i, o) in input.chunks(64).zip(out.chunks_mut(64)) {
        e.process(&p, true, i, o);
    }
    out
}

fn settled(x: &[Frame]) -> Vec<f32> {
    x[x.len() / 2..].iter().map(|f| f[0]).collect()
}

fn level(p: [f32; 4], hz: f64, input: f32) -> f64 {
    tone(&settled(&run(p, &sine(hz, input, 1.5))), hz, RATE)
}

fn from_db(x: f64) -> f32 {
    10f64.powf(x / 20.0) as f32
}

#[test]
fn at_rest_the_processor_passes_the_input_through_unchanged() {
    let x: Vec<Frame> = sine(333.0, 0.3, 0.5).iter().zip(sine(5_000.0, 0.2, 0.5)).map(|(a, b)| [a[0], b[1]]).collect();
    let y = run(PLAIN, &x);
    for (i, (a, b)) in x.iter().zip(&y).enumerate().skip(8_000) {
        assert!((a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6, "frame {i}: {a:?} {b:?}");
    }
}

#[test]
fn volume_runs_from_silence_through_unchanged_to_twice_as_loud() {
    assert_eq!(volume_gain(0.0), 0.0);
    for (v, want) in [(UNITY_VOLUME, 0.0), (0.35, -12.04), (1.0, 6.2)] {
        let got = db(level([v, 0.0, 0.5, 0.0], 440.0, 0.1) / 0.1);
        assert!((got - want).abs() < 0.05, "volume {v}: {got:.2} dB");
    }
    assert!(settled(&run([0.0, 0.0, 0.5, 0.0], &sine(440.0, 0.3, 0.5))).iter().all(|x| x.abs() < 1e-5));
}

#[test]
fn the_compressor_holds_its_threshold_and_ratio_and_keeps_a_middling_tone_as_loud() {
    for v in [0.25f32, 0.5, 1.0] {
        let p = [UNITY_VOLUME, v, 0.5, 0.0];
        let (threshold, ratio) = compression(v).unwrap();
        let at = |d: f64| db(level(p, 1_000.0, from_db(d)));
        let (low, high) = (threshold as f64 + 4.0, threshold as f64 + 9.0);
        let measured = (high - low) / (at(high) - at(low));
        assert!((measured / ratio as f64 - 1.0).abs() < 0.1, "{v}: {measured:.2} to 1, not {ratio:.2}");
        let below = at(threshold as f64 - 10.0) - at(threshold as f64 - 16.0);
        assert!((below - 6.0).abs() < 0.1, "{v}: below the threshold nothing is squeezed: {below:.2} dB for 6");
        assert!((at(-12.0) + 12.0).abs() < 1.0, "{v}: a tone at -12 dB stays: {:.2}", at(-12.0));
    }
    assert_eq!(reduction_db(0.0, 0.0), 0.0);
}

#[test]
fn the_compressor_reports_what_it_takes_off() {
    let mut e = InputProcessor::new(RATE as f32);
    let x = sine(1_000.0, from_db(-10.0), 1.0);
    let mut out = vec![[0.0; 2]; x.len()];
    e.process(&[UNITY_VOLUME, 0.5, 0.5, 0.0], true, &x, &mut out);
    let want = reduction_db(0.5, -10.0);
    assert!((e.reduction() - want).abs() < 1.5 && want > 8.0, "{:.1} dB, about {want:.1}", e.reduction());
}

#[test]
fn tone_tilts_either_way_around_the_middle_and_is_flat_at_the_centre() {
    for (v, sign) in [(0.0, -1.0), (1.0, 1.0)] {
        let p = [UNITY_VOLUME, 0.0, v, 0.0];
        let gain = |hz: f64| db(level(p, hz, 0.1) / 0.1);
        let (low, high) = (gain(40.0), gain(12_000.0));
        let full = MAX_TILT_DB as f64;
        assert!((full - 3.0..full + 0.1).contains(&(-sign * low)), "{v}: {low:.2} dB at 40 Hz");
        assert!((full - 3.0..full + 0.1).contains(&(sign * high)), "{v}: {high:.2} dB at 12 kHz");
    }
    for hz in [40.0, 700.0, 12_000.0] {
        let g = db(level(PLAIN, hz, 0.1) / 0.1);
        assert!(g.abs() < 0.01, "flat at {hz} Hz: {g:.3} dB");
    }
}

#[test]
fn the_overdrive_adds_odd_harmonics_more_the_further_it_is_turned() {
    let harmonics = |v: f32| {
        let x = settled(&run([UNITY_VOLUME, 0.0, 0.5, v], &sine(220.0, 0.25, 1.5)));
        [1.0, 2.0, 3.0, 5.0].map(|h| tone(&x, h * 220.0, RATE))
    };
    let mut last = -120.0;
    for v in [0.1, 0.3, 0.6, 1.0] {
        let [one, two, three, five] = harmonics(v);
        let third = db(three / one);
        println!("overdrive {v}: third {third:.1} dB, fifth {:.1} dB", db(five / one));
        assert!(third > last + 3.0 || third > -11.0, "{v}: the third harmonic grows: {third:.1} dB");
        assert!(db(two / one) < -80.0, "{v}: no even harmonics: {:.1} dB", db(two / one));
        last = third;
    }
    assert!((-11.5..-9.0).contains(&last), "all the way up it nears a square wave: {last:.1} dB");
    assert!(driven(1.0, 0.25) > 0.24 && driven(0.0, 0.25) == 0.25);
}

#[test]
fn false_tones_from_the_overdrive_stay_far_down() {
    let hz = 2_500.0;
    let x = settled(&run([UNITY_VOLUME, 0.0, 0.5, 0.5], &sine(hz, 0.25, 1.5)));
    let one = tone(&x, hz, RATE);
    // Harmonics above 24 kHz fold back to these.
    for fold in [RATE - 11.0 * hz, RATE - 13.0 * hz, RATE - 15.0 * hz] {
        let d = db(tone(&x, fold, RATE) / one);
        println!("folded to {fold:.0} Hz: {d:.1} dB");
        assert!(d < -45.0, "{fold:.0} Hz: {d:.1} dB");
    }
}

#[test]
fn nothing_passes_the_ceiling_and_nothing_passes_when_shut() {
    let mut loud = sine(90.0, 1.0, 0.5);
    for (i, f) in loud.iter_mut().enumerate() {
        if i % 977 == 0 {
            *f = [8.0, -8.0];
        }
    }
    for corner in 0..16 {
        let p = std::array::from_fn(|i| if corner >> i & 1 == 1 { 1.0 } else { 0.0 });
        let y = run(p, &loud);
        let peak = y.iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak <= CEILING + 1e-6, "{p:?}: {peak}");
        let heard = rms(&settled(&run(p, &sine(440.0, 0.5, 0.5))));
        assert!(p[0] == 0.0 || heard > 0.05, "{p:?} sounds: {heard:.3}");
    }
    let mut e = InputProcessor::new(RATE as f32);
    let mut out = vec![[0.0; 2]; loud.len()];
    e.process(&PLAIN, false, &loud, &mut out);
    assert!(out.iter().flatten().all(|x| *x == 0.0), "shut, it is silent");
    e.process(&PLAIN, true, &loud, &mut out);
    e.process(&PLAIN, false, &loud, &mut out);
    let mut after = vec![[0.0; 2]; 4_800];
    e.process(&PLAIN, false, &loud[..4_800], &mut after);
    assert!(after.iter().flatten().all(|x| x.abs() < 1e-4), "and goes silent again");
}
