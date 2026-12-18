use reel_core::preset::{parse, to_text};
use reel_core::samples::sample_link;
use reel_core::{Command, Instrument, Render, Sound};
use reel_dsp::analysis::rms;
use reel_dsp::sample::Sample;
use reel_dsp::sampler::{DrumSlice, FadeEnd, SliceMode};
use reel_dsp::{Env, Kind};
use std::sync::Arc;

const RATE: f32 = 48_000.0;

fn tone(seconds: f32) -> Arc<Sample> {
    let frames = (0..(seconds * RATE) as usize)
        .map(|i| {
            let x = 0.5 * (i as f32 * 0.05).sin();
            [x, x]
        })
        .collect();
    Arc::new(Sample::new(frames, RATE))
}

fn sampler(kind: Kind) -> Sound {
    let env = Env { attack: 0.002, decay: 0.2, sustain: 0.8, release: 0.1 };
    let mut s = Sound::new("kit", kind, reel_core::default_params(kind), env);
    s.sample = Some("2026-12-13-10-00-00.wav".into());
    s
}

#[test]
fn sampler_and_drum_kit_sounds_round_trip_through_their_files() {
    let mut s = sampler(Kind::Drums);
    s.slices[0] = DrumSlice { start: 0.0, end: 0.25, ..DrumSlice::default() };
    s.slices[5] = DrumSlice {
        start: 0.5,
        end: 0.625,
        semis: -3.0,
        mode: SliceMode::Loop,
        reverse: true,
        level: 0.75,
        ..DrumSlice::default()
    };
    s.slices[23] = DrumSlice { start: 0.9, end: 0.9, mode: SliceMode::ToEnd, ..DrumSlice::default() };
    let back = parse(&to_text(&s)).unwrap();
    assert_eq!(back, s);

    let mut s = sampler(Kind::Sampler);
    s.params = [0.1, 0.2, 0.7, 0.9];
    s.engine_shifted = [1.0, 0.3, 0.4, 0.6];
    assert_eq!(parse(&to_text(&s)).unwrap(), s);

    let text = to_text(&s).replace("2026-12-13-10-00-00.wav", "../elsewhere.wav");
    assert!(parse(&text).is_err(), "a sample name cannot leave the samples folder");
}

#[test]
fn a_randomised_sampler_sound_is_never_silent() {
    let sample = tone(1.0);
    for seed in 0..64 {
        let s = sampler(Kind::Sampler).randomised(seed);
        let mut i = Instrument::with_sound(RATE, &s);
        i.install(Some(sample.clone()));
        i.apply(Command::NoteOn { note: 60, velocity: 1.0 });
        let mut out = vec![0.0; 9_600 * 2];
        i.render(&mut out, 2);
        assert!(rms(&out) > 0.01, "seed {seed} with {:?} is silent", s.params);
    }
}

#[test]
fn a_new_recording_replaces_the_old_while_notes_sound_and_the_old_comes_back() {
    let (mut link, mut feed) = sample_link(48_000);
    let mut i = Instrument::with_sound(RATE, &sampler(Kind::Sampler));
    let first = tone(1.0);
    assert!(link.send(Some(first.clone())));
    feed.poll(&mut i);
    i.apply(Command::NoteOn { note: 60, velocity: 1.0 });
    let mut out = vec![0.0; 2_048];
    i.render(&mut out, 2);
    assert!(rms(&out) > 0.01);
    assert_eq!(Arc::strong_count(&first), 2, "the panel and the instrument");
    assert!(link.send(Some(tone(0.5))));
    feed.poll(&mut i);
    i.render(&mut out, 2);
    link.collect();
    assert_eq!(Arc::strong_count(&first), 1, "the old recording is handed back and freed on the panel's side");
    assert_eq!(i.sample().map(|s| s.len()), Some(24_000));
}

#[test]
fn the_shift_row_tunes_finely_and_sets_the_gain() {
    let sine: Vec<[f32; 2]> =
        (0..48_000).map(|i| [0.25 * (std::f32::consts::TAU * 440.0 * i as f32 / RATE).sin(); 2]).collect();
    let sample = Arc::new(Sample::new(sine, RATE));
    let play = |shifted: [f32; 4]| {
        let mut s = sampler(Kind::Sampler);
        s.engine_shifted = shifted;
        let mut i = Instrument::with_sound(RATE, &s);
        i.install(Some(sample.clone()));
        i.apply(Command::NoteOn { note: 60, velocity: 1.0 });
        let mut out = vec![0.0; 24_000 * 2];
        i.render(&mut out, 2);
        out.chunks(2).map(|f| f[0]).skip(4_000).collect::<Vec<f32>>()
    };
    let plain = play([0.0, 0.5, 0.0, 0.5]);
    let up = play([0.0, 1.0, 0.0, 0.5]);
    let f = reel_dsp::analysis::peak_freq(&up, 400.0, 500.0, RATE as f64);
    assert!(reel_dsp::analysis::cents(f, 440.0 * 2f64.powf(1.0 / 12.0)).abs() < 2.0, "{f}");
    let loud = play([0.0, 0.5, 0.0, 1.0]);
    let lift = reel_dsp::analysis::db(rms(&loud)) - reel_dsp::analysis::db(rms(&plain));
    assert!((lift - 12.0).abs() < 0.1, "full gain is 12 dB up: {lift}");
}

#[test]
fn a_released_sampler_note_rings_on_after_the_sound_changes_engine() {
    let mut s = sampler(Kind::Sampler);
    s.env.release = 0.5;
    let mut i = Instrument::with_sound(RATE, &s);
    i.install(Some(tone(2.0)));
    i.apply(Command::NoteOn { note: 60, velocity: 1.0 });
    let mut out = vec![0.0; 4_800 * 2];
    i.render(&mut out, 2);
    i.apply(Command::NoteOff { note: 60 });
    let fm = Sound::new("fm", Kind::Fm, reel_core::default_params(Kind::Fm), s.env);
    i.apply(fm.command());
    i.render(&mut out, 2);
    assert!(rms(&out[4_000..]) > 0.01, "the release goes on with the sampler's own points");
}

/// A drum kit as it was written before slices had a pan, a fade, channels or a boost.
const OLD_KIT: &str = "reelsynth sound
version 1
name Old kit
engine drum-sampler
params 0.5 0.5 0.5 0.5
envelope 0.002 0.2 0.8 0.1
effect delay off 0.6 0 0.45 0.5
modulator value off 0.45 0.8 0 0
effect-shifted 0 0 0 0
modulator-shifted 0 0 0 0
engine-shifted 0 0.5 0 0.5
play poly 0 2 1 12
sample take.wav
slice 0 0 0.25 0 once forward 1
slice 5 0.5 0.625 -3 loop reverse 0.75
end
";

#[test]
fn a_kit_from_before_is_read_at_rest_and_written_back_word_for_word() {
    let s = parse(OLD_KIT).unwrap();
    let old = DrumSlice {
        start: 0.5,
        end: 0.625,
        semis: -3.0,
        mode: SliceMode::Loop,
        reverse: true,
        level: 0.75,
        ..DrumSlice::default()
    };
    assert_eq!(s.slices[5], old);
    assert_eq!(to_text(&s), OLD_KIT);
}

#[test]
fn a_slice_s_mix_is_its_own_line_and_the_old_line_stays_readable_by_older_versions() {
    let mut s = parse(OLD_KIT).unwrap();
    s.slices[0] =
        DrumSlice { pan: -0.5, fade: 0.25, fade_end: FadeEnd::Attack, stacked: true, level: 2.0, ..s.slices[0] };
    s.slices[5].semis = -2.75;
    let text = to_text(&s);
    assert_eq!(parse(&text).unwrap(), s);
    assert!(text.contains("slice 0 0 0.25 0 once forward 1\n"), "{text}");
    assert!(text.contains("slice-mix 0 -0.5 0.25 attack stacked 2\n"), "{text}");
    assert_eq!(text.matches("slice-mix").count(), 1, "a slice at rest says nothing more");
    for (bad, why) in [
        ("slice-mix 0 2 0.25 attack stacked 2", "outside"),
        ("slice-mix 0 0 0 middle stacked 2", "neither attack nor release"),
        ("slice-mix 0 0 0 attack mono 2", "neither stereo nor stacked"),
        ("slice-mix 0 0 0 attack stacked 9", "outside"),
        ("slice-mix 3 0 0 attack stacked 1", "no points"),
        ("slice-mix 24 0 0 attack stacked 1", "not a slice number"),
    ] {
        let (_, reason) = parse(&text.replace("slice-mix 0 -0.5 0.25 attack stacked 2", bad)).unwrap_err();
        assert!(reason.contains(why), "{bad}: {reason}");
    }
}
