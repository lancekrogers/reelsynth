//! The two-tone drums as a sound: saved key by key, and moved by every modulator.

use reel_core::preset::{parse, to_text};
use reel_core::{Command, Instrument, ModKind, Module, Render, Sound};
use reel_dsp::analysis::{cents, db, peak_freq, rms};
use reel_dsp::two_tone::{Tone, fall_value, first_kit, tone_note, tone_pitch, wave_value};
use reel_dsp::{Env, Kind};

const RATE: f32 = 48_000.0;
const ENGINE: f32 = 0.125;
const ENVELOPE: f32 = 0.375;
const MAIN: f32 = 0.875;

/// The middle of choice `i` of `n`.
fn pick(i: usize, n: usize) -> f32 {
    (i as f32 + 0.5) / n as f32
}

fn plain(note: f64) -> Tone {
    let silent = [tone_pitch(60.0), wave_value(0), 0.0, 1.0];
    Tone { main: [tone_pitch(note), wave_value(0), fall_value(3.0), 0.0], shifted: silent }
}

/// A kit whose first two keys are plain sines, at A3 and A4.
fn kit() -> Sound {
    let env = Env { attack: 0.0, decay: 0.1, sustain: 1.0, release: 2.0 };
    let mut s = Sound::new("kit", Kind::TwoTone, reel_core::default_params(Kind::TwoTone), env);
    s.tones[0] = plain(57.0);
    s.tones[1] = plain(69.0);
    s
}

fn moved(kind: ModKind, params: [f32; 4], shifted: [f32; 4]) -> Sound {
    Sound { modulator: Module { kind, params, shifted, on: true }, ..kit() }
}

fn render(i: &mut Instrument, seconds: f32) -> Vec<[f32; 2]> {
    let mut out = vec![0.0; (seconds * RATE) as usize * 2];
    out.chunks_mut(512).for_each(|c| i.render(c, 2));
    out.chunks(2).map(|f| [f[0], f[1]]).collect()
}

/// One key held for half a second under `s`, with controllers moved first.
fn hit(s: &Sound, note: u8, controllers: &[(u8, u8)]) -> Vec<[f32; 2]> {
    let mut i = Instrument::with_sound(RATE, s);
    controllers.iter().for_each(|(number, value)| i.apply(Command::Controller { number: *number, value: *value }));
    render(&mut i, 0.2);
    i.apply(Command::NoteOn { note, velocity: 1.0 });
    render(&mut i, 0.5)
}

fn left(x: &[[f32; 2]]) -> Vec<f32> {
    x.iter().map(|f| f[0]).collect()
}

/// Semitones `x` sounds from MIDI note `note`.
fn off(x: &[[f32; 2]], note: f64) -> f64 {
    let hz = |n: f64| 440.0 * 2f64.powf((n - 69.0) / 12.0);
    cents(peak_freq(&left(&x[4_800..]), 40.0, 3_000.0, RATE as f64), hz(note)) / 100.0
}

#[test]
fn every_key_s_sound_is_in_the_file_and_a_file_without_them_starts_with_the_first_kit() {
    let mut s = kit();
    s.tones[23].shifted[3] = 0.125;
    let text = to_text(&s);
    assert_eq!(text.lines().filter(|l| l.starts_with("tone ")).count(), 24);
    assert_eq!(parse(&text).unwrap(), s);
    let bare: String = text.lines().filter(|l| !l.starts_with("tone ")).map(|l| format!("{l}\n")).collect();
    assert_eq!(parse(&bare).unwrap().tones, first_kit());
    let line = text.lines().find(|l| l.starts_with("tone 3 ")).unwrap();
    for (bad, why) in [("tone 3 0 0 0", "expected 8"), ("tone 24 0 0 0 0 0 0 0 0", "not a key number"), (line, "twice")]
    {
        let broken = text.replacen("tone 2 ", &format!("{bad}\ntone 2 "), 1);
        let (_, reason) = parse(&broken).unwrap_err();
        assert!(reason.contains(why), "{bad}: {reason}");
    }
    let other = Sound::new("fm", Kind::Fm, [0.1; 4], s.env);
    assert!(!to_text(&other).contains("tone "), "other sounds' files stay as they were");
}

#[test]
fn turning_one_key_changes_that_key_alone_even_while_it_sounds() {
    let mut i = Instrument::with_sound(RATE, &kit());
    i.apply(Command::NoteOn { note: 60, velocity: 1.0 });
    render(&mut i, 0.1);
    i.apply(Command::Tone(0, plain(64.0)));
    assert!(off(&render(&mut i, 0.5), 64.0).abs() < 0.1, "the note sounding goes to its new pitch");
    let mut i = Instrument::with_sound(RATE, &kit());
    i.apply(Command::Tone(0, plain(64.0)));
    i.apply(Command::NoteOn { note: 61, velocity: 1.0 });
    assert!(off(&render(&mut i, 0.5), 69.0).abs() < 0.1, "its neighbour keeps its own");
}

#[test]
fn a_controller_sets_the_pitch_of_whichever_key_plays_once_it_moves() {
    let s = moved(ModKind::MidiControllers, [pick(0, 4); 4], [ENGINE; 4]);
    for (note, own) in [(60, 57.0), (61, 69.0)] {
        assert!(off(&hit(&s, note, &[]), own).abs() < 0.1, "it waits until it has moved");
        let high = tone_note(1.0);
        let low = tone_note(0.4);
        let at = off(&hit(&s, note, &[(1, 51)]), low);
        assert!(at.abs() < 1.1, "key {note}: {at} semitones from where the controller stands, below {high}");
    }
}

#[test]
fn the_follower_moves_the_engine_the_envelope_and_the_main_out_of_a_kit() {
    let follow = |target, value| moved(ModKind::Follower, [pick(1, 3), 0.6, target, value], [0.0; 4]);
    let x = hit(&follow(ENGINE, pick(0, 4)), 60, &[]);
    let up = off(&x, 57.0);
    assert!((up - 19.4).abs() < 2.0, "a fifth of the pitch's range up while the envelope is open: {up}");
    let x = hit(&follow(MAIN, pick(2, 3)), 60, &[]);
    assert!((off(&x, 57.0) - 2.4).abs() < 0.3, "a fifth of an octave up: {}", off(&x, 57.0));
    let x = hit(&follow(MAIN, pick(1, 3)), 60, &[]);
    let side = |c: usize| rms(&x[4_800..].iter().map(|f| f[c]).collect::<Vec<_>>());
    assert!(db(side(1) / side(0)) > 1.0, "to the right: {} {}", side(0), side(1));
    let down = moved(ModKind::Follower, [pick(1, 3), 0.1, ENVELOPE, pick(2, 4)], [0.0; 4]);
    let held = |s: &Sound| rms(&left(&hit(s, 60, &[])[19_200..]));
    assert!(held(&down) < 0.5 * held(&kit()), "the sustain goes down");
}

#[test]
fn the_randomiser_gives_hits_pitches_of_their_own_around_each_key() {
    let s = moved(ModKind::Randomiser, [0.1, 0.3, ENGINE, 0.5], [pick(1, 5), 0.0, 0.0, 0.0]);
    let mut i = Instrument::with_sound(RATE, &s);
    let mut pitches = Vec::new();
    for _ in 0..8 {
        i.apply(Command::NoteOn { note: 60, velocity: 1.0 });
        pitches.push(off(&render(&mut i, 0.3), 57.0));
        i.apply(Command::AllNotesOff);
        render(&mut i, 2.5);
    }
    let (lo, hi) = pitches.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
    assert!(hi - lo > 4.0, "{pitches:?}");
    assert!(pitches.iter().all(|p| p.abs() < 30.0), "{pitches:?}");
}

#[test]
fn a_modulated_kit_does_not_depend_on_the_block_length() {
    for kind in ModKind::ALL {
        let s = Sound { modulator: Module { on: true, ..Module::off(kind) }, ..kit() };
        let render = |block: usize| {
            let mut i = Instrument::with_sound(RATE, &s);
            i.apply(Command::Controller { number: 1, value: 90 });
            let mut out = Vec::new();
            for k in 0..8u8 {
                i.apply(Command::NoteOn { note: 60 + k, velocity: 0.8 });
                let mut x = vec![0.0; 4_000];
                x.chunks_mut(2 * block).for_each(|c| i.render(c, 2));
                out.extend(x);
            }
            out
        };
        let one = render(2_000);
        assert!(rms(&one) > 0.001, "{kind:?}");
        for block in [1, 64, 333] {
            let off = render(block).iter().zip(&one).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(off < 1e-6, "{kind:?} in blocks of {block}: {off}");
        }
    }
}

#[test]
fn a_random_kit_has_no_silent_key_and_keeps_its_envelope() {
    for seed in 0..12 {
        let s = kit().randomised(seed);
        assert_eq!(s.env, kit().env);
        let mut s = Sound { modulator: kit().modulator, ..s };
        s.effect.on = false;
        for key in 0..24 {
            let x = hit(&s, 60 + key, &[]);
            assert!(reel_dsp::analysis::peak(&left(&x)) > 0.003, "seed {seed}, key {key}: {:?}", s.tones[key as usize]);
        }
    }
}
