//! The follower, the randomiser and the MIDI controllers: how far each moves a value, when, and
//! that neither the block size nor the sample rate changes it.

use reel_core::intake::{Hearing, intake_link, live};
use reel_core::modulation::{
    FOLLOW_FLOOR_DB, MAIN_BEHIND, MAIN_PITCH, Target, contour, destination, options, push_of, randomised, route,
};
use reel_core::{Command, EffectKind, Instrument, Machine, ModKind, Module, Render, Sound, preset};
use reel_dsp::analysis::{cents, db, harmonic_centroid, peak_freq, rms, tone};
use reel_dsp::lfo::{Shape, lfo_hz};
use reel_dsp::{Env, Frame, Kind, note_hz};

const RATE: f32 = 48_000.0;
const HELD: Env = Env { attack: 0.002, decay: 0.02, sustain: 1.0, release: 0.02 };
const FULL: f32 = 1.0;
const NONE: f32 = 0.5;

/// The middle of choice `i` of `n`.
fn pick(i: usize, n: usize) -> f32 {
    (i as f32 + 0.5) / n as f32
}

fn to(t: Target) -> f32 {
    pick(Target::WITH_MAIN.iter().position(|x| *x == t).unwrap(), 4)
}

const VOLUME: f32 = 0.5 / 3.0;
const PAN: f32 = 1.5 / 3.0;
const PITCH: f32 = 2.5 / 3.0;

const INPUT: usize = 0;
const ENVELOPE: usize = 1;
const SUM: usize = 2;

fn tone_sound(env: Env) -> Sound {
    Sound::new("tone", Kind::Fm, [0.0, 0.15, 0.0, 0.0], env)
}

fn with(env: Env, kind: ModKind, params: [f32; 4], shifted: [f32; 4]) -> Sound {
    Sound { modulator: Module { kind, params, shifted, on: true }, ..tone_sound(env) }
}

fn follower(env: Env, source: usize, amount: f32, target: Target, value: f32) -> Sound {
    with(env, ModKind::Follower, [pick(source, 3), amount, to(target), value], [0.0; 4])
}

fn on(note: u8) -> Command {
    Command::NoteOn { note, velocity: 1.0 }
}

/// Plays `r` in blocks of `block`, each event on its frame.
fn run(r: &mut impl Render<Command = Command>, events: &[(usize, Command)], frames: usize, block: usize) -> Vec<Frame> {
    let mut out = vec![0.0f32; frames * 2];
    let (mut at, mut next) = (0, 0);
    while at < frames {
        while next < events.len() && events[next].0 <= at {
            r.apply(events[next].1);
            next += 1;
        }
        let until = events.get(next).map_or(frames, |e| e.0.min(frames));
        let n = block.min(until - at);
        r.render(&mut out[at * 2..(at + n) * 2], 2);
        at += n;
    }
    out.as_chunks::<2>().0.to_vec()
}

fn hold(s: &Sound, rate: f32, seconds: f32) -> Vec<Frame> {
    run(&mut Instrument::with_sound(rate, s), &[(0, on(69))], (seconds * rate) as usize, 256)
}

fn left(x: &[Frame]) -> Vec<f32> {
    x.iter().map(|f| f[0]).collect()
}

fn part(x: &[Frame], rate: f32, from: f32, to: f32) -> &[Frame] {
    &x[(from * rate) as usize..(to * rate) as usize]
}

/// Where `x` is panned: -1 left to 1 right.
fn pan(x: &[Frame]) -> f64 {
    let [l, r] = [0, 1].map(|c| rms(&x.iter().map(|f| f[c]).collect::<Vec<_>>()));
    if r > l { 1.0 - l / r } else { r / l - 1.0 }
}

fn pitch(x: &[Frame], rate: f32) -> f64 {
    cents(peak_freq(&left(x), 200.0, 900.0, rate as f64), 440.0)
}

#[test]
fn a_follower_of_the_envelope_moves_the_main_out_by_its_amount_of_the_level() {
    for sustain in [0.25f32, 0.5, 0.8] {
        let env = Env { sustain, ..HELD };
        let plain = rms(&left(part(&hold(&tone_sound(env), RATE, 1.0), RATE, 0.5, 1.0)));
        for (amount, want) in [(FULL, sustain), (0.0, 1.0 - sustain), (0.75, 0.5 + 0.5 * sustain)] {
            let x = hold(&follower(env, ENVELOPE, amount, Target::Main, VOLUME), RATE, 1.0);
            let level = rms(&left(part(&x, RATE, 0.5, 1.0))) / plain;
            assert!((level - want as f64).abs() < 0.005, "volume at sustain {sustain}, amount {amount}: {level}");
        }
        for (amount, sign) in [(FULL, 1.0), (0.0, -1.0)] {
            let x = hold(&follower(env, ENVELOPE, amount, Target::Main, PAN), RATE, 1.0);
            let p = pan(part(&x, RATE, 0.5, 1.0));
            assert!((p - sign * sustain as f64).abs() < 0.005, "pan {p}");
            let x = hold(&follower(env, ENVELOPE, amount, Target::Main, PITCH), RATE, 1.0);
            let c = pitch(part(&x, RATE, 0.5, 1.0), RATE);
            assert!((c - sign * 100.0 * MAIN_PITCH * sustain as f64).abs() < 2.0, "pitch {c}");
        }
    }
}

#[test]
fn a_follower_takes_an_engine_envelope_or_effect_value_to_where_the_amount_says() {
    let f0 = note_hz(69.0) as f64;
    let color = |s: &Sound| {
        let x = hold(s, RATE, 1.0);
        let x = left(part(&x, RATE, 0.5, 1.0));
        (harmonic_centroid(&x, f0, 20, RATE as f64), db(rms(&x)))
    };
    let env = Env { sustain: 0.5, ..HELD };
    let base = {
        let mut s = tone_sound(env);
        s.engine = Kind::Phase;
        s.params = [0.0, 0.3, 0.0, 0.0];
        s.effect = Module { on: true, params: [0.3, 0.0, 0.0, 0.7], ..Module::off(EffectKind::LowPassDrive) };
        s
    };
    let moved = |target: Target, value: usize| {
        let m = follower(env, ENVELOPE, 0.9, target, pick(value, 4)).modulator;
        color(&Sound { modulator: m, ..base.clone() })
    };
    let still = |f: &dyn Fn(&mut Sound)| {
        let mut s = base.clone();
        f(&mut s);
        color(&s)
    };
    let was = color(&base);
    for (what, got, want) in [
        ("engine", moved(Target::Engine, 1), still(&|s| s.params[1] = 0.7)),
        ("effect", moved(Target::Effect, 0), still(&|s| s.effect.params[0] = 0.7)),
        ("envelope", moved(Target::Envelope, 2), still(&|s| s.env.sustain = 0.9)),
    ] {
        assert!((got.0 / want.0 - 1.0).abs() < 0.01 && (got.1 - want.1).abs() < 0.05, "{what}: {got:?}, set {want:?}");
        assert!((got.0 / was.0 - 1.0).abs() > 0.1 || (got.1 - was.1).abs() > 1.0, "{what} moved from {was:?}");
    }
}

#[test]
fn the_followed_envelope_rises_and_falls_in_the_sounds_own_times_over_all_its_keys() {
    let env = Env { attack: 0.4, decay: 0.5, sustain: 1.0, release: 0.6 };
    let s = follower(env, ENVELOPE, FULL, Target::Main, PAN);
    let at = |t: f32| (t * RATE) as usize;
    let events = [
        (0, on(69)),
        (at(0.6), on(76)),
        (at(1.6), Command::NoteOff { note: 69 }),
        (at(2.0), Command::NoteOff { note: 76 }),
    ];
    let x = run(&mut Instrument::with_sound(RATE, &s), &events, at(2.5), 256);
    let p = |t: f32| pan(part(&x, RATE, t - 0.01, t + 0.01));
    assert!((p(0.1) - 0.25).abs() < 0.02 && (p(0.2) - 0.5).abs() < 0.02, "rises in 0.4 s: {} {}", p(0.1), p(0.2));
    assert!(p(0.5) > 0.99 && p(1.9) > 0.99, "stays while any key is down");
    let fell = 10f64.powf(-3.0 * 0.2 / 0.6);
    assert!((p(2.2) - fell).abs() < 0.02, "falls 60 dB in 0.6 s: {} against {fell}", p(2.2));
}

/// `s` with a sine of peak `level` at `hz` coming in, and `keys` played.
fn fed(
    s: &Sound,
    rate: f32,
    hearing: Hearing,
    level: f32,
    hz: f64,
    keys: &[(usize, Command)],
    block: usize,
) -> Vec<Frame> {
    let (mut link, feed) = intake_link();
    let mut inst = Instrument::with_sound(rate, s).with_intake(feed);
    let (mut tx, frames) = live(rate as u32, 2.0);
    link.send(Some(frames));
    inst.apply(Command::Hearing(hearing));
    let mut out = Vec::new();
    for k in 0..(1.2 * rate) as usize / block {
        for i in 0..block {
            let t = (k * block + i) as f64 / rate as f64;
            let _ = tx.push([level * (std::f64::consts::TAU * hz * t).sin() as f32; 2]);
        }
        let due: Vec<_> = if k == 0 { keys.iter().map(|e| (0, e.1)).collect() } else { vec![] };
        out.extend(run(&mut inst, &due, block, block));
    }
    out
}

#[test]
fn a_follower_of_the_input_moves_its_value_evenly_in_db_at_any_rate_and_block() {
    let s = follower(HELD, INPUT, FULL, Target::Main, PAN);
    let quiet = |db_: f32| 10f32.powf(-db_ / 20.0);
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        for block in [64, 333, 1_024] {
            for down in [0.0, 12.0, 24.0, 36.0] {
                let x = fed(&s, rate, Hearing::default(), quiet(down), 300.0, &[(0, on(69))], block);
                let p = pan(part(&x, rate, 0.8, 1.1));
                let want = 1.0 - (down / FOLLOW_FLOOR_DB) as f64;
                assert!((p - want).abs() < 0.01, "{rate} Hz, {block}: {down} dB down moves it {p}, want {want}");
            }
        }
    }
    let loud = Hearing { gain: 2.0, ..Hearing::default() };
    let x = fed(&s, RATE, loud, quiet(24.0), 300.0, &[(0, on(69))], 256);
    let p = pan(part(&x, RATE, 0.8, 1.1));
    assert!((p - 0.625).abs() < 0.01, "the input's gain counts: {p}");
    let x = fed(&s, RATE, Hearing::default(), quiet(60.0), 300.0, &[(0, on(69))], 256);
    assert!(pan(part(&x, RATE, 0.8, 1.1)).abs() < 1e-3, "noise under the floor moves nothing");
    let x = hold(&s, RATE, 1.0);
    assert!(pan(&x[4_800..]).abs() < 1e-6, "nor does an input that is closed");
}

#[test]
fn a_follower_of_the_input_keeps_listening_after_the_key_is_up() {
    let s = follower(Env { release: 4.0, ..HELD }, INPUT, FULL, Target::Main, PAN);
    let (mut link, feed) = intake_link();
    let mut inst = Instrument::with_sound(RATE, &s).with_intake(feed);
    let (mut tx, frames) = live(RATE as u32, 2.0);
    link.send(Some(frames));
    let mut out = Vec::new();
    for k in 0..200 {
        for i in 0..256 {
            let t = (k * 256 + i) as f64 / RATE as f64;
            let _ = tx.push([(std::f64::consts::TAU * 300.0 * t).sin() as f32; 2]);
        }
        let key = [(0, if k == 0 { on(69) } else { Command::NoteOff { note: 69 } })];
        out.extend(run(&mut inst, if k == 0 || k == 90 { &key } else { &[] }, 256, 256));
    }
    for (from, to) in [(0.3, 0.45), (0.6, 1.0)] {
        let x = part(&out, RATE, from, to);
        assert!((pan(x) - 1.0).abs() < 0.01 && rms(&x.iter().map(|f| f[1]).collect::<Vec<_>>()) > 1e-3);
    }
}

#[test]
fn the_input_a_follower_listens_to_is_never_heard() {
    let s = follower(HELD, INPUT, FULL, Target::Engine, pick(0, 4));
    let always = Hearing { always: true, ..Hearing::default() };
    let x = fed(&s, RATE, always, 0.9, 1_234.0, &[], 256);
    assert!(x.iter().all(|f| *f == [0.0; 2]), "silent with no key, even when the input would always be heard");
    let x = fed(&s, RATE, always, 0.9, 1_234.0, &[(0, on(69))], 256);
    let x = left(part(&x, RATE, 0.5, 1.1));
    let heard = tone(&x, 440.0, RATE as f64);
    let leak = tone(&x, 1_234.0, RATE as f64);
    assert!(leak < heard * 1e-3, "the note alone is heard: {leak} of the input against {heard}");
}

fn machine(rate: f32, s: &Sound) -> Machine {
    let (_panel, audio, _threads) = reel_tape::live::link(Default::default());
    let mut m = Machine::new(rate, audio);
    m.apply(s.command());
    m
}

#[test]
fn a_follower_of_the_sum_moves_by_what_reaches_the_main_out_a_fixed_time_before() {
    let s = follower(HELD, SUM, FULL, Target::Main, PITCH);
    for rate in [44_100.0f32, 48_000.0, 96_000.0] {
        for block in [64, 480, 1_024] {
            let x = run(&mut machine(rate, &s), &[(0, on(69))], rate as usize, block);
            let peak = part(&x, rate, 0.5, 1.0).iter().fold(0.0f32, |m, f| m.max(f[0].abs()));
            let c = pitch(part(&x, rate, 0.5, 1.0), rate);
            let want = 100.0 * MAIN_PITCH * push_of(peak) as f64;
            assert!(want > 600.0 && (c - want).abs() < 8.0, "{rate} Hz, {block}: {c:.0} cents, peak says {want:.0}");
            let early = pitch(part(&x, rate, 0.002, MAIN_BEHIND as f32), rate);
            assert!(early.abs() < 15.0, "still where it was set for the first 24 ms: {early}");
        }
    }
}

#[test]
fn the_sum_is_everything_mixed_not_only_the_sound_that_follows_it() {
    use reel_core::mixer::Mix;
    let s = follower(HELD, SUM, FULL, Target::Main, PAN);
    let at = |volume: f32| {
        let mut m = machine(RATE, &s);
        m.apply(Command::Mix(Mix { volume, ..Mix::default() }));
        pan(part(&run(&mut m, &[(0, on(69))], RATE as usize, 256), RATE, 0.5, 1.0))
    };
    assert!(at(80.0) > 0.3);
    assert!((at(80.0) - at(40.0)).abs() < 1e-4, "the volume knob changes what is heard, not the sound");
    let mut quiet = Mix::default();
    quiet.out.left *= 0.3;
    quiet.out.right *= 0.3;
    let mut m = machine(RATE, &s);
    m.apply(Command::Mix(quiet));
    let p = pan(part(&run(&mut m, &[(0, on(69))], RATE as usize, 256), RATE, 0.5, 1.0));
    assert!(p < at(80.0) - 0.1, "a quieter master moves it less: {p}");
}

/// The pan of every `step` seconds of `x`.
fn trace(x: &[Frame], rate: f32, step: f32) -> Vec<f64> {
    x.chunks((step * rate) as usize).map(pan).collect()
}

fn speed_of(hz: f64) -> f32 {
    ((hz / 0.05).ln() / 400f64.ln()) as f32
}

#[test]
fn the_randomiser_steps_at_its_speed_within_its_amount() {
    for hz in [2.0, 5.0] {
        for amount in [0.3f32, 1.0] {
            let speed = speed_of(hz);
            let s =
                with(HELD, ModKind::Randomiser, [speed, amount, to(Target::Main), NONE], [pick(2, 4), 0.0, 0.0, 0.0]);
            let seconds = 20.0;
            let t = trace(&hold(&s, RATE, seconds), RATE, 0.01);
            let jumps: Vec<usize> = (1..t.len() - 1)
                .filter(|&i| (t[i + 1] - t[i - 1]).abs() > 0.004 && (t[i] - t[i - 1]).abs() > 0.002)
                .collect();
            let mut steps = 0;
            let mut last = 0;
            for j in jumps {
                if steps == 0 || j - last > 3 {
                    steps += 1;
                }
                last = j;
            }
            let want = lfo_hz(speed, None) * seconds as f64 - 1.0;
            assert!((steps as f64 - want).abs() <= want * 0.06 + 1.0, "{hz} Hz: {steps} steps in 20 s, want {want:.0}");
            let settled = &t[2..];
            let (lo, hi) = settled.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            assert!(hi <= amount as f64 + 0.01 && lo >= -(amount as f64) - 0.01, "within {amount}: {lo} to {hi}");
            assert!(hi - lo > 1.3 * amount as f64, "and using it: {lo} to {hi}");
        }
    }
}

#[test]
fn the_randomiser_moves_every_value_of_a_target_or_only_the_one_picked() {
    let moved = |which: usize| {
        let shifted = [pick(which, 4), 0.0, 0.0, 0.0];
        let s = with(HELD, ModKind::Randomiser, [speed_of(4.0), 1.0, to(Target::Main), NONE], shifted);
        let x = hold(&s, RATE, 4.0);
        let steps = |f: &dyn Fn(&[Frame]) -> f64| {
            let v: Vec<f64> =
                (0..16).map(|k| f(part(&x, RATE, k as f32 * 0.25 + 0.05, k as f32 * 0.25 + 0.2))).collect();
            v.iter().cloned().fold(f64::MIN, f64::max) - v.iter().cloned().fold(f64::MAX, f64::min)
        };
        let loudest = |f: &[Frame]| {
            [0, 1].map(|c| rms(&f.iter().map(|f| f[c]).collect::<Vec<_>>())).into_iter().fold(0.0, f64::max)
        };
        let level = steps(&|f| loudest(f)) / loudest(&hold(&tone_sound(HELD), RATE, 0.5));
        let cents = steps(&|f| {
            let louder = if pan(f) > 0.0 { 1 } else { 0 };
            let y: Vec<f32> = f.iter().map(|f| f[louder]).collect();
            super_cents(&y)
        });
        [level > 0.2, steps(&pan) > 0.3, cents > 300.0]
    };
    assert_eq!(moved(0), [true; 3], "all of them");
    for i in 0..3 {
        assert_eq!(moved(i + 1), [i == 0, i == 1, i == 2], "only value {i}");
    }
}

fn super_cents(x: &[f32]) -> f64 {
    cents(peak_freq(x, 200.0, 900.0, RATE as f64), 440.0)
}

#[test]
fn the_randomisers_envelope_glides_to_each_value_or_lets_it_fall_back() {
    let hz = 2.0;
    let pans = |envelope: f32| {
        let s = with(
            HELD,
            ModKind::Randomiser,
            [speed_of(hz), 1.0, to(Target::Main), envelope],
            [pick(2, 4), 0.0, 0.0, 0.0],
        );
        trace(&hold(&s, RATE, 8.0), RATE, 0.01)
    };
    let (glide, steps, fall) = (pans(0.0), pans(0.5), pans(1.0));
    let biggest = |t: &[f64]| t[3..].windows(2).fold(0.0f64, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(biggest(&steps) > 0.5, "steps jump: {}", biggest(&steps));
    assert!(biggest(&glide) < 2.0 * 0.01 * hz * 1.2, "a full attack never jumps: {}", biggest(&glide));
    for k in 1..15 {
        let at = |t: &[f64], share: f64| t[((k as f64 + share) / hz * 100.0) as usize];
        assert!((at(&steps, 0.3) - at(&steps, 0.9)).abs() < 0.01, "held through the step");
        assert!((at(&glide, 0.97) - at(&steps, 0.9)).abs() < 0.08, "the glide gets there: {k}");
        let left = contour(1.0, 0.31).1 as f64;
        assert!((at(&fall, 0.3) - left * at(&steps, 0.3)).abs() < 0.03, "a full decay has {left:.2} left: {k}");
        assert!(at(&fall, 0.9).abs() < 0.01, "and is back where it was set by the end");
    }
}

#[test]
fn the_randomiser_restarts_with_each_note_follows_the_tempo_and_leaves_a_live_inputs_level() {
    let place = |free: f32| {
        let s = with(HELD, ModKind::Randomiser, [0.0, 1.0, to(Target::Main), NONE], [pick(2, 4), 0.0, free, 0.0]);
        let events: Vec<_> = (0..6).map(|k| (k * 9_600, on(60 + k as u8))).collect();
        let x = run(&mut Instrument::with_sound(RATE, &s), &events, 57_600, 256);
        let p: Vec<f64> = (0..6).map(|k| pan(&x[k * 9_600 + 2_400..(k + 1) * 9_600])).collect();
        p.windows(2).filter(|w| (w[1] - w[0]).abs() > 0.01).count()
    };
    assert_eq!(place(0.0), 5, "a new value with each note");
    assert_eq!(place(1.0), 0, "free, it keeps its own slow time");

    let s = with(HELD, ModKind::Randomiser, [pick(4, 10), 1.0, to(Target::Main), NONE], [pick(2, 4), 1.0, 0.0, 0.0]);
    let mut inst = Instrument::with_sound(RATE, &s);
    let x = run(&mut inst, &[(0, Command::Tempo(90.0)), (0, on(69))], 8 * 32_000, 256);
    for k in 0..8 {
        let beat = &x[k * 32_000..(k + 1) * 32_000];
        assert!((pan(&beat[500..3_000]) - pan(&beat[29_000..31_900])).abs() < 0.01, "one value a beat at 90 BPM: {k}");
    }

    let processor = Sound {
        engine: Kind::InputProcessor,
        params: [reel_dsp::input_proc::UNITY_VOLUME, 0.0, 0.5, 0.0],
        ..with(HELD, ModKind::Randomiser, [speed_of(10.0), 1.0, to(Target::Engine), NONE], [pick(1, 5), 0.0, 0.0, 0.0])
    };
    let x = fed(&processor, RATE, Hearing::default(), 0.25, 440.0, &[(0, on(60))], 256);
    for w in part(&x, RATE, 0.2, 1.1).chunks(4_800) {
        assert!((rms(&left(w)) - 0.25 / 2f64.sqrt()).abs() < 0.002, "never louder by chance");
    }
}

fn cc(number: u8, value: u8) -> Command {
    Command::Controller { number, value }
}

#[test]
fn each_midi_controller_sets_its_value_across_the_whole_range_once_it_moves() {
    let routes = [(Target::Main, PAN), (Target::Main, PITCH), (Target::Main, VOLUME), (Target::Engine, 0.1)];
    let s = with(HELD, ModKind::MidiControllers, routes.map(|r| r.1), routes.map(|r| to(r.0)));
    let play = |moves: &[(u8, u8)]| {
        let mut events = vec![(0, on(69))];
        events.extend(moves.iter().map(|(n, v)| (4_800, cc(*n, *v))));
        let x = run(&mut Instrument::with_sound(RATE, &s), &events, 48_000, 256);
        x[24_000..].to_vec()
    };
    let plain = hold(&tone_sound(HELD), RATE, 1.0)[24_000..].to_vec();
    assert_eq!(play(&[]), plain, "nothing moves before a controller does");
    for (value, want) in [(0u8, -1.0), (32, -0.5), (64, 0.0), (127, 1.0)] {
        assert!((pan(&play(&[(1, value)])) - want).abs() < 0.005, "controller 1 at {value}");
        let x = play(&[(2, value)]);
        assert!((pitch(&x, RATE) - 1_200.0 * want).abs() < 2.0, "controller 2 at {value}: {}", pitch(&x, RATE));
    }
    for value in [0u8, 64, 127] {
        let level = rms(&left(&play(&[(3, value)]))) / rms(&left(&plain));
        assert!((level - value as f64 / 127.0).abs() < 0.005, "controller 3 at {value}: {level}");
    }
    let centroid = |x: &[Frame]| harmonic_centroid(&left(x), 440.0, 20, RATE as f64);
    let mut set = tone_sound(HELD);
    set.params[0] = 100.0 / 127.0;
    let (got, want) = (centroid(&play(&[(4, 100)])), centroid(&hold(&set, RATE, 1.0)[24_000..]));
    assert!((got / want - 1.0).abs() < 0.01, "controller 4 on the FM amount: {got}, set by hand {want}");
    let x = play(&[(1, 127), (3, 64)]);
    assert!(pan(&x) > 0.99 && rms(&x.iter().map(|f| f[1]).collect::<Vec<_>>()) < 0.51 * rms(&left(&plain)), "together");
    for number in [0, 5, 200] {
        assert_eq!(play(&[(number, 127)]), plain, "controller {number} is not one of the four");
    }
}

#[test]
fn a_controllers_jump_is_smoothed_and_its_place_is_kept_between_sounds() {
    let s = with(HELD, ModKind::MidiControllers, [VOLUME; 4], [to(Target::Main); 4]);
    for rate in [44_100.0f32, 96_000.0] {
        let mut inst = Instrument::with_sound(rate, &s);
        let at = (0.5 * rate) as usize;
        let x = run(&mut inst, &[(0, on(69)), (at, cc(1, 0))], rate as usize, 256);
        let level = |t: f32| rms(&left(part(&x, rate, 0.5 + t, 0.5 + t + 0.0023)));
        let full = rms(&left(part(&x, rate, 0.3, 0.45)));
        assert!(level(0.0) > 0.6 * full, "it does not cut at once: {} of {full}", level(0.0));
        assert!(level(0.03) < 0.02 * full, "and is there in 30 ms: {}", level(0.03));
        let y = run(&mut inst, &[(0, tone_sound(HELD).command())], at, 256);
        assert!(rms(&left(&y[at / 2..])) > 0.9 * full, "another sound is not moved");
        let y = run(&mut inst, &[(0, s.command())], at, 256);
        assert!(rms(&left(&y[at / 2..])) < 1e-3 * full, "coming back, the controller is where it was left");
    }
}

#[test]
fn no_modulator_depends_on_the_block_size() {
    let env = Env { attack: 0.05, decay: 0.2, sustain: 0.6, release: 0.2 };
    let kinds = [
        ("follow envelope", follower(env, ENVELOPE, 0.9, Target::Main, PAN)),
        ("follow sum", follower(env, SUM, 0.9, Target::Main, PITCH)),
        ("random", with(env, ModKind::Randomiser, [0.8, 0.8, to(Target::Main), 0.3], [0.0; 4])),
        (
            "controllers",
            with(env, ModKind::MidiControllers, [PAN, PITCH, VOLUME, 0.1], [to(Target::Main), 0.9, 0.9, 0.0]),
        ),
        ("value", with(env, ModKind::Value, [0.7, 0.9, 0.0, 0.0], [0.8, 0.0, 0.0, 0.0])),
        ("tremolo", with(env, ModKind::Tremolo, [0.7, 0.6, 0.9, 0.1], [0.5, 0.0, 0.0, 0.0])),
    ];
    let events = [
        (0, on(60)),
        (5_001, cc(1, 100)),
        (9_777, on(67)),
        (14_003, cc(2, 80)),
        (20_000, Command::NoteOff { note: 60 }),
        (25_555, cc(3, 90)),
        (30_011, Command::NoteOff { note: 67 }),
    ];
    for (what, s) in kinds {
        for in_machine in [false, true] {
            let play = |block: usize| {
                if in_machine {
                    run(&mut machine(RATE, &s), &events, 40_000, block)
                } else {
                    run(&mut Instrument::with_sound(RATE, &s), &events, 40_000, block)
                }
            };
            let whole = play(1_024);
            assert!(rms(&left(&whole)) > 0.005);
            for block in [17, 64, 333, 512] {
                let off = play(block)
                    .iter()
                    .zip(&whole)
                    .fold(0.0f32, |m, (a, b)| m.max((a[0] - b[0]).abs()).max((a[1] - b[1]).abs()));
                assert!(off < 2e-5, "{what}, machine {in_machine}: {off} off in blocks of {block}");
            }
        }
    }
}

#[test]
fn the_modulators_move_the_same_at_any_sample_rate() {
    for (what, s) in [
        (
            "random",
            with(HELD, ModKind::Randomiser, [speed_of(4.0), 1.0, to(Target::Main), 0.2], [pick(2, 4), 0.0, 0.0, 0.0]),
        ),
        (
            "envelope",
            follower(Env { attack: 0.5, decay: 1.0, sustain: 0.3, release: 0.1 }, ENVELOPE, FULL, Target::Main, PAN),
        ),
    ] {
        let at = |rate: f32| trace(&hold(&s, rate, 2.9), rate, 0.1);
        let want = at(48_000.0);
        for rate in [44_100.0, 96_000.0] {
            for (k, (a, b)) in at(rate).iter().zip(&want).enumerate().skip(1) {
                assert!((a - b).abs() < 0.02, "{what} at {rate} Hz, {k}: {a} against {b}");
            }
        }
    }
}

const OLD: &str = "reelsynth sound\nversion 1\nname old\nengine fm\nparams 0.2 0.15 0 0\nenvelope 0.01 0.2 0.5 0.1\n\
                   effect delay off 0.6 0 0.45 0.5\nmodulator KIND on PARAMS\neffect-shifted 0 0 0 0\n\
                   modulator-shifted SHIFTED\nengine-shifted 0 0 0 0\nplay poly 0 2 0.8 12\nend\n";

#[test]
fn sounds_saved_before_the_new_modulators_read_and_write_the_same() {
    type Want = (ModKind, &'static str, &'static str, Shape, bool, bool, Option<(Target, usize)>);
    let cases: [Want; 5] = [
        (
            ModKind::Value,
            "0.45 0.8 0.8333333 0.625",
            "0.375 0.75 0.75 0",
            Shape::Ramp,
            true,
            true,
            Some((Target::Effect, 2)),
        ),
        (
            ModKind::Value,
            "0.45 0.2 0.5 0.875",
            "0.625 0.25 0.25 0",
            Shape::Saw,
            false,
            false,
            Some((Target::Envelope, 3)),
        ),
        (ModKind::Value, "0.45 0.2 1 1", "0 0 0 0", Shape::Square, false, false, Some((Target::Effect, 3))),
        (ModKind::Tremolo, "0.75 0.5 0.9 0.1", "0.9 0 0.75 0", Shape::Blip, false, true, None),
        (
            ModKind::Velocity,
            "0.8 0.7 0.1666667 0.375",
            "0 0 0 0",
            Shape::Square,
            false,
            false,
            Some((Target::Engine, 1)),
        ),
    ];
    for (kind, params, shifted, shape, tempo, free, to) in cases {
        let text = OLD.replace("KIND", kind.id()).replace("PARAMS", params).replace("SHIFTED", shifted);
        let s = preset::parse(&text).unwrap_or_else(|e| panic!("{kind:?}: {e:?}"));
        assert_eq!(s.modulator.kind, kind);
        assert!(s.modulator.on && s.extra.is_empty());
        let o = options(&s.modulator);
        assert_eq!((o.shape, o.tempo, o.free), (shape, tempo, free), "{kind:?}");
        if let Some(to) = to {
            assert_eq!(destination(&s.modulator), to, "{kind:?}");
        }
        assert_eq!(preset::to_text(&s), text, "written back as it was");
    }
}

#[test]
fn the_new_modulators_keep_their_values_in_a_file_and_a_random_sound_keeps_its_source() {
    let sounds = [
        follower(HELD, INPUT, 0.2, Target::Main, PAN),
        with(HELD, ModKind::Randomiser, [0.3, 0.7, to(Target::Effect), 0.8], [pick(3, 5), 1.0, 1.0, 0.0]),
        with(
            HELD,
            ModKind::MidiControllers,
            [PAN, pick(3, 4), 0.1, 0.9],
            [to(Target::Main), to(Target::Envelope), 0.1, to(Target::Effect)],
        ),
    ];
    for s in &sounds {
        let back = preset::parse(&preset::to_text(s)).unwrap();
        assert_eq!(back.modulator, s.modulator);
    }
    assert_eq!(destination(&sounds[0].modulator), (Target::Main, 1));
    assert_eq!(randomised(&sounds[1].modulator), (Target::Effect, Some(2)));
    let to: Vec<_> = (0..4).map(|i| route(&sounds[2].modulator, i)).collect();
    assert_eq!(to, [(Target::Main, 1), (Target::Envelope, 3), (Target::Engine, 0), (Target::Effect, 3)]);
    for seed in 0..40 {
        let r = follower(HELD, ENVELOPE, 0.2, Target::Main, PAN).randomised(seed);
        assert_eq!(r.modulator.params[0], pick(ENVELOPE, 3), "chance never makes a sound need the microphone");
    }
}
