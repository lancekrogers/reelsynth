use reel_dsp::analysis::{cents, db, peak_freq, rms, tone};
use reel_dsp::dual::MAX_SPREAD_CENTS;
use reel_dsp::{Env, Kind, Params, SR, Synth};

const SRD: f64 = SR as f64;
const SAW: f32 = 2.0 / 3.0;
const SINE: f32 = 0.0;

/// Cutoff value for `hz`.
fn cutoff(hz: f32) -> f32 {
    (hz / 40.0).ln() / (18_000.0f32 / 40.0).ln()
}

/// One note held: the middle and side of the stereo field, after a quarter second.
fn play(p: Params, note: u8, secs: f32) -> (Vec<f32>, Vec<f32>) {
    let env = Env { attack: 0.0, decay: 0.1, sustain: 1.0, release: 0.1 };
    let mut s = Synth::new(Kind::Dual, p, env, SR);
    s.note_on(note, 1.0);
    let n = (secs * SR) as usize;
    let (mut mid, mut side) = (vec![0.0; n], vec![0.0; n]);
    s.render_stereo(&mut mid, &mut side);
    let skip = (0.25 * SR) as usize;
    (mid.split_off(skip), side.split_off(skip))
}

#[test]
fn a4_plays_within_a_cent_of_440_hz() {
    let (mid, side) = play([SAW, 0.0, 1.0, 0.0], 69, 1.25);
    let f = peak_freq(&mid, 438.0, 442.0, SRD);
    assert!(cents(f, 440.0).abs() < 1.0, "{f:.3} Hz");
    assert!(side.iter().all(|x| *x == 0.0), "no modulation: nothing to the sides");
}

#[test]
fn the_cutoff_cuts_twelve_db_an_octave_above_it_and_leaves_the_notes_below() {
    let open = play([SAW, 0.0, 1.0, 0.0], 57, 1.25).0;
    let shut = play([SAW, 0.0, cutoff(1_000.0), 0.0], 57, 1.25).0;
    let fall = |hz: f64| db(tone(&shut, hz, SRD) / tone(&open, hz, SRD));
    assert!(fall(220.0).abs() < 1.0, "the fundamental, below the cutoff: {:.2} dB", fall(220.0));
    assert!(fall(3_960.0) < -20.0, "the 18th harmonic, two octaves up: {:.1} dB", fall(3_960.0));
    let slope = fall(3_960.0) - fall(1_980.0);
    assert!((-15.0..-8.0).contains(&slope), "an octave further down by {slope:.1} dB");
}

#[test]
fn resonance_lifts_the_harmonic_at_the_cutoff() {
    let at = 1_980.0;
    let lift = |res: f32| {
        let x = play([SAW, 0.0, cutoff(at as f32), res], 57, 1.25).0;
        db(tone(&x, at, SRD) / tone(&x, 220.0, SRD))
    };
    let (flat, ringing) = (lift(0.0), lift(1.0));
    assert!(ringing - flat > 20.0, "the 9th harmonic against the fundamental: {flat:.1} then {ringing:.1} dB");
}

#[test]
fn modulation_spreads_the_two_waves_in_pitch_and_across_the_field() {
    let width = |m: f32| {
        let (mid, side) = play([SINE, m, 1.0, 0.0], 69, 2.25);
        rms(&side) / rms(&mid)
    };
    let (a, b, c) = (width(0.0), width(0.5), width(1.0));
    assert!(a == 0.0 && b > 0.1 && c > 1.5 * b, "side against middle: {a:.3}, {b:.3}, {c:.3}");
    let (mid, side) = play([SINE, 1.0, 1.0, 0.0], 69, 4.25);
    let left: Vec<f32> = mid.iter().zip(&side).map(|(m, s)| m + s).collect();
    let right: Vec<f32> = mid.iter().zip(&side).map(|(m, s)| m - s).collect();
    let (l, r) = (peak_freq(&left, 430.0, 450.0, SRD), peak_freq(&right, 430.0, 450.0, SRD));
    let spread = cents(r, l);
    assert!((spread - MAX_SPREAD_CENTS).abs() < 0.5, "full modulation: one wave each side, {spread:.2} cents apart");
    assert!((cents(l, 440.0) + cents(r, 440.0)).abs() < 0.5, "centred on the note: {l:.3} and {r:.3} Hz");
}
