use reel_dsp::analysis::{db, decay_time, rms, tone};
use reel_dsp::fx::{Coil, coil_delay, coil_seconds};
use reel_dsp::{Frame, SR};

const SRD: f64 = SR as f64;

fn at(s: f32) -> usize {
    at_rate(s, SR)
}

fn at_rate(s: f32, rate: f32) -> usize {
    (s * rate) as usize
}

/// `input` through the coils with `p`, in the effect chain's chunks.
fn run(p: [f32; 4], input: &[Frame]) -> Vec<Frame> {
    run_at(SR, p, input)
}

fn run_at(rate: f32, p: [f32; 4], input: &[Frame]) -> Vec<Frame> {
    let mut c = Coil::new(rate);
    let mut out = input.to_vec();
    for chunk in out.chunks_mut(256) {
        c.set(p);
        c.process(chunk);
    }
    out
}

fn left(x: &[Frame]) -> Vec<f32> {
    x.iter().map(|f| f[0]).collect()
}

fn impulse(secs: f32) -> Vec<Frame> {
    let mut x = vec![[0.0; 2]; at(secs)];
    x[0] = [1.0, 1.0];
    x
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

/// When `hz` is loudest in `x` up to `until` seconds, by a sliding 6 ms window.
fn arrival(x: &[f32], hz: f64, until: f32, rate: f32) -> f32 {
    let win = at_rate(0.006, rate);
    (0..at_rate(until, rate) - win)
        .step_by(at_rate(0.00025, rate))
        .map(|i| (i, tone(&x[i..i + win], hz, rate as f64)))
        .fold((0, 0.0), |best, (i, a)| if a > best.1 { (i, a) } else { best })
        .0 as f32
        / rate
        + 0.003
}

#[test]
fn the_chirp_is_as_long_at_48_khz_as_at_44_1() {
    for turns in [0.0, 0.5, 1.0] {
        let [a, b] = [44_100.0, 48_000.0].map(|rate| {
            let mut x = vec![[0.0; 2]; at_rate(0.3, rate)];
            x[0] = [1.0, 1.0];
            let x = left(&run_at(rate, [1.0, turns, 1.0, 1.0], &x));
            let until = coil_delay(turns, 500.0, rate) + 0.008;
            1e3 * (arrival(&x, 500.0, until, rate) - arrival(&x, 4_000.0, until, rate))
        });
        println!("turns {turns}: {a:.2} ms at 44.1 kHz, {b:.2} ms at 48 kHz");
        assert!((a - b).abs() < 0.6, "turns {turns}: {a:.2} ms at 44.1 kHz, {b:.2} ms at 48 kHz");
        let shown = 1e3 * (coil_delay(turns, 500.0, 44_100.0) - coil_delay(turns, 4_000.0, 44_100.0));
        assert!((b - shown).abs() < 1.0, "turns {turns}: shown as {shown:.2} ms, heard as {b:.2} ms at 48 kHz");
    }
}

#[test]
fn each_return_is_a_falling_chirp_whose_spread_grows_with_turns() {
    let mut gaps = Vec::new();
    for turns in [0.0, 0.5, 1.0] {
        let x = left(&run([1.0, turns, 1.0, 1.0], &impulse(0.3)));
        let until = coil_delay(turns, 500.0, SR) + 0.008;
        let (hi, lo) = (arrival(&x, 4_000.0, until, SR), arrival(&x, 500.0, until, SR));
        for (hz, got) in [(4_000.0, hi), (500.0, lo)] {
            let want = coil_delay(turns, hz, SR);
            assert!(
                (got - want).abs() < 0.002,
                "turns {turns}: {hz} Hz first arrives at {:.1} ms, the coil says {:.1} ms",
                got * 1e3,
                want * 1e3
            );
        }
        assert!(hi < lo, "turns {turns}: highs arrive before lows");
        gaps.push(lo - hi);
    }
    let ms: Vec<f32> = gaps.iter().map(|g| g * 1e3).collect();
    assert!(gaps[0] > 0.004 && gaps[1] > 2.0 * gaps[0] && gaps[2] > 4.0 * gaps[0], "4 kHz leads 500 Hz by {ms:.1?} ms");
}

#[test]
fn damping_shortens_the_tail_to_the_time_it_shows() {
    let input = burst(8.0);
    let mut fall = Vec::new();
    for damping in [0.0, 0.5, 1.0] {
        let x = left(&run([0.6, 0.5, damping, 1.0], &input));
        let t30 = decay_time(&x, at(0.2), 30.0, SRD).expect("the tail falls 30 dB");
        let want = coil_seconds(damping) as f64;
        let ratio = 2.0 * t30 / want;
        assert!((0.7..1.3).contains(&ratio), "damping {damping}: falls 60 dB in {:.2} s, set {want:.2} s", 2.0 * t30);
        fall.push(t30);
    }
    assert!(fall[0] > 8.0 * fall[2], "no damping rings far longer than full: {fall:.2?} s to fall 30 dB");
}

#[test]
fn tone_opens_the_coil_from_dark_to_bright() {
    let input = burst(1.2);
    let balance = |t: f32| {
        let x = left(&run([t, 0.5, 0.3, 1.0], &input));
        let tail = &x[at(0.2)..at(1.0)];
        let band = |lo: f64, hi: f64| (0..8).map(|k| tone(tail, lo + (hi - lo) * k as f64 / 7.0, SRD)).sum::<f64>();
        db(band(4_000.0, 8_000.0) / band(300.0, 600.0))
    };
    let (dark, middle, bright) = (balance(0.0), balance(0.5), balance(1.0));
    assert!(dark < middle && middle < bright, "highs against lows: {dark:.1}, {middle:.1}, {bright:.1} dB");
    assert!(bright - dark > 12.0, "the tone spans {:.1} dB", bright - dark);
}

#[test]
fn mix_runs_from_the_dry_sound_to_the_coils_alone() {
    let input = burst(0.5);
    assert_eq!(run([0.6, 0.5, 0.4, 0.0], &input), input, "mix at zero leaves the sound exactly as it was");
    let mut late = vec![[0.0; 2]; at(0.2)];
    late.extend(&input);
    let first = 0.2 + coil_delay(0.0, 8_000.0, SR);
    let window = |x: &[f32]| rms(&x[at(0.2)..at(first - 0.002)]);
    let wet = window(&left(&run([0.6, 0.0, 0.4, 1.0], &late)));
    assert!(wet < 1e-4, "all coil: nothing before the first return ({wet:e})");
    let half = window(&left(&run([0.6, 0.0, 0.4, 0.5], &late)));
    let ratio = db(half / window(&left(&late)));
    assert!((ratio + 6.02).abs() < 0.3, "half mix is the dry sound at half level: {ratio:.2} dB");
}
