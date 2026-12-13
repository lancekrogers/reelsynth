use reel_core::preset::{parse, to_text};
use reel_core::samples::sample_link;
use reel_core::{Command, Instrument, Render, Sound};
use reel_dsp::analysis::rms;
use reel_dsp::sample::Sample;
use reel_dsp::sampler::{DrumSlice, SliceMode};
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
    s.slices[5] = DrumSlice { start: 0.5, end: 0.625, semis: -3.0, mode: SliceMode::Loop, reverse: true, level: 0.75 };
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
