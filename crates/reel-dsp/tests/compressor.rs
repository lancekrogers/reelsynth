use reel_dsp::analysis::{db, rms};
use reel_dsp::fx::{Compressor, attack_seconds, power_db, reduction_db, release_seconds, split_hz};
use reel_dsp::{Frame, SR};

fn at(s: f32) -> usize {
    (s * SR) as usize
}

fn sine(hz: f32, peak: f32, secs: f32) -> Vec<Frame> {
    (0..at(secs)).map(|i| (std::f32::consts::TAU * hz * i as f32 / SR).sin() * peak).map(|x| [x, x]).collect()
}

/// `input` through the compressor with `p`, in the effect chain's chunks, and its reduction in
/// dB at every frame.
fn run(p: [f32; 4], input: &[Frame]) -> (Vec<Frame>, Vec<f32>) {
    let mut c = Compressor::new(SR);
    let mut out = input.to_vec();
    let mut reduction = Vec::with_capacity(out.len());
    for chunk in out.chunks_mut(64) {
        c.set(p);
        for f in chunk.chunks_mut(1) {
            c.process(f);
            reduction.push(c.reduction());
        }
    }
    (out, reduction)
}

fn left(x: &[Frame]) -> Vec<f32> {
    x.iter().map(|f| f[0]).collect()
}

/// The steady gain in dB of a tone through the compressor, over its last 0.3 s.
fn gain(p: [f32; 4], hz: f32, peak_db: f32) -> f64 {
    let input = sine(hz, 10f32.powf(peak_db / 20.0), 1.0);
    let (out, _) = run(p, &input);
    let tail = at(0.7)..;
    db(rms(&left(&out)[tail.clone()]) / rms(&left(&input)[tail]))
}

#[test]
fn with_no_power_the_split_bands_add_back_to_the_input() {
    let input: Vec<Frame> = (0..at(0.5))
        .map(|i| {
            let t = i as f32 / SR;
            let x =
                0.03 * (std::f32::consts::TAU * 70.0 * t).sin() + 0.03 * (std::f32::consts::TAU * 3_100.0 * t).sin();
            [x, -x]
        })
        .collect();
    for split in [0.0, 0.4, 1.0] {
        let (out, _) = run([split, 0.5, 0.5, 0.0], &input);
        let worst =
            out.iter().zip(&input).map(|(o, i)| (o[0] - i[0]).abs().max((o[1] - i[1]).abs())).fold(0.0, f32::max);
        assert!(worst < 1e-5, "split at {:.0} Hz moves the sound by {worst:e}", split_hz(split));
    }
}

#[test]
fn reduction_starts_lower_with_more_power_and_squeezes_six_to_one_above() {
    let p = |power: f32| [1.0, 0.0, 0.6, power];
    let makeup = 0.4 * power_db(0.5) as f64;
    let quiet = gain(p(0.5), 80.0, -36.0);
    assert!((quiet - makeup).abs() < 0.3, "below the knee only the given-back power is heard: {quiet:.2} dB");
    let levels = [-12.0, -6.0, 0.0];
    let out: Vec<f64> = levels.iter().map(|&l| l as f64 + gain(p(0.5), 80.0, l)).collect();
    for w in out.windows(2) {
        let slope = (w[1] - w[0]) / 6.0;
        assert!((slope - 1.0 / 6.0).abs() < 0.04, "6 dB more in gives 1 dB more out: {slope:.3} dB per dB");
    }
    for l in [-30.0, -18.0, -6.0] {
        let measured = makeup - gain(p(0.5), 80.0, l);
        let model = reduction_db(l, power_db(0.5)) as f64;
        assert!((measured - model).abs() < 0.6, "at {l} dBFS: {measured:.2} dB of reduction, model {model:.2}");
    }
    let r_half = 0.4 * power_db(0.5) as f64 - gain(p(0.5), 80.0, -30.0);
    let r_full = 0.4 * power_db(1.0) as f64 - gain(p(1.0), 80.0, -30.0);
    assert!(
        r_half < 0.5 && r_full > 4.0,
        "at -30 dBFS half power leaves it ({r_half:.2} dB), full squeezes ({r_full:.2} dB)"
    );
}

#[test]
fn punch_sets_how_long_the_squeeze_takes_to_close_on_a_hit() {
    let mut step = vec![[0.0; 2]; at(0.05)];
    step.extend(vec![[0.5, 0.5]; at(0.4)]);
    let mut fronts = Vec::new();
    for punch in [0.5, 0.9] {
        let (out, r) = run([0.5, punch, 0.0, 1.0], &step);
        let full = r[r.len() - 1];
        let reached = r[at(0.05)..].iter().position(|&x| x >= 0.632 * full).unwrap() as f32 / SR;
        let want = attack_seconds(punch);
        assert!(
            (reached - want).abs() < 0.2 * want + 0.0005,
            "punch {punch}: 63 % of the squeeze in {:.2} ms, set {:.2} ms",
            reached * 1e3,
            want * 1e3
        );
        let o = left(&out);
        let front = rms(&o[at(0.051)..at(0.053)]);
        let settled = rms(&o[at(0.4)..at(0.45)]);
        fronts.push(db(front / settled));
    }
    assert!(
        fronts[1] > fronts[0] + 6.0,
        "more punch lets more of the front through: {fronts:.1?} dB over the settled level"
    );
}

#[test]
fn rounds_sets_how_fast_the_squeeze_lets_go() {
    let mut hit = vec![[0.5, 0.5]; at(0.3)];
    hit.extend(vec![[0.002, 0.002]; at(2.0)]);
    for rounds in [0.3, 0.8] {
        let (_, r) = run([0.5, 0.0, rounds, 1.0], &hit);
        let held = r[at(0.29)];
        let after = &r[at(0.3)..];
        let fell = after.iter().position(|&x| x <= held * 0.368).unwrap() as f32 / SR;
        let want = release_seconds(rounds);
        assert!(
            fell > 0.9 * want && fell < 1.1 * want + 0.025,
            "rounds {rounds}: the squeeze falls to 37 % in {:.0} ms, set {:.0} ms",
            fell * 1e3,
            want * 1e3
        );
    }
}

#[test]
fn only_the_band_below_the_frequency_is_squeezed() {
    let p = |split: f32| [split, 0.0, 0.6, 1.0];
    let split = 0.4;
    assert!((split_hz(split) - 416.0).abs() < 10.0, "{}", split_hz(split));
    let low = gain(p(split), 60.0, -6.0);
    let high = gain(p(split), 5_000.0, -6.0);
    assert!(low < -8.0, "60 Hz below a 416 Hz split is squeezed: {low:.2} dB");
    assert!(high.abs() < 0.5, "5 kHz above it passes: {high:.2} dB");
    let moved = gain(p(1.0), 2_000.0, -6.0);
    assert!(moved < -6.0, "with the split at 10 kHz, 2 kHz is squeezed too: {moved:.2} dB");
}
