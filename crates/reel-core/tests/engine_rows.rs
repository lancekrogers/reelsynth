//! The engine's SHIFT row: sounds saved before any engine but the sampler had one load as they
//! were, and the two-layer engine's is kept, sent, swapped and heard.

use reel_core::preset::{parse, to_text};
use reel_core::{Command, Instrument, Render, Sound, default_params};
use reel_dsp::analysis::{db, rms, tone};
use reel_dsp::layers::second_value;
use reel_dsp::{Env, Kind};

const RATE: f32 = 48_000.0;
const ENV: Env = Env { attack: 0.002, decay: 0.2, sustain: 1.0, release: 0.1 };

/// A sound file as written before the two-layer engine.
fn old_file(engine: &str, row: &str) -> String {
    format!(
        "reelsynth sound\nversion 1\nname old one\nengine {engine}\nparams 0.25 0.15 0.5 0.125\n\
         envelope 0.005 0.8 0.5 0.4\neffect reverb on 0.1 0.2 0.3 0.4\nmodulator tremolo off 0.75 0.5 0.9 0\n\
         effect-shifted 0 0 0 0\nmodulator-shifted 0.25 0 0 0\nengine-shifted {row}\nplay legato 0.125 7 0.8 25\nend\n"
    )
}

fn heard(i: &mut Instrument, secs: f32) -> Vec<f32> {
    let mut out = vec![0.0; (secs * RATE) as usize * 2];
    i.render(&mut out, 2);
    out.chunks(2).map(|f| f[0]).collect()
}

#[test]
fn sounds_saved_before_the_second_row_load_and_save_unchanged() {
    const ENGINES: [&str; 11] = [
        "fm",
        "string",
        "phase",
        "dual-wave",
        "wave-stack",
        "wave-shaper",
        "pulse-pair",
        "spectral-wave",
        "bit-pattern",
        "sampler",
        "drum-sampler",
    ];
    for engine in ENGINES {
        for (row, values) in [("0 0.5 0 0.5", [0.0, 0.5, 0.0, 0.5]), ("1 0.3 0.4 0.6", [1.0, 0.3, 0.4, 0.6])] {
            let text = old_file(engine, row);
            let s = parse(&text).unwrap();
            assert_eq!((s.engine.name(), s.engine_shifted), (engine, values));
            assert_eq!(s.params, [0.25, 0.15, 0.5, 0.125]);
            assert_eq!(to_text(&s), text, "{engine}: written back byte for byte");
        }
        let older = old_file(engine, "").lines().filter(|l| !l.contains("-shifted")).collect::<Vec<_>>().join("\n");
        assert_eq!(parse(&older).unwrap().engine_shifted, [0.0, 0.5, 0.0, 0.5], "{engine} from before any SHIFT row");
    }
}

#[test]
fn the_second_row_is_kept_in_the_file_and_reset_with_the_engine() {
    let mut s = Sound::new("two", Kind::Layers, default_params(Kind::Layers), ENV);
    s.engine_shifted = [0.9, 0.1, 0.7, 0.35];
    assert_eq!(parse(&to_text(&s)).unwrap(), s);
    let text: String =
        to_text(&s).lines().filter(|l| !l.starts_with("engine-shifted")).map(|l| format!("{l}\n")).collect();
    assert_eq!(parse(&text).unwrap().engine_shifted, Kind::Layers.starting_shifted());

    let sampler = s.with_engine(Kind::Sampler);
    assert_eq!(sampler.engine_shifted, [0.0, 0.5, 0.0, 0.5], "not the second layer's values as tuning and gain");
    let mut turned = sampler;
    turned.engine_shifted = [1.0, 0.0, 0.0, 0.0];
    assert_eq!(turned.with_engine(Kind::Layers).engine_shifted, Kind::Layers.starting_shifted());
}

#[test]
fn turning_the_second_row_changes_the_note_that_is_playing() {
    let mut s = Sound::new("two", Kind::Layers, [1.0, 0.5, 0.5, 0.0], ENV);
    s.engine_shifted = [second_value(0.0), 0.1, 0.5, 1.0];
    let mut i = Instrument::with_sound(RATE, &s);
    i.apply(Command::NoteOn { note: 69, velocity: 1.0 });
    heard(&mut i, 0.1);
    let before = heard(&mut i, 0.5);
    s.engine_shifted[0] = second_value(1200.0);
    i.apply(s.command());
    heard(&mut i, 0.1);
    let after = heard(&mut i, 0.5);
    let octave = |x: &[f32]| db(tone(x, 880.0, RATE as f64) / tone(x, 440.0, RATE as f64));
    assert!(octave(&before) < -50.0 && octave(&after) > 50.0, "{:.1} then {:.1}", octave(&before), octave(&after));
    assert_eq!(s.synth(RATE).shifted, s.engine_shifted);
}

#[test]
fn a_randomised_two_layer_sound_turns_both_rows_and_is_heard() {
    let start = Sound::new("two", Kind::Layers, default_params(Kind::Layers), ENV);
    for seed in 0..64 {
        let s = start.randomised(seed);
        assert_ne!(s.engine_shifted, start.engine_shifted);
        let mut i = Instrument::with_sound(RATE, &s);
        i.apply(Command::NoteOn { note: 60, velocity: 1.0 });
        let x = heard(&mut i, 2.0);
        let loudest = x.chunks(2_400).map(rms).fold(0.0, f64::max);
        assert!(loudest > 0.003, "seed {seed}: {:?} {:?} at {loudest}", s.params, s.engine_shifted);
    }
    let fm = Sound::new("fm", Kind::Fm, [0.5; 4], ENV).randomised(3);
    assert_eq!(fm.engine_shifted, Kind::Fm.starting_shifted());
}
