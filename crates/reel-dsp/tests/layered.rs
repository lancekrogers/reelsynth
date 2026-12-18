//! What each value of the two-layer and noisy-saw engines does, measured on held notes.

use reel_dsp::analysis::{cents, db, max_step, peak, peak_freq, rms, tone};
use reel_dsp::layers::{Contour, cross_index, second_cents, second_value};
use reel_dsp::measure::demo_settings;
use reel_dsp::noisy::{HUM_HZ, MAX_DETUNE, notches};
use reel_dsp::{Env, Event, Kind, MAX_VOICES, Params, Play, PlayMode, SR, Synth, Values, note_hz, render, seconds};

const SRD: f64 = SR as f64;
const A4: u8 = 69;
const A2: u8 = 45;
const HOLD: Env = Env { attack: 0.0, decay: 0.1, sustain: 1.0, release: 0.1 };
const SINE: f32 = 0.1;

fn layers(params: Params, shifted: Params) -> Synth {
    Synth::new(Kind::Layers, Values { params, shifted: Some(shifted) }, HOLD, SR)
}

fn play(mut s: Synth, note: u8, from: f64, secs: f64) -> Vec<f32> {
    s.note_on(note, 1.0);
    let mut out = vec![0.0; ((from + secs) * SRD) as usize];
    s.render(&mut out);
    out.split_off((from * SRD) as usize)
}

/// A held two-layer note once it has settled.
fn held(params: Params, shifted: Params, note: u8, secs: f64) -> Vec<f32> {
    play(layers(params, shifted), note, 0.25, secs)
}

fn noisy(p: Params, note: u8, secs: f64) -> Vec<f32> {
    play(Synth::new(Kind::Noisy, p, HOLD, SR), note, 0.25, secs)
}

fn against(x: &[f32], f: f64, reference: f64) -> f64 {
    db(tone(x, f, SRD) / tone(x, reference, SRD))
}

#[test]
fn both_layered_engines_play_a4_within_a_cent_of_440_hz() {
    for kind in [Kind::Layers, Kind::Noisy] {
        let s = &demo_settings(kind)[0];
        let x = play(Synth::new(kind, s.values(), HOLD, SR), A4, 0.25, 1.0);
        let c = cents(peak_freq(&x, 436.0, 444.0, SRD), 440.0);
        assert!(c.abs() < 1.0, "{}: {c:.2} cents off", kind.name());
    }
}

#[test]
fn the_crossfade_goes_from_the_first_layer_to_the_second() {
    let fifth = 440.0 * 2f64.powf(700.0 / 1200.0);
    let row = [second_value(700.0), SINE, 0.5, 1.0];
    let levels = |fade: f32| {
        let x = held([fade, SINE, 0.5, 0.0], row, A4, 1.0);
        (tone(&x, 440.0, SRD), tone(&x, fifth, SRD))
    };
    let (a, b) = levels(0.0);
    assert!(db(b / a) < -60.0, "only the first: {:.1} dB", db(b / a));
    let (a, b) = levels(1.0);
    assert!(db(a / b) < -60.0, "only the second: {:.1} dB", db(a / b));
    let (a, b) = levels(0.5);
    assert!(db(a / b).abs() < 0.2, "both alike halfway: {:.2} dB", db(a / b));
    let (a, b) = levels(0.25);
    assert!((db(b / a) + 9.54).abs() < 0.2, "a quarter over, one to three: {:.2} dB", db(b / a));
}

#[test]
fn the_second_frequency_steps_by_cents_then_semitones_two_octaves_either_way() {
    assert_eq!((second_cents(0.0), second_cents(0.5), second_cents(1.0)), (-2400.0, 0.0, 2400.0));
    for want in [-2400.0, -700.0, -100.0, -8.0, 0.0, 3.0, 35.0, 100.0, 1200.0, 2400.0] {
        assert_eq!(second_cents(second_value(want)), want);
        let f = 440.0 * 2f64.powf(want / 1200.0);
        let x = held([1.0, SINE, 0.5, 0.0], [second_value(want), SINE, 0.5, 1.0], A4, 2.0);
        let off = cents(peak_freq(&x, f * 0.99, f * 1.01, SRD), f);
        assert!(off.abs() < 0.5, "{want} cents: {off:.2} off");
    }
}

#[test]
fn each_layer_plays_its_own_five_waves() {
    let f = note_hz(A2 as f32) as f64;
    let unison = second_value(0.0);
    for layer in [0, 1] {
        let harmonics = |k: usize| {
            let wave = (k as f32 + 0.5) / 5.0;
            let (one, two) = if layer == 0 { (wave, SINE) } else { (SINE, wave) };
            let x = held([layer as f32, one, 0.5, 0.0], [unison, two, 0.5, 1.0], A2, 1.0);
            [2.0, 3.0, 4.0].map(|h| against(&x, h * f, f))
        };
        let [sine, triangle, saw, square, pulse] = [0, 1, 2, 3, 4].map(harmonics);
        let near = |got: f64, want: f64| (got - want).abs() < 0.4;
        assert!(sine.iter().all(|h| *h < -60.0), "layer {layer} sine {sine:.1?}");
        assert!(triangle[0] < -60.0 && near(triangle[1], -19.1), "layer {layer} triangle {triangle:.1?}");
        assert!(near(saw[0], -6.0) && near(saw[1], -9.5), "layer {layer} saw {saw:.1?}");
        assert!(square[0] < -60.0 && near(square[1], -9.5), "layer {layer} square {square:.1?}");
        assert!(near(pulse[0], -3.0) && pulse[2] < -50.0, "layer {layer} pulse {pulse:.1?}");
    }
}

#[test]
fn each_layer_falls_holds_or_rises_by_its_own_envelope() {
    let fifth = 440.0 * 2f64.powf(700.0 / 1200.0);
    let play_both =
        |one: f32, two: f32| play(layers([0.5, SINE, one, 0.0], [second_value(700.0), SINE, two, 1.0]), A4, 0.0, 1.2);
    let change = |x: &[f32], f: f64, from: f64, to: f64| {
        let at = |t: f64| tone(&x[((t - 0.05) * SRD) as usize..((t + 0.05) * SRD) as usize], f, SRD);
        db(at(to) / at(from))
    };
    let Contour::Fall(fall) = Contour::of(0.3) else { panic!("0.3 falls") };
    let x = play_both(0.3, 0.5);
    let (one, two) = (change(&x, 440.0, 0.2, 0.6), change(&x, fifth, 0.2, 0.6));
    assert!((one + 20.0 * 0.4 / fall).abs() < 0.3, "falls 20 dB every {fall:.2} s: {one:.2} dB in 0.4 s");
    assert!(two.abs() < 0.1, "the other holds: {two:.2} dB");
    let Contour::Rise(rise) = Contour::of(0.86) else { panic!("0.86 rises") };
    assert!((0.8..1.1).contains(&rise), "{rise}");
    let x = play_both(0.5, 0.86);
    let (one, two) = (change(&x, 440.0, 0.25, 0.75), change(&x, fifth, 0.25, 0.75));
    assert!((two - 9.54).abs() < 0.3, "three times as loud in three times the time: {two:.2} dB");
    assert!(one.abs() < 0.1, "the first holds: {one:.2} dB");
}

#[test]
fn cross_mod_puts_sidebands_either_side_at_the_second_layers_pitch() {
    let fm = 440.0 * 2f64.powf(700.0 / 1200.0);
    let v = 0.2f32.sqrt();
    assert!((cross_index(v) - 1.0).abs() < 1e-5);
    let row = [second_value(700.0), SINE, 0.5, 1.0];
    let x = held([0.0, SINE, 0.5, v], row, A4, 2.0);
    // One radian: the first sidebands are J1(1) / J0(1) of the note.
    for f in [fm - 440.0, fm + 440.0] {
        let d = against(&x, f, 440.0);
        assert!((d + 4.80).abs() < 0.3, "sideband at {f:.0} Hz: {d:.2} dB");
    }
    assert!(cents(peak_freq(&x, 436.0, 444.0, SRD), 440.0).abs() < 0.5, "the note stays in tune");
    let x = held([0.0, SINE, 0.5, 0.0], row, A4, 2.0);
    assert!(against(&x, fm + 440.0, 440.0) < -70.0, "none without cross mod");
    let fading = play(layers([0.0, SINE, 0.5, v], [row[0], SINE, 0.2, 1.0]), A4, 1.5, 1.0);
    assert!(against(&fading, fm + 440.0, 440.0) < -60.0, "it dies with the second layer's envelope");
}

#[test]
fn the_shifted_cutoff_filters_both_layers_twelve_db_an_octave() {
    let f = note_hz(A2 as f32) as f64;
    let corner = (4.0f64.ln() / (18_000.0 / f).ln()) as f32;
    for fade in [0.0, 1.0] {
        let play = |cutoff: f32| held([fade, 0.5, 0.5, 0.0], [second_value(0.0), 0.5, 0.5, cutoff], A2, 1.0);
        let (open, shut) = (play(1.0), play(corner));
        let fall = |h: f64| db(tone(&shut, h * f, SRD) / tone(&open, h * f, SRD));
        assert!(fall(1.0).abs() < 0.5, "two octaves under: {:.2} dB", fall(1.0));
        assert!((fall(4.0) + 3.0).abs() < 0.3, "at the cutoff: {:.2} dB", fall(4.0));
        let slope = fall(32.0) - fall(16.0);
        assert!((slope + 12.0).abs() < 1.0, "an octave: {slope:.1} dB");
    }
}

#[test]
fn striking_again_restarts_both_envelopes_without_a_click() {
    let mut s = layers([0.5, SINE, 0.7, 0.0], [second_value(0.0), SINE, 0.3, 1.0]);
    s.set_play(Play { mode: PlayMode::Mono, ..Play::default() });
    let struck = (1.5 * SRD) as usize;
    let mut x = vec![0.0; 2 * struck];
    s.note_on(A4, 1.0);
    s.render(&mut x[..struck]);
    s.note_on(A4, 1.0);
    s.render(&mut x[struck..]);
    let level = |from: f64| rms(&x[(from * SRD) as usize..((from + 0.02) * SRD) as usize]);
    for t in [0.02, 0.1, 0.4] {
        let d = db(level(1.5 + t) / level(t));
        assert!(d.abs() < 1.5, "{t} s after the second strike as after the first: {d:.2} dB");
    }
    let sine_step = std::f64::consts::TAU * 440.0 / SRD * peak(&x) as f64;
    assert!((max_step(&x[struck - 100..struck + 2000]) as f64) < 1.3 * sine_step, "no jump at the strike");
}

#[test]
fn every_corner_of_the_second_row_sounds_and_stays_under_full_scale() {
    let env = Env { attack: 0.0, decay: 0.3, sustain: 0.8, release: 0.1 };
    let corner = |m: usize| -> Params { std::array::from_fn(|i| if m & (1 << i) != 0 { 1.0 } else { 0.0 }) };
    let ev: Vec<Event> = [36u8, 48, 60, 64, 67, 72, 84, 96].map(|n| Event::on(0, n, 1.0)).to_vec();
    assert_eq!(ev.len(), MAX_VOICES);
    for m in 0..256 {
        let (params, shifted) = (corner(m & 15), corner(m >> 4));
        let x = render(Kind::Layers, Values { params, shifted: Some(shifted) }, env, &ev, seconds(1.2, SR), SR);
        let pk = peak(&x);
        assert!(x.iter().all(|v| v.is_finite()) && pk > 0.005 && pk < 1.0, "{params:?} {shifted:?}: peak {pk}");
    }
}

#[test]
fn modulation_beats_the_saws_at_half_the_notes_pitch() {
    for (v, want) in [(1.0, -6.02), (0.5, -15.56)] {
        let x = noisy([v, 0.0, 0.0, 0.0], A4, 1.0);
        let d = against(&x, 220.0, 440.0);
        assert!((d - want).abs() < 0.2, "modulation {v}: an octave down at {d:.2} dB, not {want}");
    }
    let x = noisy([0.0; 4], A4, 1.0);
    assert!(against(&x, 220.0, 440.0) < -70.0, "nothing there without it");
}

#[test]
fn ground_noise_adds_hum_at_one_pitch_on_every_key_and_hiss_between() {
    let hiss = |x: &[f32]| {
        let between: f64 = (0..40).map(|i| tone(x, 5_013.0 + 7.0 * i as f64, SRD).powi(2)).sum();
        db((between / 40.0).sqrt())
    };
    for note in [A4, A4 + 7] {
        let levels = [0.0, 0.25, 0.5, 1.0].map(|v| {
            let x = noisy([0.0, v, 0.0, 0.0], note, 2.0);
            (db(tone(&x, HUM_HZ, SRD)), hiss(&x), against(&x, 3.0 * HUM_HZ, HUM_HZ))
        });
        assert!(levels[0].0 < -90.0 && levels[0].1 < -80.0, "clean at 0: {levels:.1?}");
        for (a, b) in [(1, 2), (2, 3)] {
            let (hum, hiss) = (levels[b].0 - levels[a].0, levels[b].1 - levels[a].1);
            assert!((hum - 6.02).abs() < 0.2, "twice the value, twice the hum: {hum:.2} dB");
            assert!((hiss - 6.02).abs() < 0.5, "and twice the hiss: {hiss:.2} dB");
            assert!((levels[b].2 + 9.54).abs() < 0.3, "the hum's third harmonic: {:.2} dB", levels[b].2);
        }
    }
}

#[test]
fn the_phase_filter_cuts_two_notches_that_move_up_and_spare_the_note() {
    let f = note_hz(A2 as f32) as f64;
    let dry = noisy([0.0; 4], A2, 1.0);
    let change = |v: f32, h: f64| {
        let x = noisy([0.0, 0.0, v, 0.0], A2, 1.0);
        db(tone(&x, h * f, SRD) / tone(&dry, h * f, SRD))
    };
    for low in [3.0f64, 6.0] {
        let v = ((low / 1.5).ln() / 20f64.ln()) as f32;
        let ([lower, upper], deep) = notches(v).unwrap();
        assert!((lower - low).abs() < 1e-3 && deep == 1.0);
        assert!(change(v, low) < -30.0, "lower notch at harmonic {low}: {:.1} dB", change(v, low));
        let near = change(v, upper.round());
        assert!(near < -20.0, "upper notch by harmonic {upper:.1}: {near:.1} dB");
        let middle = change(v, (lower * upper).sqrt().round());
        assert!(middle > -1.0, "whole again between them: {middle:.1} dB");
        assert!(change(v, 1.0) > -2.0, "the note itself stays: {:.1} dB", change(v, 1.0));
    }
}

#[test]
fn detune_pulls_the_outer_saws_apart() {
    for v in [0.6f32, 1.0] {
        let x = noisy([0.0, 0.0, 0.0, v], A4, 4.0);
        let half = MAX_DETUNE * (v * v) as f64 / 2.0;
        let near = |c: f64| {
            let f = 440.0 * 2f64.powf(c / 1200.0);
            peak_freq(&x, f * 0.998, f * 1.002, SRD)
        };
        let apart = cents(near(half), near(-half));
        assert!((apart - 2.0 * half).abs() < 0.6, "detune {v}: {apart:.2} cents, not {:.2}", 2.0 * half);
    }
}
