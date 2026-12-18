use reel_dsp::analysis::{db, decay_time, rms, tone};
use reel_dsp::fx::{Space, gate_hold};
use reel_dsp::{Frame, SR};

const SRD: f64 = SR as f64;

fn at(s: f32) -> usize {
    (s * SR) as usize
}

/// `input` through the space with `p`, in the effect chain's chunks.
fn run(p: [f32; 4], input: &[Frame]) -> Vec<Frame> {
    let mut s = Space::new(SR);
    let mut out = input.to_vec();
    for chunk in out.chunks_mut(256) {
        s.set(p);
        s.process(chunk);
    }
    out
}

fn left(x: &[Frame]) -> Vec<f32> {
    x.iter().map(|f| f[0]).collect()
}

/// A tenth of a second of noise, then silence, `secs` long.
fn burst(secs: f32) -> Vec<Frame> {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    (0..at(secs))
        .map(|i| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let x = if i < at(0.1) { (seed >> 40) as f32 / (1u64 << 23) as f32 - 1.0 } else { 0.0 };
            [0.5 * x, 0.5 * x]
        })
        .collect()
}

#[test]
fn the_space_rings_longer_the_further_away_it_is_heard() {
    let mut impulse = vec![[0.0; 2]; at(8.0)];
    impulse[0] = [1.0, 1.0];
    let tail = |d: f32| {
        let x = left(&run([d, 0.0, 0.5, 1.0], &impulse));
        decay_time(&x, at(0.1), 30.0, SRD).unwrap_or(f64::MAX)
    };
    let (near, middle, far) = (tail(0.1), tail(0.5), tail(0.9));
    assert!(near < middle && middle < far, "30 dB falls in {near:.2}, {middle:.2}, {far:.2} s");
    assert!(far > 3.0 * near, "far rings at least three times as long: {near:.2} then {far:.2} s");
}

#[test]
fn the_gate_cuts_the_tail_after_its_hold() {
    let input = burst(3.0);
    let gate = 0.6;
    let hold = gate_hold(gate).expect("a gate at 0.6 holds");
    let open = left(&run([0.8, 0.0, 0.5, 1.0], &input));
    let gated = left(&run([0.8, gate, 0.5, 1.0], &input));
    let window = |x: &[f32], from: f32, to: f32| rms(&x[at(from)..at(to)]);
    let before = 0.1 + 0.5 * hold;
    let held = db(window(&gated, before, before + 0.03) / window(&open, before, before + 0.03));
    assert!(held.abs() < 1.0, "before the hold ends the tail is as it was: {held:.2} dB");
    let after = 0.1 + hold + 0.08;
    let cut = db(window(&gated, after, after + 0.3) / window(&open, after, after + 0.3));
    assert!(cut < -60.0, "after the hold the tail is cut: {cut:.1} dB");
}

#[test]
fn color_tilts_the_space_from_dark_to_bright() {
    let input = burst(1.5);
    let balance = |c: f32| {
        let x = left(&run([0.6, 0.0, c, 1.0], &input));
        let tail = &x[at(0.3)..at(1.2)];
        let band = |lo: f64, hi: f64| (0..8).map(|k| tone(tail, lo + (hi - lo) * k as f64 / 7.0, SRD)).sum::<f64>();
        db(band(4_000.0, 8_000.0) / band(150.0, 400.0))
    };
    let (dark, even, bright) = (balance(0.0), balance(0.5), balance(1.0));
    assert!(dark < even && even < bright, "highs against lows: {dark:.1}, {even:.1}, {bright:.1} dB");
    assert!(bright - dark > 18.0, "the color spans {:.1} dB", bright - dark);
}

#[test]
fn mix_runs_from_the_dry_sound_to_the_space_alone() {
    let input = burst(0.5);
    let dry = run([0.5, 0.0, 0.5, 0.0], &input);
    assert_eq!(dry, input, "mix at zero leaves the sound exactly as it was");
    let mut late = vec![[0.0; 2]; at(0.2)];
    late.extend(&input);
    let wet = left(&run([1.0, 0.0, 0.5, 1.0], &late));
    let early = rms(&wet[at(0.2)..at(0.24)]);
    assert!(early < 1e-4, "all space, heard from the furthest: nothing before it answers ({early:e})");
    let half = left(&run([1.0, 0.0, 0.5, 0.5], &late));
    let ratio = db(rms(&half[at(0.2)..at(0.24)]) / rms(&left(&late)[at(0.2)..at(0.24)]));
    assert!((ratio + 6.02).abs() < 0.5, "half mix is the dry sound at half level: {ratio:.2} dB");
}
