//! The two-tone drum engine: a pitch, a fall and a colour of its own on every key.

use reel_dsp::analysis::*;
use reel_dsp::sampler::{FIRST_DRUM_KEY, SLICES};
use reel_dsp::two_tone::*;
use reel_dsp::{Env, Kind, MAX_VOICES, Synth, seconds};

/// Opens at once and stays open, so only the engine's own envelopes are heard.
const OPEN: Env = Env { attack: 0.0, decay: 0.1, sustain: 1.0, release: 4.0 };
const SILENT: [f32; 3] = [0.5, 0.1, 0.0];

fn first(note: f64, wave: usize, envelope: f32, cross: f32) -> Tone {
    Tone {
        main: [tone_pitch(note), wave_value(wave), envelope, cross],
        shifted: [SILENT[0], SILENT[1], SILENT[2], 1.0],
    }
}

fn kit(tones: &[(usize, Tone)], sr: f32) -> Synth {
    let mut s = Synth::new(Kind::TwoTone, [0.0; 4], OPEN, sr);
    for (k, t) in tones {
        s.set_tone(*k, *t);
    }
    s
}

/// One hit of key `key` rendered in blocks of `block`.
fn hit(s: &mut Synth, key: usize, secs: f32, block: usize) -> Vec<f32> {
    s.note_on(FIRST_DRUM_KEY + key as u8, 1.0);
    let mut out = vec![0.0; seconds(secs, s.sr)];
    out.chunks_mut(block).for_each(|c| s.render(c));
    out
}

/// The level of the part between two frequencies, from tones spread evenly over it.
fn band_rms(x: &[f32], lo: f64, hi: f64, sr: f64) -> f64 {
    let n = 300;
    let power = |i: usize| tone(x, lo + (hi - lo) * (i as f64 + 0.5) / n as f64, sr).powi(2);
    ((0..n).map(power).sum::<f64>() / n as f64 * (hi - lo)).sqrt()
}

fn hz(note: f64) -> f64 {
    440.0 * 2f64.powf((note - 69.0) / 12.0)
}

#[test]
fn every_key_has_its_own_pitch_and_fall_at_every_rate() {
    for sr in [44_100.0f32, 48_000.0, 96_000.0] {
        for key in 0..SLICES {
            let note = 50.0 + 2.0 * key as f64;
            let fall = 0.6 + 0.08 * key as f64;
            let mut s = kit(&[(key, first(note, 0, fall_value(fall), 0.0))], sr);
            let x = hit(&mut s, key, 1.5, 256);
            let from = seconds(0.02, sr);
            let f = peak_freq(&x[from..from + seconds(0.4, sr)], hz(note) * 0.94, hz(note) * 1.06, sr as f64);
            assert!(cents(f, hz(note)).abs() < 5.0, "{sr} Hz, key {key}: {f:.2} Hz, not {:.2}", hz(note));
            let t = decay_time(&x, seconds(0.02, sr), 20.0, sr as f64).expect("it falls");
            assert!((t - fall / 3.0).abs() < 0.03 * fall, "{sr} Hz, key {key}: 20 dB in {t:.3} s of {fall}");
        }
    }
}

#[test]
fn keys_two_octaves_apart_play_the_same_sound_and_neighbours_do_not() {
    let play = |key: usize| hit(&mut Synth::new(Kind::TwoTone, [0.0; 4], OPEN, 48_000.0), key, 0.1, 64);
    assert_eq!(play(3), play(4), "one sound given for all the keys is on all of them");
    let kit = |note: u8| {
        let mut s = Synth::new(Kind::TwoTone, [0.0; 4], OPEN, 48_000.0);
        first_kit().into_iter().enumerate().for_each(|(k, t)| s.set_tone(k, t));
        s.note_on(note, 1.0);
        let mut x = vec![0.0; 9600];
        s.render(&mut x);
        x
    };
    assert_eq!(kit(60), kit(84));
    assert_eq!(kit(60), kit(36));
    let all: Vec<_> = (60..84).map(kit).collect();
    for (i, a) in all.iter().enumerate() {
        assert!(peak(a) > 0.02, "key {i} sounds: {}", peak(a));
        assert!(all[..i].iter().all(|b| a != b), "key {i} repeats another");
    }
}

#[test]
fn the_envelope_falls_longer_to_the_middle_then_drops_the_pitch() {
    let falls: Vec<_> = (1..=10).map(|i| Fall::of(0.05 * i as f32)).collect();
    assert!(falls.windows(2).all(|w| w[0].seconds < w[1].seconds) && falls.iter().all(|f| f.drop == 0.0));
    let drops: Vec<_> = (11..=20).map(|i| Fall::of(0.05 * i as f32)).collect();
    assert!(drops.windows(2).all(|w| w[0].seconds > w[1].seconds && w[0].drop < w[1].drop));
    for s in [0.02, 0.4, 2.9] {
        assert!((Fall::of(fall_value(s)).seconds / s - 1.0).abs() < 1e-3);
    }
    for s in [0.07, 0.4, 2.9] {
        assert!((Fall::of(drop_value(s)).seconds / s - 1.0).abs() < 1e-3);
    }

    let sr = 48_000.0;
    let v = drop_value(1.5);
    let mut s = kit(&[(0, first(45.0, 0, v, 0.0))], sr);
    let x = hit(&mut s, 0, 1.2, 480);
    let pitch = |from: f32, to: f32| peak_freq(&x[seconds(from, sr)..seconds(to, sr)], 60.0, 900.0, sr as f64);
    let (early, late) = (pitch(0.0, 0.03), pitch(0.8, 1.2));
    assert!(cents(late, hz(45.0)).abs() < 10.0, "it lands on its pitch: {late:.1}");
    let want = Fall::of(v).above(0.015);
    let heard = cents(early, hz(45.0)) / 100.0;
    assert!((heard - want).abs() < 2.0, "{heard:.1} semitones up at the start, not {want:.1}");
}

#[test]
fn cross_modulation_adds_sidebands_a_second_pitch_apart() {
    let sr = 48_000.0;
    let long = fall_value(3.0);
    let with = |cross: f32| {
        let mut t = first(81.0, 0, long, cross);
        t.shifted = [tone_pitch(67.0), wave_value(0), long, 1.0];
        let x = hit(&mut kit(&[(0, t)], sr), 0, 0.11, 256);
        x[seconds(0.01, sr)..].to_vec()
    };
    let side = |x: &[f32]| tone(x, hz(81.0) + hz(67.0), sr as f64) / tone(x, hz(81.0), sr as f64);
    assert!(db(side(&with(0.0))) < -50.0, "without it there is no sideband");
    for cross in [0.08, 0.15] {
        // The first sideband of a small swing is half the swing, here as far as the second has fallen.
        let want = 0.5 * tone_cross(cross) * Fall::of(long).level(0.05);
        let got = side(&with(cross));
        assert!(db(got / want).abs() < 1.0, "{cross}: {:.1} dB, not {:.1}", db(got), db(want));
    }
}

#[test]
fn the_second_oscillator_has_its_own_pitch_wave_and_fall_and_the_filter_takes_both() {
    let sr = 48_000.0;
    let mut t = first(57.0, 0, fall_value(0.3), 0.0);
    t.shifted = [tone_pitch(76.0), wave_value(2), fall_value(2.0), 1.0];
    let x = hit(&mut kit(&[(5, t)], sr), 5, 1.0, 256);
    let part = |x: &[f32], f: f64, a: f32| tone(&x[seconds(a, sr)..seconds(a + 0.1, sr)], f, sr as f64);
    assert!(part(&x, hz(57.0), 0.0) > 0.01 && part(&x, hz(57.0), 0.6) < 0.02 * part(&x, hz(57.0), 0.0));
    let rings = part(&x, hz(76.0), 0.6) / part(&x, hz(76.0), 0.0);
    assert!(db(rings / Fall::of(t.shifted[2]).level(0.6)).abs() < 1.0, "the second falls by its own time: {rings}");
    assert!(part(&x, 2.0 * hz(76.0), 0.0) > 0.3 * part(&x, hz(76.0), 0.0), "a saw has its octave");
    let dark = Tone { shifted: [t.shifted[0], t.shifted[1], t.shifted[2], 0.2], ..t };
    let cut = tone_cutoff(0.2);
    let y = hit(&mut kit(&[(5, dark)], sr), 5, 1.0, 256);
    for f in [hz(57.0), hz(76.0)] {
        let want = -10.0 * (1.0 + (f / cut).powi(4)).log10();
        let got = db(part(&y, f, 0.0) / part(&x, f, 0.0));
        assert!((got - want).abs() < 1.5, "{f:.0} Hz through {cut:.0} Hz: {got:.1} dB, not {want:.1}");
    }
}

#[test]
fn noise_is_brighter_at_a_higher_pitch_and_the_same_at_every_rate() {
    let bright = |note: f64, sr: f32| {
        let x = hit(&mut kit(&[(0, first(note, 4, 0.5, 0.0))], sr), 0, 0.5, 256);
        let x = &x[seconds(0.01, sr)..];
        let low = band_rms(x, 20.0, 2000.0, sr as f64);
        (band_rms(x, 2000.0, 16_000.0, sr as f64) / low, low)
    };
    let (dull, crisp) = (bright(50.0, 48_000.0).0, bright(100.0, 48_000.0).0);
    assert!(crisp > 4.0 * dull, "{dull:.3} then {crisp:.3}");
    for note in [50.0, 100.0] {
        let (a, b) = (bright(note, 44_100.0), bright(note, 96_000.0));
        assert!((db(a.0 / b.0)).abs() < 1.5 && db(a.1 / b.1).abs() < 1.5, "note {note}: {a:?} {b:?}");
    }
}

#[test]
fn blocks_of_any_length_render_the_same_frames() {
    for (name, tones) in KITS {
        let render = |block: usize| {
            let mut s = Synth::new(Kind::TwoTone, [0.0; 4], OPEN, 44_100.0);
            tones().into_iter().enumerate().for_each(|(k, t)| s.set_tone(k, t));
            (0..6).flat_map(|k| hit(&mut s, 3 * k, 0.05, block)).collect::<Vec<_>>()
        };
        let whole = render(4096);
        for block in [1, 37, 64, 500] {
            assert!(render(block) == whole, "{name} in blocks of {block}");
        }
    }
}

#[test]
fn eight_hits_at_every_extreme_stay_finite_and_under_full_scale() {
    for m in 0..256u32 {
        let at = |i: u32| if m >> i & 1 == 1 { 1.0 } else { 0.01 };
        let t = Tone { main: [0, 1, 2, 3].map(at), shifted: [4, 5, 6, 7].map(at) };
        let mut s = Synth::new(Kind::TwoTone, [0.0; 4], OPEN, 44_100.0);
        for k in 0..MAX_VOICES {
            s.set_tone(k, t);
            s.note_on(FIRST_DRUM_KEY + k as u8, 1.0);
        }
        let mut x = vec![0.0; 6000];
        s.render(&mut x);
        assert!(x.iter().all(|v| v.is_finite()) && peak(&x) < 1.0, "{t:?}: {}", peak(&x));
    }
}

#[test]
fn bend_moves_every_key_and_mono_does_not_slide_one_sound_into_another() {
    let sr = 48_000.0;
    let mut s = kit(&[(0, first(57.0, 0, 0.5, 0.0)), (7, first(69.0, 0, 0.5, 0.0))], sr);
    s.set_play(reel_dsp::Play { mode: reel_dsp::PlayMode::Mono, portamento: 0.5, ..Default::default() });
    s.set_bend(1.0);
    hit(&mut s, 0, 0.1, 64);
    let x = hit(&mut s, 7, 0.5, 64);
    let up = hz(69.0 + s.play().bend_range as f64);
    let f = peak_freq(&x, up * 0.95, up * 1.05, sr as f64);
    assert!(cents(f, up).abs() < 4.0, "{f:.1} Hz, not {up:.1}");
}
