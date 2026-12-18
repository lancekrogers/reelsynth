use reel_dsp::analysis::{cents, db, max_step, peak_freq};
use reel_dsp::sample::Sample;
use reel_dsp::sampler::{
    DrumSampler, DrumSlice, FadeEnd, MAX_SLICE_LEVEL, ROOT, Region, SAMPLER_GAIN, SliceMode, SynthSampler, shape_hit,
    shaper_ms,
};
use reel_dsp::{Env, Frame, Play, PlayMode, note_hz, wav};

const SR: f32 = 44_100.0;

fn sine(hz: f64, secs: f32) -> Sample {
    let n = (secs * SR) as usize;
    Sample::new(
        (0..n)
            .map(|i| {
                let x = (0.5 * (std::f64::consts::TAU * hz * i as f64 / SR as f64).sin()) as f32;
                [x, x]
            })
            .collect(),
        SR,
    )
}

/// A ramp from -1 to 1 on the left and its negation on the right, so direction and position
/// are readable from any frame.
fn ramp(n: usize) -> Sample {
    Sample::new(
        (0..n)
            .map(|i| {
                let x = -1.0 + 2.0 * i as f32 / n as f32;
                [x, -x]
            })
            .collect(),
        SR,
    )
}

fn left(x: &[Frame]) -> Vec<f32> {
    x.iter().map(|f| f[0]).collect()
}

fn synth(params: [f32; 4], shifted: [f32; 4]) -> SynthSampler {
    let mut s = SynthSampler::new(SR);
    s.params = params;
    s.shifted = shifted;
    s.env = Env { attack: 0.0005, decay: 1.0, sustain: 1.0, release: 0.005 };
    s
}

#[test]
fn each_key_plays_the_sample_at_its_pitch_within_a_cent() {
    let sample = sine(440.0, 2.0);
    for note in [36u8, 48, 55, 60, 61, 67, 72, 84] {
        let mut s = synth([0.0, 0.0, 1.0, 1.0], [0.0, 0.5, 0.0, 0.5]);
        s.note_on(note, 1.0, sample.len());
        let mut out = vec![[0.0; 2]; 22_050];
        s.render(&sample, &mut out);
        let want = 440.0 * 2f64.powf((note as f64 - ROOT as f64) / 12.0);
        let got = peak_freq(&left(&out[2000..20_000]), want * 0.9, want * 1.1, SR as f64);
        assert!(cents(got, want).abs() < 1.0, "key {note}: {got:.3} Hz, want {want:.3}");
    }
    let _ = note_hz(60.0);
}

#[test]
fn the_root_key_copies_the_sample_exactly() {
    let sample = ramp(4000);
    let mut s = synth([0.0, 0.0, 1.0, 1.0], [0.0, 0.5, 0.0, 0.5]);
    s.env = Env { attack: 0.0, decay: 1.0, sustain: 1.0, release: 0.005 };
    s.note_on(ROOT, 1.0, sample.len());
    let mut out = vec![[0.0; 2]; 4000];
    s.render(&sample, &mut out);
    let k = out[1000][0] / sample.frames[1000][0];
    assert!((k - SAMPLER_GAIN).abs() < 1e-6, "one known level: {k}");
    for (i, (o, x)) in out.iter().zip(&sample.frames).enumerate().skip(500) {
        assert!((o[0] - x[0] * k).abs() < 1e-6 && (o[1] - x[1] * k).abs() < 1e-6, "frame {i}");
    }
}

#[test]
fn a_held_key_loops_the_region_without_a_click_and_plays_to_the_end_after() {
    let sample = sine(441.0, 1.0);
    let r = Region::of([0.0, 0.25, 0.5, 1.0], [0.0, 0.5, 0.3, 0.5], sample.len());
    assert!(r.loops() && r.fade > 0);
    let mut s = synth([0.0, 0.25, 0.5, 1.0], [0.0, 0.5, 0.3, 0.5]);
    s.note_on(ROOT, 1.0, sample.len());
    let mut out = vec![[0.0; 2]; 88_200];
    s.render(&sample, &mut out);
    assert!(s.active_voices() == 1, "still looping after two seconds of a one-second sample");
    let held = left(&out[1000..]);
    let smooth = 0.5 * SAMPLER_GAIN * std::f32::consts::TAU * 441.0 / SR;
    assert!(max_step(&held) < 1.5 * smooth, "a loop wrap is not a click: {}", max_step(&held));
    s.note_off(ROOT);
    let mut tail = vec![[0.0; 2]; 44_100];
    s.render(&sample, &mut tail);
    assert_eq!(s.active_voices(), 0, "released, it stops");
}

#[test]
fn reverse_plays_the_region_backwards() {
    let sample = ramp(10_000);
    let mut s = synth([0.2, 0.2, 0.2, 0.8], [1.0, 0.5, 0.0, 0.5]);
    s.note_on(ROOT, 1.0, sample.len());
    let mut out = vec![[0.0; 2]; 10_000];
    s.render(&sample, &mut out);
    let l = left(&out[100..5000]);
    assert!(l.windows(2).all(|w| w[1] < w[0]), "the ramp falls when read backwards");
    let played = out.iter().filter(|f| f[0] != 0.0).count();
    assert!((5990..=6010).contains(&played), "from 80 % back to 20 %: {played} frames");
}

#[test]
fn mono_mode_keeps_one_voice() {
    let sample = sine(440.0, 1.0);
    let mut s = synth([0.0, 0.0, 1.0, 1.0], [0.0, 0.5, 0.0, 0.5]);
    s.set_play(Play { mode: PlayMode::Mono, ..Play::default() });
    s.note_on(60, 1.0, sample.len());
    s.note_on(64, 1.0, sample.len());
    let mut out = vec![[0.0; 2]; 256];
    s.render(&sample, &mut out);
    assert_eq!(s.active_voices(), 1);
}

fn drums(slices: &[(usize, DrumSlice)]) -> DrumSampler {
    let mut d = DrumSampler::new(SR);
    for (i, s) in slices {
        d.slices[*i] = *s;
    }
    d
}

fn run(d: &mut DrumSampler, sample: &Sample, frames: usize) -> Vec<Frame> {
    let mut out = vec![[0.0; 2]; frames];
    let mut scratch = vec![[0.0; 2]; frames];
    d.render(sample, &mut out, &mut scratch);
    out
}

#[test]
fn a_slice_plays_exactly_its_frames_once() {
    let sample = ramp(20_000);
    let slice = DrumSlice { start: 0.15, end: 0.35, ..DrumSlice::default() };
    let mut d = drums(&[(1, slice)]);
    d.note_on(61, 1.0, sample.len());
    d.note_off(61);
    let out = run(&mut d, &sample, 6_000);
    assert_eq!(&out[..4_000], &sample.frames[3_000..7_000], "sample-exact at unity");
    assert!(out[4_000..].iter().all(|f| *f == [0.0; 2]), "and nothing after its out point");
    assert_eq!(d.active_voices(), 0);
}

#[test]
fn play_modes_loop_while_held_or_run_to_the_end() {
    let sample = ramp(20_000);
    let base = DrumSlice { start: 0.05, end: 0.1, ..DrumSlice::default() };
    let mut d = drums(&[(0, DrumSlice { mode: SliceMode::Loop, ..base })]);
    d.note_on(60, 1.0, sample.len());
    let out = run(&mut d, &sample, 3_500);
    assert_eq!(out[2_500], sample.frames[1_500], "looped back to the in point");
    d.note_off(60);
    run(&mut d, &sample, 200);
    assert_eq!(d.active_voices(), 0, "a loop stops shortly after its key is let go");

    let mut d = drums(&[(0, DrumSlice { mode: SliceMode::ToEnd, ..base })]);
    d.note_on(60, 1.0, sample.len());
    let out = run(&mut d, &sample, 20_000);
    assert_eq!(out[18_000], sample.frames[19_000], "to the end of the recording");

    let mut d = drums(&[(0, DrumSlice { reverse: true, ..base })]);
    d.note_on(60, 1.0, sample.len());
    let out = run(&mut d, &sample, 1_500);
    assert_eq!(out[0], sample.frames[1_999]);
    assert_eq!(out[999], sample.frames[1_000]);
    assert_eq!(out[1_000], [0.0; 2]);
}

#[test]
fn keys_past_the_last_slice_wrap_and_a_slice_can_be_tuned() {
    assert_eq!(reel_dsp::sampler::slice_of(84), 0);
    assert_eq!(reel_dsp::sampler::slice_of(59), 23);
    let sample = sine(441.0, 1.0);
    let slice = DrumSlice { start: 0.0, end: 1.0, semis: 12.0, ..DrumSlice::default() };
    let mut d = drums(&[(0, slice)]);
    d.note_on(84, 1.0, sample.len());
    let out = run(&mut d, &sample, 20_000);
    let f = peak_freq(&left(&out[1000..19_000]), 800.0, 1000.0, SR as f64);
    assert!(cents(f, 882.0).abs() < 1.0, "{f}");
}

#[test]
fn the_shaper_is_exact_when_neutral_and_raises_the_onset_when_turned_up() {
    let mut hits = vec![[0.0f32; 2]; 44_100];
    for k in 0..4 {
        for i in 0..2_000 {
            let x = 0.8 * (-(i as f32) / 300.0).exp() * ((i as f32) * 0.3).sin();
            hits[k * 10_000 + i] = [x, x];
        }
    }
    let sample = Sample::new(hits, SR);
    let slice = DrumSlice { start: 0.0, end: 1.0, ..DrumSlice::default() };
    let mut d = drums(&[(0, slice)]);
    d.set_shaper([0.5, 0.5, 0.5, 0.5]);
    d.note_on(60, 1.0, sample.len());
    let neutral = run(&mut d, &sample, 44_100);
    assert_eq!(neutral, sample.frames);
    let mut d = drums(&[(0, slice)]);
    d.set_shaper([1.0, 0.5, 0.0, 0.3]);
    d.note_on(60, 1.0, sample.len());
    let shaped = run(&mut d, &sample, 44_100);
    let level = |x: &[Frame], a: usize, b: usize| x[a..b].iter().map(|f| f[0].abs()).fold(0.0f32, f32::max);
    assert!(level(&shaped, 0, 100) > 1.5 * level(&neutral, 0, 100), "the onset is louder");
    assert!(level(&shaped, 1500, 2000) < 0.5 * level(&neutral, 1500, 2000), "the body is quieter");
}

#[test]
fn float_wav_files_round_trip_exactly_and_others_read() {
    let dir = std::env::temp_dir().join(format!("reelsynth-wav-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sample = ramp(1234);
    let path = dir.join("a.wav");
    wav::write_float(&path, &sample.frames, 44_100).unwrap();
    let back = wav::read(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(back.frames, sample.frames);
    assert_eq!(back.rate, 44_100);
    wav::write(&path, &sample.frames, 48_000).unwrap();
    let back = wav::read(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(back.rate, 48_000);
    assert!(back.frames.iter().zip(&sample.frames).all(|(a, b)| (a[0] - b[0]).abs() < 1e-4));
    assert!(wav::read(b"RIFF....WAVEjunk").is_err());
    assert_eq!(wav::read(b"hello").err().unwrap(), "not a WAV file");
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(&dir).unwrap();
}

#[test]
fn a_sample_at_another_rate_keeps_its_pitch_and_length() {
    let s = sine(1000.0, 1.0).at_rate(48_000.0);
    assert!((s.len() as i64 - 48_000).abs() <= 1);
    let f = peak_freq(&left(&s.frames[1000..40_000]), 900.0, 1100.0, 48_000.0);
    assert!(cents(f, 1000.0).abs() < 1.0, "{f}");
}

#[test]
fn a_drum_take_is_cut_at_its_hits() {
    let mut take = vec![[0.0f32; 2]; 48_000];
    let at = [1_000usize, 13_000, 20_000, 36_000];
    for (k, a) in at.iter().enumerate() {
        for i in 0..8_000.min(48_000 - a) {
            let x = (0.9 - 0.2 * k as f32) * (-(i as f32) / 900.0).exp() * ((i as f32) * 0.2).sin().signum();
            take[a + i] = [x, x];
        }
    }
    let hits = reel_dsp::sample::hits(&take, 48_000.0, 24);
    let starts: Vec<usize> = hits.iter().map(|h| h.0).collect();
    assert_eq!(starts, at.to_vec());
    assert_eq!(hits[3].1, 48_000);
    assert_eq!(hits[0].1, 13_000);
    assert!(reel_dsp::sample::hits(&[[0.0; 2]; 100], 48_000.0, 24).is_empty());
}

#[test]
fn a_loop_fade_with_the_loop_at_the_start_never_dips_either_way() {
    let sample = sine(441.0, 1.0);
    for reverse in [0.0, 1.0] {
        let mut s = synth([0.0, 0.0, 1.0, 1.0], [reverse, 0.5, 0.5, 0.5]);
        s.note_on(ROOT, 1.0, sample.len());
        let mut out = vec![[0.0; 2]; 132_300];
        s.render(&sample, &mut out);
        let held = left(&out[4_000..]);
        let levels: Vec<f64> = held.chunks(441).map(reel_dsp::analysis::rms).collect();
        let (lo, hi) = levels.iter().fold((f64::MAX, 0.0f64), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(lo > 0.7 * hi, "reverse {reverse}: the level dips to {lo} of {hi} at the loop");
        let smooth = 0.5 * SAMPLER_GAIN * std::f32::consts::TAU * 441.0 / SR;
        assert!(max_step(&held) < 1.5 * smooth, "reverse {reverse}: a click at the loop: {}", max_step(&held));
    }
}

#[test]
fn a_short_loop_holds_even_at_the_top_of_the_keyboard() {
    let sample = sine(441.0, 1.0);
    let short = 20.0 / 44_100.0;
    let mut s = synth([0.5, 0.5, 0.5 + short, 1.0], [0.0, 0.5, 0.0, 0.5]);
    s.note_on(127, 1.0, sample.len());
    let mut out = vec![[0.0; 2]; 44_100];
    s.render(&sample, &mut out);
    assert_eq!(s.active_voices(), 1, "a held key keeps looping however fast it reads");
    let slice =
        DrumSlice { start: 0.5, end: 0.5 + 3.0 / 44_100.0, semis: 24.0, mode: SliceMode::Loop, ..DrumSlice::default() };
    let mut d = drums(&[(0, slice)]);
    d.note_on(60, 1.0, sample.len());
    run(&mut d, &sample, 20_000);
    assert_eq!(d.active_voices(), 1);
}

#[test]
fn a_float_wav_with_infinities_and_nan_reads_as_silence_there() {
    let dir = std::env::temp_dir().join(format!("reelsynth-wav-nan-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bad.wav");
    let frames = [[0.5, -0.5], [f32::NAN, f32::INFINITY], [f32::NEG_INFINITY, 9.0], [0.25, 0.25]];
    reel_dsp::wav::write_float(&path, &frames, 48_000).unwrap();
    let got = reel_dsp::wav::read(&std::fs::read(&path).unwrap()).unwrap().frames;
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(got, vec![[0.5, -0.5], [0.0, 0.0], [0.0, 4.0], [0.25, 0.25]]);
}

/// A recording with a steady left of 0.5 and right of 0.25.
fn steady(frames: usize) -> Sample {
    Sample::new(vec![[0.5, 0.25]; frames], SR)
}

fn whole() -> DrumSlice {
    DrumSlice { start: 0.0, end: 1.0, ..DrumSlice::default() }
}

fn played(slice: DrumSlice, sample: &Sample, frames: usize) -> Vec<Frame> {
    let mut d = drums(&[(0, slice)]);
    d.note_on(60, 1.0, sample.len());
    run(&mut d, sample, frames)
}

#[test]
fn a_slice_pans_fades_and_turns_up_by_its_own_values_only() {
    let sample = steady(1_000);
    let at = |s: DrumSlice| played(s, &sample, 1_000)[500];
    for (pan, want) in [(-1.0, [0.5, 0.0]), (-0.5, [0.5, 0.125]), (0.0, [0.5, 0.25]), (0.5, [0.25, 0.25])] {
        assert_eq!(at(DrumSlice { pan, ..whole() }), want, "pan {pan}");
    }
    let loud = at(DrumSlice { level: MAX_SLICE_LEVEL, ..whole() });
    assert!((reel_dsp::analysis::db(loud[0] as f64 / 0.5) - 12.0).abs() < 0.01, "{loud:?}");

    let mut d = drums(&[(0, DrumSlice { pan: 1.0, level: 0.5, fade: 1.0, ..whole() }), (1, whole())]);
    d.note_on(61, 1.0, sample.len());
    assert_eq!(run(&mut d, &sample, 1_000), sample.frames, "another key's slice is left exactly as it is");
}

#[test]
fn a_fade_takes_its_share_of_the_slice_at_the_end_it_is_set_to() {
    for frames in [1_000usize, 2_000] {
        let sample = steady(frames);
        let level = |s: DrumSlice, share: f64| played(s, &sample, frames)[(share * frames as f64) as usize][0] / 0.5;
        for reverse in [false, true] {
            let out = DrumSlice { fade: 0.5, reverse, ..whole() };
            let rise = DrumSlice { fade_end: FadeEnd::Attack, ..out };
            for (share, falls, rises) in [(0.0, 1.0, 0.0), (0.25, 1.0, 0.5), (0.5, 1.0, 1.0), (0.75, 0.5, 1.0)] {
                assert!((level(out, share) - falls).abs() < 0.003, "{frames} frames, release, at {share}");
                assert!((level(rise, share) - rises).abs() < 0.003, "{frames} frames, attack, at {share}");
            }
        }
        let last = played(DrumSlice { fade: 0.5, ..whole() }, &sample, frames)[frames - 1][0];
        assert!(last < 0.005, "it ends at nothing: {last}");
    }
}

#[test]
fn stacked_channels_play_together_in_the_middle_and_pan_as_one() {
    let frames: Vec<Frame> =
        (0..2_000).map(|i| [(i as f32 * 0.1).sin() * 0.8, (i as f32 * 0.37).sin() * 0.6]).collect();
    let sample = Sample::new(frames.clone(), SR);
    let stacked = DrumSlice { stacked: true, ..whole() };
    for (x, f) in played(stacked, &sample, 2_000).iter().zip(&frames) {
        assert_eq!(*x, [0.5 * (f[0] + f[1]); 2]);
    }
    let right = played(DrumSlice { pan: 1.0, ..stacked }, &sample, 2_000);
    assert!(right.iter().all(|x| x[0] == 0.0) && right[1_000][1] != 0.0);
    let mono = Sample::new(vec![[0.3; 2]; 500], SR);
    assert_eq!(played(stacked, &mono, 500), mono.frames, "a mono recording is no louder or softer stacked");
}

#[test]
fn slices_do_not_depend_on_the_block_length() {
    let sample = ramp(9_000);
    let kit: Vec<(usize, DrumSlice)> = (0..6)
        .map(|i| {
            let x = i as f32;
            let s = DrumSlice {
                start: 0.1 * x,
                end: 0.1 * x + 0.3,
                semis: 1.5 * x - 3.0,
                mode: SliceMode::ALL[i % 3],
                reverse: i % 2 == 1,
                level: 0.5 + 0.2 * x,
                pan: 0.3 * x - 0.8,
                fade: 0.15 * x,
                fade_end: if i > 2 { FadeEnd::Attack } else { FadeEnd::Release },
                stacked: i % 3 == 1,
            };
            (i, s)
        })
        .collect();
    let render = |block: usize| {
        let mut d = drums(&kit);
        (0..6).for_each(|k| d.note_on(60 + k, 0.8, sample.len()));
        (0..5_000usize.div_ceil(block)).flat_map(|_| run(&mut d, &sample, block)).take(5_000).collect::<Vec<_>>()
    };
    let one = render(5_000);
    for block in [1, 64, 333] {
        assert!(render(block) == one, "in blocks of {block}");
    }
}

/// A steady tone that falls by `fall` nepers a second, through the shaper, at `rate`.
fn shaped(p: [f32; 4], fall: f32, rate: f32) -> Vec<f32> {
    let mut x: Vec<Frame> = (0..(0.5 * rate) as usize)
        .map(|i| [(-fall * i as f32 / rate).exp() * if i % 2 == 0 { 0.5 } else { -0.5 }; 2])
        .collect();
    shape_hit(p, rate, &mut x);
    left(&x)
}

#[test]
fn each_value_of_the_hit_shaper_moves_its_own_part_of_a_hit_by_its_decibels() {
    let rate = SR;
    let at = |x: &[f32], ms: f32| db(x[(ms * rate / 1000.0) as usize].abs() as f64);
    let plain = shaped([0.5; 4], 5.0, rate);
    let moved = |p: [f32; 4], ms: f32| at(&shaped(p, 5.0, rate), ms) - at(&plain, ms);
    for v in [0.0f32, 0.25, 0.75, 1.0] {
        let want = (v as f64 - 0.5) * 24.0;
        let start = moved([v, 0.5, 0.5, 0.0], 0.0);
        assert!((start - want).abs() < 0.2, "attack {v} moves the start {start:.2} dB, not {want}");
        assert!(moved([v, 0.5, 0.5, 0.0], 200.0).abs() < 1.0, "and leaves the tail");
        let tail = moved([0.5, 0.5, v, 0.0], 200.0);
        assert!((tail - want).abs() < 1.0, "release {v} moves the tail {tail:.2} dB, not {want}");
        assert!(moved([0.5, 0.5, v, 0.0], 0.0).abs() < 0.2, "and leaves the start");
        for ms in [0.0, 50.0, 200.0] {
            let all = moved([0.5, v, 0.5, 0.5], ms);
            assert!((all - want).abs() < 1e-3, "gain {v} at {ms} ms: {all:.3} dB");
        }
    }
    // How long the raised start takes to come half way back, in decibels.
    let half = |v: f32| {
        let x = shaped([1.0, 0.5, 0.5, v], 0.0, rate);
        let n = x.iter().position(|a| db(a.abs() as f64 / 0.5) < 6.0).unwrap();
        n as f32 * 1000.0 / rate
    };
    let (short, long) = (half(0.0), half(1.0));
    assert!((long / short / 25.0 - 1.0).abs() < 0.05, "{short:.2} ms to {long:.2} ms over the timing's range");
    assert!((short / shaper_ms(0.0) - 2.77).abs() < 0.1, "{short}");
}

#[test]
fn the_hit_shaper_does_the_same_at_every_rate_and_in_every_block() {
    let p = [0.9, 0.6, 0.2, 0.7];
    let (a, b) = (shaped(p, 5.0, 44_100.0), shaped(p, 5.0, 96_000.0));
    for ms in [0.0f32, 2.0, 10.0, 40.0, 150.0, 400.0] {
        let at = |x: &[f32], rate: f32| db(x[(ms * rate / 1000.0).round() as usize].abs() as f64);
        let apart = at(&a, 44_100.0) - at(&b, 96_000.0);
        assert!(apart.abs() < 0.1, "{ms} ms: {apart:.3} dB apart");
    }
    let sample = sine(200.0, 1.0);
    let play = |block: usize| {
        let mut d = drums(&[(0, DrumSlice { start: 0.0, end: 1.0, ..DrumSlice::default() })]);
        d.set_shaper(p);
        d.note_on(60, 1.0, sample.len());
        let mut out = vec![[0.0; 2]; 9_000];
        let mut scratch = vec![[0.0; 2]; 1024];
        out.chunks_mut(block).for_each(|o| d.render(&sample, o, &mut scratch));
        out
    };
    let whole = play(1000);
    assert!([1, 7, 64, 333].iter().all(|b| play(*b) == whole));
}
