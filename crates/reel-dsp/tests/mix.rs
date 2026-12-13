//! The mix bus measured: level curve, pan law, EQ band gains, bypass and the drive.

use reel_dsp::Frame;
use reel_dsp::mix::{CEILING, Drive, EQ_HZ, Eq, level_db, level_gain, pan_gains};

const RATE: f32 = 48_000.0;

fn sine(hz: f32, amp: f32, frames: usize) -> Vec<Frame> {
    (0..frames)
        .map(|i| {
            let x = amp * (std::f32::consts::TAU * hz * i as f32 / RATE).sin();
            [x, x]
        })
        .collect()
}

fn rms_db(x: &[Frame]) -> f64 {
    let s: f64 = x.iter().map(|f| (f[0] as f64).powi(2)).sum::<f64>() / x.len() as f64;
    10.0 * s.log10()
}

#[test]
fn levels_follow_their_curve_and_80_is_unity() {
    assert_eq!(level_gain(80.0), 1.0, "80 leaves a track as it is");
    assert_eq!(level_gain(0.0), 0.0, "0 is silence");
    assert!((level_db(40.0) + 12.04).abs() < 0.01, "{}", level_db(40.0));
    assert!((level_db(99.0) - 3.70).abs() < 0.01, "{}", level_db(99.0));
    assert!((level_db(20.0) + 24.08).abs() < 0.01);
    assert_eq!(level_gain(f32::NAN), 1.0, "a value that is not a number is unity, never loud");
    assert_eq!(level_gain(500.0), level_gain(99.0));
}

#[test]
fn pan_keeps_power_and_the_centre_is_unity() {
    assert_eq!(pan_gains(0.0), [1.0, 1.0]);
    for p in [-1.0, -0.6, -0.1, 0.3, 0.9, 1.0] {
        let [l, r] = pan_gains(p);
        assert!((l * l + r * r - 2.0).abs() < 1e-5, "equal power at {p}: {l} {r}");
    }
    let [l, r] = pan_gains(-1.0);
    assert!((20.0 * l.log10() - 3.01).abs() < 0.01 && r.abs() < 1e-6, "hard left: +3 dB left, nothing right");
    let [l, r] = pan_gains(0.5);
    assert!(r > l && l > 0.0);
}

fn eq_gain_db(hz: f32, values: [f32; 3], amount: f32) -> f64 {
    let mut eq = Eq::new(RATE);
    let target = Eq::target(values, amount, [true; 3]);
    let mut x = sine(hz, 0.25, 48_000);
    let dry = rms_db(&x[24_000..]);
    eq.process(target, &mut x);
    rms_db(&x[24_000..]) - dry
}

#[test]
fn each_eq_band_reaches_its_gain_at_its_centre() {
    for (band, hz) in [(0, 25.0), (1, EQ_HZ[1]), (2, 18_000.0)] {
        for (v, want) in [(1.0, 12.0), (0.0, -12.0), (0.75, 6.0)] {
            let mut values = [0.5; 3];
            values[band] = v;
            let got = eq_gain_db(hz, values, 1.0);
            assert!((got - want).abs() < 0.5, "band {band} at {hz} Hz set {want} dB measured {got:.2} dB");
        }
    }
    let half = eq_gain_db(EQ_HZ[1], [0.5, 1.0, 0.5], 0.5);
    assert!((half - 6.0).abs() < 0.5, "the amount scales every band: {half:.2}");
    let mid_at_low = eq_gain_db(25.0, [0.5, 1.0, 0.5], 1.0);
    assert!(mid_at_low.abs() < 0.5, "the mid band leaves the lows alone: {mid_at_low:.2}");
}

#[test]
fn eq_at_amount_zero_or_flat_is_bit_transparent_and_a_switched_off_band_is_flat() {
    let x = sine(440.0, 0.5, 4_096);
    for (values, amount, on) in
        [([1.0, 0.0, 1.0], 0.0, [true; 3]), ([0.5; 3], 1.0, [true; 3]), ([1.0; 3], 1.0, [false; 3])]
    {
        let mut eq = Eq::new(RATE);
        let mut y = x.clone();
        eq.process(Eq::target(values, amount, on), &mut y);
        assert_eq!(y, x, "{values:?} amount {amount} on {on:?}");
    }
    let mut eq = Eq::new(RATE);
    let mut y = sine(440.0, 0.5, 48_000);
    eq.process(Eq::target([0.5, 1.0, 0.5], 1.0, [true; 3]), &mut y);
    let mut z = x.clone();
    eq.process(Eq::target([0.5, 1.0, 0.5], 0.0, [true; 3]), &mut z);
    let mut z = x.clone();
    eq.process(Eq::target([0.5, 1.0, 0.5], 0.0, [true; 3]), &mut z);
    assert_eq!(z, x, "turned down to nothing it glides back to a bypass");
}

#[test]
fn drive_reduces_more_as_it_rises_holds_the_ceiling_and_pumps_with_a_long_release() {
    let x = sine(220.0, 0.5, 48_000);
    let mut last = 0.0;
    for drive in [0.25, 0.5, 0.75, 1.0] {
        let mut d = Drive::new(RATE);
        let mut y = x.clone();
        d.process(drive, 0.5, true, &mut y);
        let gr = d.take_reduction();
        assert!(gr < last, "drive {drive}: reduction {gr:.2} dB below {last:.2}");
        last = gr;
        assert!(y.iter().all(|f| f[0].abs() <= CEILING + 1e-6 && f[1].abs() <= CEILING + 1e-6));
        let lift = rms_db(&y[24_000..]) - rms_db(&x[24_000..]);
        assert!(lift > 0.0, "a quiet tone comes up: {lift:.2} dB");
    }
    let mut d = Drive::new(RATE);
    let mut y = x.clone();
    d.process(0.0, 0.5, true, &mut y);
    assert_eq!(y, x, "no drive, no change");
    let after_hit = |release: f32| {
        let mut buf = sine(220.0, 0.9, 4_800);
        buf.extend(sine(220.0, 0.05, 48_000));
        let mut d = Drive::new(RATE);
        d.process(0.5, release, true, &mut buf);
        rms_db(&buf[4_800 + 2_400..4_800 + 9_600])
    };
    assert!(after_hit(1.0) < after_hit(0.0) - 6.0, "a long release holds the level down after a loud hit");
    let mut wide = vec![[0.9, 0.05]; 4_800];
    Drive::new(RATE).process(0.5, 0.5, true, &mut wide);
    let mut apart = vec![[0.9, 0.05]; 4_800];
    Drive::new(RATE).process(0.5, 0.5, false, &mut apart);
    assert!(wide[4_000][1] < apart[4_000][1], "linked, the quiet side follows the loud one down");
}

#[test]
fn drive_glides_to_a_new_setting_and_recovers_from_an_infinite_sample() {
    let mut d = Drive::new(48_000.0);
    let mut quiet = vec![[0.01f32, 0.01]; 4_800];
    d.process(0.0, 0.5, true, &mut quiet);
    let mut buf = vec![[0.01f32, 0.01]; 4_800];
    d.process(1.0, 0.5, true, &mut buf);
    let steps: Vec<f32> = buf.windows(2).map(|w| (w[1][0] / w[0][0]).abs()).collect();
    assert!(steps.iter().all(|&r| r < 1.01), "no jump in gain: {:?}", steps.iter().cloned().fold(0.0, f32::max));
    assert!(buf[4_799][0] > 0.01 * 5.0, "it reaches the new drive: {}", buf[4_799][0]);
    let mut bad = vec![[f32::INFINITY, 0.0]];
    d.process(1.0, 0.5, true, &mut bad);
    let mut after = vec![[0.01f32, 0.01]; 100];
    d.process(1.0, 0.5, true, &mut after);
    assert!(after[99][0] > 0.0, "an infinite sample does not silence the master");
}
