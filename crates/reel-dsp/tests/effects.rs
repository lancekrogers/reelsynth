use reel_dsp::Frame;
use reel_dsp::analysis::{db, rms};
use reel_dsp::fx::{Delay, Drive, Effects, FxKind, Reverb, cutoff_hz, delay_seconds, reverb_seconds};

const SR: f32 = 44_100.0;

fn impulse(n: usize) -> Vec<Frame> {
    let mut v = vec![[0.0; 2]; n];
    v[0] = [1.0, 1.0];
    v
}

fn sine(hz: f32, n: usize, amp: f32) -> Vec<Frame> {
    (0..n)
        .map(|i| {
            let x = amp * (std::f32::consts::TAU * hz * i as f32 / SR).sin();
            [x, x]
        })
        .collect()
}

fn channel(v: &[Frame], c: usize) -> Vec<f32> {
    v.iter().map(|f| f[c]).collect()
}

/// Positions and values of the peaks above `floor` in one channel, after `from`.
fn peaks(x: &[f32], from: usize, floor: f32) -> Vec<(usize, f32)> {
    (from.max(1)..x.len() - 1)
        .filter(|&i| x[i].abs() > floor && x[i].abs() >= x[i - 1].abs() && x[i].abs() > x[i + 1].abs())
        .map(|i| (i, x[i]))
        .collect()
}

const KINDS: [FxKind; 11] = [
    FxKind::Delay,
    FxKind::Reverb,
    FxKind::Drive,
    FxKind::DynamicLowPass,
    FxKind::Coil,
    FxKind::Plate,
    FxKind::DualFilter,
    FxKind::Codec,
    FxKind::SidebandDelay,
    FxKind::Phaser,
    FxKind::Reducer,
];

#[test]
fn delay_echoes_land_at_the_set_time_and_fall_by_the_feedback_each_time() {
    for (time, feedback) in [(0.3f32, 0.5f32), (0.6, 0.8), (0.1, 0.25)] {
        let mut d = Delay::new(SR);
        let p = [time, 0.0, feedback, 1.0];
        d.set(p, None);
        let secs = delay_seconds(time, None).0;
        let t = (secs * SR) as f64;
        let mut buf = impulse((t * 5.5) as usize);
        d.process(&mut buf);
        let (l, r) = (channel(&buf, 0), channel(&buf, 1));
        let fb = feedback * 0.95;
        for n in 1..=5usize {
            let at = n as f64 * t;
            let ch = if n % 2 == 1 { &l } else { &r };
            let other = if n % 2 == 1 { &r } else { &l };
            let found = peaks(ch, 2, 1e-4).into_iter().find(|(i, _)| (*i as f64 - at).abs() <= 2.0);
            let (i, _) = found.unwrap_or_else(|| panic!("time {time}: echo {n} missing near {at}"));
            assert!((i as f64 - at).abs() <= 1.0, "echo {n} at {i}, set {at}");
            let lo = at.round() as usize;
            let v: f32 = ch[lo - 6..=lo + 6].iter().sum();
            let want = fb.powi(n as i32 - 1);
            assert!((v - want).abs() < 1e-3 * want.max(0.01), "echo {n}: {v} want {want}");
            assert!(other[i].abs() < 1e-6, "echo {n} is on one side only (ping-pong)");
        }
    }
}

#[test]
fn delay_follows_the_tempo_in_beat_divisions() {
    let (s, i) = delay_seconds(0.7, Some(100.0));
    assert_eq!(i, Some(7));
    assert!((s - 0.6).abs() < 1e-6, "a quarter note at 100 BPM is 0.6 s: {s}");
    let (eighth, _) = delay_seconds(0.4, Some(120.0));
    assert!((eighth - 0.25).abs() < 1e-6, "{eighth}");
}

#[test]
fn delay_wobble_moves_the_echo_time_only_when_speed_is_up() {
    let echo_at = |speed: f32, offset: usize| {
        let mut d = Delay::new(SR);
        d.set([0.2, speed, 0.0, 1.0], None);
        let mut buf = vec![[0.0; 2]; offset + 4000];
        buf[offset] = [1.0, 1.0];
        d.process(&mut buf);
        let l = channel(&buf, 0);
        let i = (offset + 1..l.len()).max_by(|a, b| l[*a].abs().total_cmp(&l[*b].abs())).unwrap();
        i - offset
    };
    let still: Vec<usize> = (0..4).map(|k| echo_at(0.0, 3000 * k + 10)).collect();
    assert!(still.windows(2).all(|w| w[0] == w[1]), "{still:?}");
    let moving: Vec<usize> = (0..6).map(|k| echo_at(0.9, 2111 * k + 10)).collect();
    let spread = moving.iter().max().unwrap() - moving.iter().min().unwrap();
    assert!(spread >= 10, "the echo time wobbles: {moving:?}");
}

/// Time for the impulse response's energy to fall 60 dB, from the slope between -5 and -25 dB
/// of its backward-integrated decay.
fn rt60(ir: &[f32]) -> f64 {
    let mut tail: Vec<f64> = ir
        .iter()
        .rev()
        .scan(0.0, |a, x| {
            *a += (*x as f64) * (*x as f64);
            Some(*a)
        })
        .collect();
    tail.reverse();
    let total = tail[0];
    let at = |dbv: f64| tail.iter().position(|e| 10.0 * (e / total).log10() < dbv).unwrap() as f64;
    (at(-25.0) - at(-5.0)) / SR as f64 * 3.0
}

#[test]
fn reverb_decay_time_rises_with_size() {
    let mut last = 0.0;
    for size in [0.1f32, 0.4, 0.7, 1.0] {
        let mut r = Reverb::new(SR);
        r.set([1.0, size, 0.0, 1.0]);
        let mut buf = impulse((SR * 10.0) as usize);
        r.process(&mut buf);
        let t = rt60(&channel(&buf, 0));
        let want = reverb_seconds(size) as f64;
        assert!(t > last * 1.3, "size {size}: {t:.2} s, not longer than {last:.2} s");
        assert!((t / want - 1.0).abs() < 0.25, "size {size}: measured {t:.2} s, set {want:.2} s");
        last = t;
    }
}

#[test]
fn reverb_damping_darkens_the_tail_and_mix_zero_is_dry() {
    let tail_hf = |damping: f32| {
        let mut r = Reverb::new(SR);
        r.set([1.0, 0.6, damping, 1.0]);
        let mut buf = impulse((SR * 1.5) as usize);
        r.process(&mut buf);
        let x = channel(&buf, 0);
        let diff: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect();
        db(rms(&diff[(SR * 0.5) as usize..])) - db(rms(&x[(SR * 0.5) as usize..]))
    };
    assert!(tail_hf(1.0) < tail_hf(0.0) - 6.0, "{} vs {}", tail_hf(1.0), tail_hf(0.0));
    let mut r = Reverb::new(SR);
    r.set([0.5, 0.5, 0.5, 0.0]);
    let dry = sine(440.0, 4410, 0.5);
    let mut wet = dry.clone();
    r.clear();
    r.process(&mut wet);
    assert_eq!(wet, dry);
}

/// Level of a steady sine at `hz` through the filter, relative to its level in.
fn through(d: &mut Drive, hz: f32) -> f64 {
    d.clear();
    let mut buf = sine(hz, (SR * 0.5) as usize, 0.01);
    d.process(&mut buf);
    let x = channel(&buf, 0);
    db(rms(&x[(SR * 0.25) as usize..])) - db(0.01 / 2f64.sqrt())
}

#[test]
fn low_pass_attenuates_an_octave_above_cutoff_as_its_slope_says() {
    for cut in [0.3f32, 0.5, 0.7] {
        let mut d = Drive::new(SR);
        d.set([cut, 0.0, 0.0, 1.0 / 1.5]);
        let fc = cutoff_hz(cut, SR);
        let pass = through(&mut d, fc / 8.0);
        assert!(pass.abs() < 0.5, "cutoff {fc}: passband {pass:.2} dB");
        let octave = through(&mut d, fc * 2.0) - pass;
        let want = db(d.response(fc * 2.0) as f64);
        assert!((octave - want).abs() < 2.0, "cutoff {fc:.0}: {octave:.1} dB an octave up, expected {want:.1}");
        assert!((-14.5..-10.0).contains(&octave), "two-pole slope at {fc:.0}: {octave:.1} dB");
        let two = through(&mut d, fc * 4.0) - pass;
        let want_two = db(d.response(fc * 4.0) as f64);
        assert!((two - want_two).abs() < 2.0, "two octaves up: {two:.1} dB, expected {want_two:.1}");
        assert!(octave - two > 10.0, "at least 10 dB more per octave beyond: {octave:.1} then {two:.1}");
    }
}

#[test]
fn resonance_lifts_the_cutoff_and_drive_adds_harmonics() {
    let mut d = Drive::new(SR);
    d.set([0.5, 0.0, 0.0, 1.0 / 1.5]);
    let fc = cutoff_hz(0.5, SR);
    let flat = through(&mut d, fc);
    d.set([0.5, 0.0, 1.0, 1.0 / 1.5]);
    let peak = through(&mut d, fc);
    assert!(peak > flat + 15.0, "resonance at cutoff: {flat:.1} then {peak:.1} dB");

    let third = |drive: f32| {
        let mut d = Drive::new(SR);
        d.set([1.0, drive, 0.0, 0.7]);
        let mut buf = sine(200.0, 44_100, 0.5);
        d.process(&mut buf);
        let x = channel(&buf, 0);
        reel_dsp::analysis::tone(&x[4410..], 600.0, SR as f64) / reel_dsp::analysis::tone(&x[4410..], 200.0, SR as f64)
    };
    assert!(third(0.0) < 1e-3, "clean at no drive: {}", third(0.0));
    assert!(third(0.8) > 0.05, "drive adds a third harmonic: {}", third(0.8));
}

#[test]
fn no_effect_makes_nan_or_runs_away_at_its_corners() {
    let loud = sine(3000.0, 44_100, 4.0);
    for kind in KINDS {
        for corner in 0..16u32 {
            let p = [0, 1, 2, 3].map(|b| if corner & (1 << b) != 0 { 1.0 } else { 0.0 });
            for synced in [false, true] {
                let mut fx = Effects::new(SR);
                let mut buf = loud.clone();
                fx.process(Some(kind), p, 400.0, synced, &mut buf);
                let mut silence = vec![[0.0; 2]; 88_200];
                fx.process(Some(kind), p, 400.0, synced, &mut silence);
                let worst = buf.iter().chain(&silence).flatten().fold(0.0f32, |a, x| a.max(x.abs()));
                assert!(worst.is_finite(), "{kind:?} {p:?}: not finite");
                assert!(worst < 50.0, "{kind:?} {p:?}: {worst}");
                let end = rms(&channel(&silence[silence.len() - 4410..], 0));
                assert!(end < 4.0, "{kind:?} {p:?} does not run away: {end}");
            }
        }
    }
}

/// The largest jump between neighbouring samples of either channel.
fn largest_step(v: &[Frame]) -> f32 {
    v.windows(2).map(|w| (w[1][0] - w[0][0]).abs().max((w[1][1] - w[0][1]).abs())).fold(0.0, f32::max)
}

#[test]
fn switching_an_effect_on_or_off_or_moving_the_room_size_does_not_click() {
    let tone = 200.0;
    let amp = 0.5;
    let smooth = amp * std::f32::consts::TAU * tone / SR;
    for kind in KINDS {
        let mut e = Effects::new(SR);
        let mut x = sine(tone, 44_100, amp);
        let p = [0.5, 0.6, 0.6, 1.0];
        for (b, chunk) in x.chunks_mut(64).enumerate() {
            let on = (b / 80) % 2 == 1;
            e.process(on.then_some(kind), p, 120.0, false, chunk);
        }
        let worst = largest_step(&x);
        let block = 80 * 64;
        let steady_on = largest_step(&x[block + 2000..2 * block]);
        let bound = 1.5 * steady_on.max(smooth);
        assert!(worst < bound, "{kind:?}: a step of {worst:.4} where the steady sound moves at most {steady_on:.4}");
    }
    for kind in [FxKind::Reverb, FxKind::Coil] {
        let moved = |moving: bool| {
            let mut e = Effects::new(SR);
            let mut x = sine(tone, 44_100, amp);
            for (b, chunk) in x.chunks_mut(64).enumerate() {
                let size = if moving { 0.5 + 0.5 * (b as f32 * 0.2).sin() } else { 0.5 };
                e.process(Some(kind), [0.6, size, 0.3, 1.0], 120.0, false, chunk);
            }
            let x = &x[4410..];
            let peak = x.iter().map(|f| f[0].abs().max(f[1].abs())).fold(0.0, f32::max);
            largest_step(x) / peak
        };
        let (still, moving) = (moved(false), moved(true));
        let what = format!("{kind:?} size moving every block: steps of {moving:.4} of the peak, still {still:.4}");
        assert!(moving < 1.5 * still, "{what}");
    }
}

#[test]
fn tempo_divisions_grow_with_each_detent() {
    let d: Vec<f64> = reel_dsp::fx::DIVISIONS.iter().map(|(beats, _)| *beats).collect();
    assert!(d.windows(2).all(|w| w[1] > w[0]), "{d:?}");
    let b: Vec<f64> = reel_dsp::lfo::SYNC_BEATS.iter().map(|(beats, _)| *beats).collect();
    assert!(b.windows(2).all(|w| w[1] < w[0]), "a modulator's speed rises with each detent: {b:?}");
}

#[test]
fn an_effect_faded_in_is_heard_alone_at_either_rate() {
    for rate in [44_100.0, 48_000.0] {
        for block in [64, 256] {
            let mut e = Effects::new(rate);
            let p = [0.5, 0.5, 0.5, 1.0];
            for quiet in vec![[0.0; 2]; 64_000].chunks_mut(block) {
                e.process(Some(FxKind::Coil), p, 120.0, false, quiet);
            }
            let mut x = sine(1000.0, 256, 0.5);
            x.chunks_mut(block).for_each(|c| e.process(Some(FxKind::Coil), p, 120.0, false, c));
            let dry = x.iter().fold(0.0f32, |m, f| m.max(f[0].abs()));
            assert!(dry < 5e-5, "{dry:e} of the dry sound at {rate} Hz in blocks of {block}, before the first return");
        }
    }
}
