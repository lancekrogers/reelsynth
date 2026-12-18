use reel_dsp::analysis::{cents, db, max_step, peak, peak_freq, rms};
use reel_dsp::measure::demo_settings;
use reel_dsp::{Env, Kind, Params, Play, PlayMode, SR, Synth, Values};

const SRD: f64 = SR as f64;
const SINE: Params = [0.0, 0.0, 0.0, 0.0];
const HOLD: Env = Env { attack: 0.002, decay: 0.1, sustain: 1.0, release: 0.05 };

enum Act {
    On(u8),
    Off(u8),
    Bend(f32),
}

fn at(s: f64) -> usize {
    (s * SRD).round() as usize
}

/// Renders `secs` seconds, applying each action at its time; the decimator delay is removed.
fn run(synth: &mut Synth, secs: f64, acts: &[(f64, Act)]) -> Vec<f32> {
    let skip = synth.latency();
    let total = at(secs) + skip;
    let mut out = vec![0.0; total];
    let mut pos = 0;
    for (t, a) in acts {
        let end = at(*t).min(total);
        if end > pos {
            synth.render(&mut out[pos..end]);
            pos = end;
        }
        match *a {
            Act::On(n) => synth.note_on(n, 1.0),
            Act::Off(n) => synth.note_off(n),
            Act::Bend(b) => synth.set_bend(b),
        }
    }
    synth.render(&mut out[pos..]);
    out.drain(..skip);
    out
}

fn synth(kind: Kind, params: impl Into<Values>, env: Env, play: Play) -> Synth {
    let mut s = Synth::new(kind, params, env, SR);
    s.set_play(play);
    s
}

fn mode(mode: PlayMode) -> Play {
    Play { mode, ..Play::default() }
}

fn pitch(x: &[f32], from: f64, to: f64, lo: f64, hi: f64) -> f64 {
    peak_freq(&x[at(from)..at(to)], lo, hi, SRD)
}

/// Semitones of a pure tone at each upward zero crossing, as (seconds, semitones).
fn crossings(x: &[f32]) -> Vec<(f64, f64)> {
    let mut ups = Vec::new();
    for i in 1..x.len() {
        if x[i - 1] < 0.0 && x[i] >= 0.0 {
            ups.push((i - 1) as f64 + (-x[i - 1] / (x[i] - x[i - 1])) as f64);
        }
    }
    ups.windows(2).map(|w| (w[1] / SRD, 69.0 + 12.0 * (SRD / (w[1] - w[0]) / 440.0).log2())).collect()
}

fn hz(note: f64) -> f64 {
    440.0 * 2f64.powf((note - 69.0) / 12.0)
}

#[test]
fn bend_of_two_semitones_measures_two_hundred_cents_on_every_engine() {
    for kind in Kind::MODELLED {
        let s = &demo_settings(kind)[0];
        for (bend, range, want) in [(1.0, 2.0, 200.0), (-1.0, 2.0, -200.0), (0.5, 12.0, 600.0)] {
            let mut sy = synth(kind, s.values(), s.env, Play { bend_range: range, ..Play::default() });
            let x = run(&mut sy, 0.8, &[(0.0, Act::On(69)), (0.1, Act::Bend(bend))]);
            let f = pitch(&x, 0.25, 0.75, hz(69.0 + want / 100.0 - 0.5), hz(69.0 + want / 100.0 + 0.5));
            let c = cents(f, 440.0);
            assert!((c - want).abs() < 3.0, "{} bend {bend} range {range}: {c:.2} cents", kind.name());
        }
    }
}

#[test]
fn portamento_reaches_the_target_in_the_set_time() {
    for (from, to) in [(57u8, 69u8), (72, 60)] {
        for m in [PlayMode::Mono, PlayMode::Legato] {
            let play = Play { mode: m, portamento: 0.2, ..Play::default() };
            let mut sy = synth(Kind::Phase, SINE, HOLD, play);
            let x = run(&mut sy, 0.9, &[(0.0, Act::On(from)), (0.3, Act::On(to))]);
            let zc = crossings(&x);
            let (a, b) = (from as f64, to as f64);
            let mid = zc.iter().find(|p| p.0 >= 0.4).unwrap().1;
            assert!((mid - (a + b) / 2.0).abs() < 0.3, "{m:?} {from}->{to}: halfway {mid:.2}");
            let arrive = zc.iter().find(|p| p.0 > 0.3 && (p.1 - b).abs() < 0.05).unwrap().0 - 0.3;
            assert!((arrive - 0.2).abs() < 0.2 * 0.05, "{m:?} {from}->{to}: arrived after {arrive:.4} s");
            let end = pitch(&x, 0.6, 0.9, hz(b - 0.5), hz(b + 0.5));
            assert!(cents(end, hz(b)).abs() < 1.0, "{m:?}: settles at {:.2} cents", cents(end, hz(b)));
        }
    }
    let mut poly = synth(Kind::Phase, SINE, HOLD, Play { portamento: 0.2, ..Play::default() });
    let x = run(&mut poly, 0.4, &[(0.0, Act::On(57)), (0.1, Act::Off(57)), (0.15, Act::On(69))]);
    let start = crossings(&x).into_iter().find(|p| p.0 > 0.17).unwrap().1;
    assert!((start - 69.0).abs() < 0.05, "poly glided: {start}");
}

#[test]
fn mono_plays_one_voice_and_returns_to_the_held_note() {
    for m in [PlayMode::Mono, PlayMode::Legato] {
        let mut sy = synth(Kind::Phase, SINE, HOLD, mode(m));
        let x = run(&mut sy, 0.4, &[(0.0, Act::On(60)), (0.1, Act::On(64))]);
        assert_eq!(sy.active_voices(), 1, "{m:?}");
        let f = pitch(&x, 0.2, 0.4, hz(63.5), hz(64.5));
        assert!(cents(f, hz(64.0)).abs() < 1.0);
        sy.note_off(64);
        let skip = sy.latency();
        let mut y = vec![0.0; at(0.3) + skip];
        sy.render(&mut y);
        assert_eq!(sy.active_voices(), 1);
        let f = pitch(&y[skip..], 0.05, 0.3, hz(59.5), hz(60.5));
        assert!(cents(f, hz(60.0)).abs() < 1.0, "{m:?}: back at {:.2} cents", cents(f, hz(60.0)));
        sy.note_off(60);
        let mut z = vec![0.0; at(0.3)];
        sy.render(&mut z);
        assert_eq!(sy.active_voices(), 0, "{m:?}: the voice keeps sounding");
    }
    let mut sy = synth(Kind::Phase, SINE, HOLD, mode(PlayMode::Mono));
    run(&mut sy, 0.2, &[(0.0, Act::On(60)), (0.05, Act::On(64)), (0.1, Act::On(67)), (0.15, Act::Off(64))]);
    sy.note_off(67);
    let mut y = vec![0.0; at(0.2) + sy.latency()];
    sy.render(&mut y);
    let f = pitch(&y[sy.latency()..], 0.05, 0.2, hz(59.5), hz(60.5));
    assert!(cents(f, hz(60.0)).abs() < 1.0, "a key released out of order was not forgotten");
}

#[test]
fn legato_keeps_the_envelope_and_mono_restarts_it_from_where_it_is() {
    let env = Env { attack: 0.002, decay: 0.15, sustain: 0.25, release: 0.1 };
    let level = |m: PlayMode| {
        let mut sy = synth(Kind::Phase, SINE, env, mode(m));
        let x = run(&mut sy, 0.8, &[(0.0, Act::On(60)), (0.6, Act::On(64))]);
        let before = peak(&x[at(0.57)..at(0.6)]) as f64;
        let after = peak(&x[at(0.6)..at(0.61)]) as f64;
        (db(after / before), max_step(&x[at(0.55)..at(0.65)]))
    };
    let (legato, legato_step) = level(PlayMode::Legato);
    let (mono, mono_step) = level(PlayMode::Mono);
    assert!(legato.abs() < 0.5, "legato changed the level by {legato:.2} dB");
    assert!(mono > 6.0, "mono did not restart the envelope ({mono:.2} dB)");
    let steady = 2.0 * std::f64::consts::PI * hz(64.0) / SRD;
    assert!((mono_step as f64) < 1.2 * steady * 0.12, "mono retrigger clicks: step {mono_step}");
    assert!((legato_step as f64) < 1.2 * steady * 0.12 * 0.25 + 1e-4, "legato clicks: step {legato_step}");
}

#[test]
fn unison_voices_spread_by_the_set_width() {
    let play = Play { mode: PlayMode::Unison, spread: 100.0, ..Play::default() };
    let mut sy = synth(Kind::Phase, SINE, HOLD, play);
    let x = run(&mut sy, 2.6, &[(0.0, Act::On(69))]);
    assert_eq!(sy.active_voices(), 8);
    for k in 0..8 {
        let want = 69.0 + (k as f64 / 7.0 - 0.5);
        assert!((sy.voice_pitch(k).unwrap() - want).abs() < 1e-9, "voice {k}");
    }
    let lo = pitch(&x, 0.5, 2.5, hz(68.4), hz(68.56));
    let hi = pitch(&x, 0.5, 2.5, hz(69.44), hz(69.6));
    assert!(
        cents(lo, 440.0).abs() - 50.0 < 2.0 && cents(lo, 440.0) < 0.0,
        "lowest voice {:.2} cents",
        cents(lo, 440.0)
    );
    assert!((cents(hi, 440.0) - 50.0).abs() < 2.0, "highest voice {:.2} cents", cents(hi, 440.0));
}

#[test]
fn unison_is_about_as_loud_as_one_voice_and_never_clips() {
    for kind in Kind::MODELLED {
        for s in demo_settings(kind) {
            let one = run(
                &mut synth(kind, s.values(), s.env, Play::default()),
                1.0,
                &[(0.0, Act::On(60)), (0.7, Act::Off(60))],
            );
            let mut sy = synth(kind, s.values(), s.env, mode(PlayMode::Unison));
            let all = run(&mut sy, 1.0, &[(0.0, Act::On(60)), (0.7, Act::Off(60))]);
            let d = db(rms(&all) / rms(&one));
            assert!(d.abs() < 2.5, "{} {}: unison {d:.2} dB from one voice", kind.name(), s.label);
            assert!(peak(&all) < 0.5, "{} {}: unison peak {}", kind.name(), s.label, peak(&all));
        }
    }
}

#[test]
fn every_mode_plays_every_engine() {
    for kind in Kind::MODELLED {
        for s in demo_settings(kind) {
            for m in PlayMode::ALL {
                let mut sy = synth(kind, s.values(), s.env, Play { mode: m, portamento: 0.05, ..Play::default() });
                let acts = [
                    (0.0, Act::On(48)),
                    (0.1, Act::On(55)),
                    (0.2, Act::On(62)),
                    (0.3, Act::Off(62)),
                    (0.4, Act::Bend(0.5)),
                ];
                let x = run(&mut sy, 0.6, &acts);
                assert!(x.iter().all(|v| v.is_finite()), "{} {} {m:?}", kind.name(), s.label);
                assert!(rms(&x[at(0.45)..]) > 1e-4, "{} {} {m:?} fell silent", kind.name(), s.label);
                let want = match m {
                    PlayMode::Poly => 3,
                    PlayMode::Mono | PlayMode::Legato => 1,
                    PlayMode::Unison => 8,
                };
                if m != PlayMode::Poly {
                    assert_eq!(sy.active_voices(), want, "{} {} {m:?}", kind.name(), s.label);
                }
            }
        }
    }
}

#[test]
fn volume_scales_the_output_exactly() {
    let s = &demo_settings(Kind::Fm)[1];
    let full = run(&mut synth(Kind::Fm, s.params, s.env, Play::default()), 0.5, &[(0.0, Act::On(60))]);
    let half =
        run(&mut synth(Kind::Fm, s.params, s.env, Play { volume: 0.5, ..Play::default() }), 0.5, &[(0.0, Act::On(60))]);
    assert!(full.iter().zip(&half).all(|(a, b)| a * 0.5 == *b));
    let none =
        run(&mut synth(Kind::Fm, s.params, s.env, Play { volume: 0.0, ..Play::default() }), 0.5, &[(0.0, Act::On(60))]);
    assert!(none.iter().all(|v| *v == 0.0));
}

#[test]
fn a_bent_string_sounds_like_the_note_it_reaches() {
    for s in demo_settings(Kind::String) {
        let plain = run(&mut synth(Kind::String, s.params, s.env, Play::default()), 3.0, &[(0.0, Act::On(71))]);
        let mut sy = synth(Kind::String, s.params, s.env, Play::default());
        let bent = run(&mut sy, 3.0, &[(0.0, Act::On(69)), (0.1, Act::Bend(1.0))]);
        let f1 = hz(71.0);
        let f2 = f1 * 2f64.powf(s.params[2] as f64 * 20.0 / 1200.0);
        let mid = if f2 > f1 + 0.5 { (f1 + f2) / 2.0 } else { f1 + 3.0 };
        let mut bands = vec![(f1 - 3.0, mid)];
        if f2 > f1 + 0.5 {
            bands.push((mid, f2 + 3.0));
        }
        for (lo, hi) in bands {
            let a = peak_freq(&plain[at(0.5)..at(2.9)], lo, hi, SRD);
            let b = peak_freq(&bent[at(0.5)..at(2.9)], lo, hi, SRD);
            assert!(
                cents(b, a).abs() < 1.0,
                "{} {lo:.1}-{hi:.1} Hz: bent {:.2} cents from the note",
                s.label,
                cents(b, a)
            );
        }
    }
}

#[test]
fn string_glide_and_bend_do_not_click() {
    let s = &demo_settings(Kind::String)[3];
    let steady = |note| {
        let x = run(&mut synth(Kind::String, s.params, s.env, Play::default()), 1.0, &[(0.0, Act::On(note))]);
        max_step(&x[at(0.3)..])
    };
    let base = steady(57).max(steady(64));
    let play = Play { mode: PlayMode::Legato, portamento: 0.3, ..Play::default() };
    let glide = run(&mut synth(Kind::String, s.params, s.env, play), 1.0, &[(0.0, Act::On(57)), (0.3, Act::On(64))]);
    let step = max_step(&glide[at(0.3)..]);
    assert!(step < 1.5 * base, "glide step {step} vs steady {base}");
    let mut acts = vec![(0.0, Act::On(57))];
    for k in 0..200 {
        acts.push((0.3 + k as f64 * 0.002, Act::Bend(k as f32 / 199.0)));
    }
    let bent = run(&mut synth(Kind::String, s.params, s.env, Play::default()), 1.0, &acts);
    let step = max_step(&bent[at(0.3)..]);
    assert!(step < 1.5 * base, "bend step {step} vs steady {base}");
    let f = pitch(&bent, 0.8, 1.0, hz(58.5), hz(59.5));
    assert!((cents(f, hz(59.0))).abs() < 3.0, "bent string at {:.2} cents", cents(f, hz(59.0)));
}

#[test]
fn bending_below_the_lowest_note_stays_in_tune_at_the_floor() {
    let s = &demo_settings(Kind::String)[0];
    let mut sy = synth(Kind::String, s.params, s.env, Play { bend_range: 24.0, ..Play::default() });
    let x = run(&mut sy, 0.5, &[(0.0, Act::On(5)), (0.1, Act::Bend(-1.0))]);
    assert!(x.iter().all(|v| v.is_finite()));
    assert_eq!(sy.voice_pitch(0), Some(0.0));
}

#[test]
fn bending_above_the_top_note_stays_finite_and_quiet() {
    for kind in Kind::MODELLED {
        for s in demo_settings(kind) {
            let mut sy = synth(kind, s.values(), s.env, Play { bend_range: 24.0, ..Play::default() });
            let x = run(&mut sy, 0.3, &[(0.0, Act::On(127)), (0.1, Act::Bend(1.0))]);
            assert!(
                x.iter().all(|v| v.is_finite()) && peak(&x) < 0.5,
                "{} {}: peak {}",
                kind.name(),
                s.label,
                peak(&x)
            );
        }
    }
}

#[test]
fn unison_glides_every_voice() {
    let play = Play { mode: PlayMode::Unison, portamento: 0.2, spread: 20.0, ..Play::default() };
    let mut sy = synth(Kind::Fm, demo_settings(Kind::Fm)[0].params, HOLD, play);
    run(&mut sy, 0.4, &[(0.0, Act::On(57)), (0.3, Act::On(69))]);
    for k in 0..8 {
        let want = 63.0 + 0.2 * (k as f64 / 7.0 - 0.5);
        let got = sy.voice_pitch(k).unwrap();
        assert!((got - want).abs() < 0.15, "voice {k} at {got:.3} halfway, want {want:.3}");
    }
    let mut rest = vec![0.0; at(0.15)];
    sy.render(&mut rest);
    for k in 0..8 {
        let want = 69.0 + 0.2 * (k as f64 / 7.0 - 0.5);
        assert!((sy.voice_pitch(k).unwrap() - want).abs() < 1e-9, "voice {k} did not arrive");
    }
}
