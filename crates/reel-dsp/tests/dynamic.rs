use reel_dsp::analysis::{db, rms, tone};
use reel_dsp::fx::{Drive, DynamicLowPass, cutoff_hz, hit_octaves};
use reel_dsp::{Frame, SR};

const SRD: f64 = SR as f64;

fn at(s: f32) -> usize {
    (s * SR) as usize
}

fn value_of(hz: f32) -> f32 {
    (hz / 40.0).ln() / 450f32.ln()
}

fn sine(hz: f32, peak: f32, secs: f32) -> Vec<Frame> {
    (0..at(secs)).map(|i| (std::f32::consts::TAU * hz * i as f32 / SR).sin() * peak).map(|x| [x, x]).collect()
}

/// `input` through the filter, and its cutoff in Hz after every frame.
fn run(p: [f32; 4], input: &[Frame]) -> (Vec<f32>, Vec<f32>) {
    let mut d = DynamicLowPass::new(SR);
    d.set(p);
    let mut cutoff = Vec::new();
    let out = input
        .iter()
        .map(|f| {
            let mut one = [*f];
            d.process(&mut one);
            cutoff.push(d.cutoff());
            one[0][0]
        })
        .collect();
    (out, cutoff)
}

/// The steady gain at `hz` in dB, long after the hit that starts it.
fn gain(p: [f32; 4], hz: f32) -> f64 {
    let (out, _) = run(p, &sine(hz, 0.1, 1.5));
    db(tone(&out[at(1.0)..], hz as f64, SRD) / 0.1)
}

#[test]
fn the_dynamic_low_pass_falls_24_db_an_octave_twice_the_low_pass_drive() {
    let cutoff = value_of(400.0);
    let slope = gain([cutoff, 0.6, 0.5, 0.0], 1_600.0) - gain([cutoff, 0.6, 0.5, 0.0], 3_200.0);
    println!("slope {slope:.2} dB an octave");
    assert!((slope - 24.0).abs() < 1.0, "{slope:.2} dB an octave");
    let mut plain = Drive::new(SR);
    plain.set([cutoff, 0.0, 0.1, 0.7]);
    let other = db((plain.response(1_600.0) / plain.response(3_200.0)) as f64);
    assert!((other - 12.0).abs() < 1.0, "the low-pass drive falls {other:.2} dB an octave");
}

#[test]
fn a_hit_opens_the_cutoff_by_the_punch_and_it_falls_back_in_60_ms() {
    let rest = 200.0;
    for punch in [0.0, 0.4, 0.8] {
        for level in [0.05, 0.8] {
            let (_, cutoff) = run([value_of(rest), punch, 0.5, 0.0], &sine(1_000.0, level, 0.6));
            let octaves: Vec<f32> = cutoff.iter().map(|c| (c / rest).log2()).collect();
            let (top, most) = octaves.iter().enumerate().fold((0, 0.0), |b, (i, &o)| if o > b.1 { (i, o) } else { b });
            let want = hit_octaves(punch);
            println!("punch {punch} at {level}: {most:.2} octaves after {:.2} ms", top as f32 / SR * 1e3);
            assert!(
                (most - want).abs() < 0.08 * want + 0.01,
                "punch {punch} at {level}: {most:.2} octaves, set {want}"
            );
            assert!(octaves[at(0.5)].abs() < 0.02, "a held sound rests at the cutoff: {:.3}", octaves[at(0.5)]);
            if punch > 0.0 {
                let fell = octaves[top..].iter().position(|&o| o < 0.368 * most).unwrap() as f32 / SR;
                println!("  falls to 37 % in {:.1} ms", fell * 1e3);
                assert!(top < at(0.002), "open within 2 ms: {:.2} ms", top as f32 / SR * 1e3);
                assert!((fell - 0.06).abs() < 0.006, "falls back to 37 % in {:.1} ms", fell * 1e3);
            }
        }
    }
}

#[test]
fn punch_is_heard_as_a_bright_front_that_a_fixed_filter_lacks() {
    let hit = sine(1_600.0, 0.5, 0.6);
    let front = |punch: f32| {
        let (out, _) = run([value_of(200.0), punch, 0.5, 0.0], &hit);
        db(rms(&out[at(0.005)..at(0.02)]) / rms(&out[at(0.5)..at(0.6)]))
    };
    let (fixed, punched) = (front(0.0), front(0.8));
    println!("front over the held sound: {fixed:.1} dB at no punch, {punched:.1} dB at 0.8");
    assert!(punched > fixed + 30.0, "{fixed:.1} dB then {punched:.1} dB");
}

#[test]
fn rounds_takes_the_corner_from_a_ringing_peak_to_a_soft_bend() {
    let corner = |rounds: f32| gain([value_of(500.0), 0.0, rounds, 0.0], 500.0);
    let (sharp, middle, round) = (corner(0.0), corner(0.5), corner(1.0));
    println!("gain at the cutoff: {sharp:.1}, {middle:.1}, {round:.1} dB");
    assert!((sharp - 11.1).abs() < 0.5, "{sharp:.1} dB");
    assert!(middle < sharp - 8.0 && middle > round + 8.0, "{middle:.1} dB");
    assert!((round + 12.0).abs() < 0.5, "{round:.1} dB");
    for rounds in [0.0, 1.0] {
        let below = gain([value_of(2_000.0), 0.0, rounds, 0.0], 60.0);
        assert!(below.abs() < 0.2, "far below the cutoff nothing changes: {below:.2} dB");
    }
}

#[test]
fn power_adds_harmonics_before_the_filter_so_the_cutoff_still_darkens_them() {
    let third = |power: f32, cutoff: f32| {
        let (out, _) = run([cutoff, 0.0, 0.5, power], &sine(200.0, 0.5, 1.0));
        let tail = &out[at(0.5)..];
        db(tone(tail, 600.0, SRD) / tone(tail, 200.0, SRD))
    };
    let open: Vec<f64> = [0.0, 0.25, 0.5, 1.0].iter().map(|&p| third(p, 1.0)).collect();
    println!("third harmonic at power 0, 1/4, 1/2, 1: {open:.1?} dB");
    assert!(open[0] < -80.0, "clean at no power: {:.1} dB", open[0]);
    assert!(open.windows(2).all(|w| w[1] > w[0] + 1.0), "{open:.1?}");
    assert!((open[3] + 9.5).abs() < 1.0, "a square wave's third at full power: {:.1} dB", open[3]);
    let dark = third(1.0, value_of(300.0));
    println!("with the cutoff at 300 Hz: {dark:.1} dB");
    assert!(dark < open[3] - 15.0, "{dark:.1} dB");
}

#[test]
fn the_peak_stays_under_twice_full_scale_at_every_corner() {
    let mut worst = (0.0f32, [0.0; 4]);
    for corner in 0..16u32 {
        let p = [0, 1, 2, 3].map(|b| if corner & (1 << b) != 0 { 1.0 } else { 0.0 });
        for hz in [cutoff_hz(p[0], SR), 110.0, 1_000.0] {
            let (out, _) = run(p, &sine(hz, 1.0, 0.5));
            let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(peak.is_finite());
            if peak > worst.0 {
                worst = (peak, p);
            }
        }
    }
    println!("loudest {:.2} at {:?}", worst.0, worst.1);
    assert!(worst.0 <= 2.0, "{worst:?}");
}
