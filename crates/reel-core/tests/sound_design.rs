use reel_core::modulation::{TREMOLO_PITCH, Target};
use reel_core::{Command, EffectKind, Instrument, ModKind, Module, Render, Sound};
use reel_dsp::analysis::{cents, db, harmonic_centroid, peak_freq, rms};
use reel_dsp::lfo::lfo_hz;
use reel_dsp::{Env, Kind, note_hz};

const RATE: f32 = 48_000.0;

/// A steady sine: FM with no modulation, full sustain.
fn sine_sound() -> Sound {
    let env = Env { attack: 0.002, decay: 0.01, sustain: 1.0, release: 0.05 };
    Sound::new("test", Kind::Fm, [0.0, 0.15, 0.0, 0.0], env)
}

fn left(x: &[f32]) -> Vec<f32> {
    x.chunks(2).map(|f| f[0]).collect()
}

fn right(x: &[f32]) -> Vec<f32> {
    x.chunks(2).map(|f| f[1]).collect()
}

/// Plays `note` for `hold` seconds, then renders `total` seconds; returns interleaved stereo.
fn play(sound: &Sound, note: u8, velocity: f32, hold: f32, total: f32) -> Vec<f32> {
    let mut i = Instrument::with_sound(RATE, sound);
    i.apply(Command::NoteOn { note, velocity });
    let mut out = vec![0.0; (total * RATE) as usize * 2];
    let split = (hold * RATE) as usize * 2;
    let (a, b) = out.split_at_mut(split);
    i.render(a, 2);
    i.apply(Command::NoteOff { note });
    i.render(b, 2);
    out
}

fn window(x: &[f32], from: f32, to: f32) -> &[f32] {
    &x[(from * RATE) as usize..(to * RATE) as usize]
}

fn with_effect(kind: EffectKind, params: [f32; 4]) -> Sound {
    let mut s = sine_sound();
    s.effect = Module { kind, params, shifted: [0.0; 4], on: true };
    s
}

#[test]
fn an_effect_switched_off_leaves_the_sound_exactly_as_it_was() {
    let mut s = sine_sound();
    let dry = play(&s, 69, 1.0, 0.3, 0.6);
    s.effect.params = [1.0, 1.0, 1.0, 1.0];
    s.modulator.params = [1.0, 1.0, 1.0, 1.0];
    assert_eq!(play(&s, 69, 1.0, 0.3, 0.6), dry);
}

#[test]
fn delay_leaves_echoes_after_the_note_and_puts_them_left_then_right() {
    let dry = play(&sine_sound(), 69, 1.0, 0.1, 1.5);
    let wet = play(&with_effect(EffectKind::Delay, [0.6, 0.0, 0.5, 0.8]), 69, 1.0, 0.1, 1.5);
    let echo = reel_dsp::fx::delay_seconds(0.6, None).0;
    let (dl, wl, wr) = (left(&dry), left(&wet), right(&wet));
    let first = window(&wl, echo + 0.02, echo + 0.08);
    assert!(rms(window(&dl, echo + 0.02, echo + 0.08)) < 1e-6, "the dry note has ended");
    assert!(db(rms(first)) > -40.0, "the first echo is heard on the left: {:.1} dB", db(rms(first)));
    assert!(rms(window(&wr, echo + 0.02, echo + 0.08)) < 1e-6, "and not on the right");
    let second = window(&wr, 2.0 * echo + 0.02, 2.0 * echo + 0.08);
    assert!(db(rms(second)) > -46.0, "the second echo is on the right: {:.1} dB", db(rms(second)));
}

#[test]
fn reverb_leaves_a_tail_that_lasts_longer_with_size() {
    let tail = |size: f32| {
        let wet = play(&with_effect(EffectKind::Reverb, [0.6, size, 0.3, 0.5]), 69, 1.0, 0.2, 2.5);
        db(rms(window(&left(&wet), 1.2, 1.4)))
    };
    let dry = play(&sine_sound(), 69, 1.0, 0.2, 2.5);
    assert!(rms(window(&left(&dry), 1.2, 1.4)) < 1e-6);
    let (small, big) = (tail(0.2), tail(0.9));
    assert!(big > -70.0, "a big room still rings a second later: {big:.1} dB");
    assert!(big > small + 20.0, "longer with size: {small:.1} then {big:.1} dB");
}

#[test]
fn low_pass_drive_darkens_a_bright_note_and_drive_brightens_it_again() {
    let bright = Sound::new("bright", Kind::Phase, [0.0, 0.85, 0.0, 0.0], sine_sound().env);
    let f0 = note_hz(45.0) as f64;
    let centroid =
        |s: &Sound| harmonic_centroid(window(&left(&play(s, 45, 1.0, 0.5, 0.5)), 0.1, 0.5), f0, 30, RATE as f64);
    let dry = centroid(&bright);
    let mut dark = bright.clone();
    dark.effect = Module { kind: EffectKind::LowPassDrive, params: [0.3, 0.0, 0.0, 0.7], shifted: [0.0; 4], on: true };
    let mut driven = dark.clone();
    driven.effect.params[1] = 1.0;
    let (d, g) = (centroid(&dark), centroid(&driven));
    assert!(d < dry * 0.6, "filtered: centroid {dry:.2} -> {d:.2}");
    assert!(g > d * 1.2, "drive adds harmonics back: {d:.2} -> {g:.2}");
}

fn with_modulator(kind: ModKind, params: [f32; 4], shifted: [f32; 4]) -> Sound {
    let mut s = sine_sound();
    s.modulator = Module { kind, params, shifted, on: true };
    s
}

const STEP: f64 = 0.005;

/// Level of `x` in windows of 5 ms.
fn envelope(x: &[f32]) -> Vec<f64> {
    x.chunks((RATE as f64 * STEP) as usize).map(rms).collect()
}

/// Cycles per second of a slowly moving envelope, from its rises through the middle of its
/// range (with a margin, so ripple does not count twice).
fn rate_of(env: &[f64]) -> f64 {
    let (lo, hi) = env.iter().fold((f64::MAX, 0.0f64), |(a, b), v| (a.min(*v), b.max(*v)));
    let (mid, margin) = (0.5 * (lo + hi), 0.2 * (hi - lo));
    let mut high = env[0] > mid;
    let mut ups = Vec::new();
    for (i, v) in env.iter().enumerate() {
        if !high && *v > mid + margin {
            high = true;
            ups.push(i);
        } else if high && *v < mid - margin {
            high = false;
        }
    }
    let span = (ups[ups.len() - 1] - ups[0]) as f64 * STEP;
    (ups.len() - 1) as f64 / span
}

#[test]
fn tremolo_volume_moves_the_level_at_its_rate_and_depth() {
    for (speed, depth) in [(0.75f32, 0.9f32), (0.6, 0.7)] {
        let s = with_modulator(ModKind::Tremolo, [speed, 0.5, depth, 0.0], [0.0; 4]);
        let x = play(&s, 69, 1.0, 3.0, 3.0);
        let env = envelope(window(&left(&x), 0.2, 3.0));
        let hz = rate_of(&env);
        let want = lfo_hz(speed, None);
        assert!((hz / want - 1.0).abs() < 0.03, "speed {speed}: {hz:.3} Hz, set {want:.3}");
        let (lo, hi) = env.iter().fold((f64::MAX, 0.0f64), |(a, b), v| (a.min(*v), b.max(*v)));
        let d = (depth - 0.5) * 2.0;
        assert!((lo / hi - (1.0 - d as f64)).abs() < 0.05, "depth {d}: level from {lo:.4} to {hi:.4}");
    }
}

#[test]
fn tremolo_pitch_swings_by_its_amount_and_a_negative_amount_inverts_it() {
    let swing = |pitch: f32| {
        let s = with_modulator(ModKind::Tremolo, [0.45, pitch, 0.5, 0.0], [3.0 / 5.0 + 0.01, 0.0, 0.0, 0.0]);
        let x = left(&play(&s, 69, 1.0, 1.2, 1.2));
        let half = (0.5 / lfo_hz(0.45, None)) as f32;
        let at = |t: f32| peak_freq(window(&x, t, t + 0.03), 300.0, 600.0, RATE as f64);
        (cents(at(0.01), 440.0), cents(at(half + 0.01), 440.0))
    };
    let (top, bottom) = swing(1.0);
    let want = TREMOLO_PITCH * 100.0;
    assert!((top - want).abs() < 25.0, "square up {top:.0} cents, want {want}");
    assert!((bottom + want).abs() < 25.0, "square down {bottom:.0} cents");
    let (top, _) = swing(0.0);
    assert!((top + want).abs() < 25.0, "negative amount starts down: {top:.0}");
}

#[test]
fn value_follows_its_rate_moves_its_target_and_restarts_with_each_note_unless_free() {
    let sustain = Target::ALL.iter().position(|t| *t == Target::Envelope).unwrap() as f32 / 3.0 + 0.1;
    let params = [0.55, 0.0, sustain, 2.0 / 4.0 + 0.05];
    let s = with_modulator(ModKind::Value, params, [3.0 / 4.0 + 0.05, 0.0, 0.0, 0.0]);
    let x = left(&play(&s, 69, 1.0, 3.0, 3.0));
    let env = envelope(window(&x, 0.2, 3.0));
    let hz = rate_of(&env);
    let want = lfo_hz(0.55, None);
    assert!((hz / want - 1.0).abs() < 0.03, "{hz:.3} Hz, set {want:.3}");
    let (lo, hi) = env.iter().fold((f64::MAX, 0.0f64), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(lo / hi < 0.1, "amount 0 pulls the sustain to silence at the bottom: {lo:.4} / {hi:.4}");

    for (free, restarts) in [(0.0f32, true), (1.0, false)] {
        let s = with_modulator(ModKind::Value, [0.4, 0.0, sustain, 0.6], [0.0, 0.0, free, 0.0]);
        let mut i = Instrument::with_sound(RATE, &s);
        let mut buf = vec![0.0; 4800 * 2];
        i.apply(Command::NoteOn { note: 60, velocity: 1.0 });
        i.render(&mut buf, 2);
        let before = i.modulator_phase();
        assert!(before > 0.01);
        i.apply(Command::NoteOn { note: 64, velocity: 1.0 });
        let after = i.modulator_phase();
        assert_eq!(after == 0.0, restarts, "free {free}: phase {before} then {after}");
    }
}

#[test]
fn value_follows_the_tempo_when_its_clock_is_set_to_tempo() {
    let s = with_modulator(ModKind::Value, [4.0 / 9.0, 0.0, 0.4, 0.6], [0.0, 1.0, 0.0, 0.0]);
    let mut i = Instrument::with_sound(RATE, &s);
    i.apply(Command::Tempo(120.0));
    i.apply(Command::NoteOn { note: 60, velocity: 1.0 });
    let mut buf = vec![0.0; (RATE as usize / 4) * 2];
    i.render(&mut buf, 2);
    assert!((i.modulator_phase() - 0.5).abs() < 0.01, "a quarter note at 120 BPM: 2 Hz: {}", i.modulator_phase());
}

#[test]
fn velocity_scales_the_target_and_the_volume() {
    let fm = |velocity_volume: f32, target: f32| {
        let mut s = Sound::new("fm", Kind::Fm, [0.0, 0.15, 0.0, 0.0], sine_sound().env);
        let params = [1.0, velocity_volume, target, 0.0];
        s.modulator = Module { kind: ModKind::Velocity, params, shifted: [0.0; 4], on: true };
        s
    };
    let f0 = note_hz(57.0) as f64;
    let centroid =
        |s: &Sound, v: f32| harmonic_centroid(window(&left(&play(s, 57, v, 0.3, 0.3)), 0.05, 0.3), f0, 20, RATE as f64);
    let (soft, hard) = (centroid(&fm(0.0, 0.0), 0.2), centroid(&fm(0.0, 0.0), 1.0));
    assert!(hard > soft * 1.3, "velocity drives the FM amount: soft {soft:.2}, hard {hard:.2}");
    let level = |curve: f32, v: f32| rms(window(&left(&play(&fm(curve, 0.9), 57, v, 0.3, 0.3)), 0.05, 0.3));
    let flat = level(0.0, 0.2) / level(0.0, 1.0);
    assert!((flat - 1.0).abs() < 0.02, "volume 0: velocity does not change the level: {flat:.3}");
    let full = level(1.0, 0.2) / level(1.0, 1.0);
    assert!((full - 0.2).abs() < 0.02, "volume 100: level follows velocity: {full:.3}");
}

#[test]
fn rates_and_echo_times_hold_at_44_1_khz() {
    let rate = 44_100.0;
    let s = with_modulator(ModKind::Value, [4.0 / 9.0, 0.0, 0.4, 0.6], [0.0, 1.0, 0.0, 0.0]);
    let mut i = Instrument::with_sound(rate, &s);
    i.apply(Command::Tempo(120.0));
    i.apply(Command::NoteOn { note: 60, velocity: 1.0 });
    let mut buf = vec![0.0; (rate as usize / 4) * 2];
    i.render(&mut buf, 2);
    assert!((i.modulator_phase() - 0.5).abs() < 0.01, "{}", i.modulator_phase());

    let mut s = with_effect(EffectKind::Delay, [0.3, 0.0, 0.0, 1.0]);
    s.env = Env { attack: 0.0005, decay: 0.002, sustain: 0.0, release: 0.001 };
    let mut i = Instrument::with_sound(rate, &s);
    let mut out = vec![0.0; rate as usize * 2];
    i.render(&mut out[..8820], 2);
    i.apply(Command::NoteOn { note: 69, velocity: 1.0 });
    i.render(&mut out, 2);
    let l = left(&out);
    let echo = reel_dsp::fx::delay_seconds(0.3, None).0;
    let onset = |from: usize| (from..l.len()).find(|&k| l[k].abs() > 1e-3).unwrap();
    let first = onset(0);
    let second = onset(first + (0.5 * echo * rate) as usize);
    let measured = (second - first) as f32 / rate;
    assert!((measured - echo).abs() < 2.0 / rate, "echo at {measured:.5} s, set {echo:.5} s");
}

#[test]
fn switching_off_a_modulator_on_the_envelope_gives_held_notes_their_envelope_back() {
    let sustain_target = 1.0 / 3.0 + 0.1;
    let mut s = with_modulator(ModKind::Value, [0.0, 0.0, sustain_target, 2.0 / 4.0 + 0.05], [0.0; 4]);
    s.env.decay = 0.02;
    let mut i = Instrument::with_sound(RATE, &s);
    i.apply(Command::NoteOn { note: 69, velocity: 1.0 });
    let mut buf = vec![0.0; 9600 * 2];
    i.render(&mut buf, 2);
    let pulled = rms(window(&left(&buf), 0.15, 0.2));
    s.modulator.on = false;
    i.apply(s.command());
    i.render(&mut buf, 2);
    let back = rms(window(&left(&buf), 0.15, 0.2));
    assert!(back > pulled * 1.5, "the sustain returns once the modulator is off: {pulled:.4} then {back:.4}");
}

#[test]
fn the_bit_pattern_engine_follows_the_machine_number_it_is_given() {
    let env = Env { attack: 0.002, decay: 0.01, sustain: 1.0, release: 0.05 };
    let sound = Sound::new("test", Kind::Bits, [1.0, 0.0, 0.5, 0.0], env);
    let play = |number: u64| {
        let (_panel, audio, _threads) = reel_tape::live::link(Default::default());
        let mut m = reel_core::Machine::new(RATE, audio).with_machine_number(number);
        m.apply(sound.command());
        m.apply(Command::NoteOn { note: 57, velocity: 1.0 });
        let mut out = vec![0.0; RATE as usize * 2];
        m.render(&mut out, 2);
        left(&out)
    };
    let (a, b) = (play(1), play(2));
    assert!(a == play(1), "the same number plays the same");
    assert!(a != b, "another number plays another row");
    for x in [&a, &b] {
        let f = peak_freq(window(x, 0.2, 1.0), 215.0, 225.0, RATE as f64);
        assert!(cents(f, 220.0).abs() < 1.0, "in tune: {f:.2} Hz");
    }
}
