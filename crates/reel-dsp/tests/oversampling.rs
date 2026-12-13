use reel_dsp::analysis::*;
use reel_dsp::measure::{aliasing_db, aliasing_in_band_db, demo_settings};
use reel_dsp::*;

const SRD: f64 = SR as f64;
const A3: u8 = 57;
const C7: u8 = 96;
const HOLD: Env = Env { attack: 0.005, decay: 0.2, sustain: 1.0, release: 0.2 };

fn setting(kind: Kind, label: &str) -> (Params, Env) {
    let s = demo_settings(kind).into_iter().find(|s| s.label == label).expect("setting");
    (s.params, s.env)
}

#[test]
fn bright_settings_alias_far_less_at_c7_with_oversampling() {
    let bounds = [
        (Kind::Fm, "brass_stack", -90.0),
        (Kind::Fm, "metal_branch", -90.0),
        (Kind::Phase, "saw_bright", -70.0),
        (Kind::Phase, "square_closing", -85.0),
        (Kind::Phase, "resonant", -70.0),
    ];
    for (kind, label, bound) in bounds {
        let (p, env) = setting(kind, label);
        let db = aliasing_db(kind, p, env, C7, 4);
        assert!(db < bound, "{label} at C7: {db:.1} dB, bound {bound} dB");
    }
}

#[test]
fn metal_branch_improves_by_at_least_twenty_db_and_is_clean_below_18_khz() {
    let (p, env) = setting(Kind::Fm, "metal_branch");
    let naive = aliasing_db(Kind::Fm, p, env, C7, 1);
    let over = aliasing_db(Kind::Fm, p, env, C7, 4);
    assert!(over < naive - 20.0, "1x {naive:.1} dB, 4x {over:.1} dB");
    let band = aliasing_in_band_db(Kind::Fm, p, env, C7, 4, 18_000.0, 511);
    let naive_band = aliasing_in_band_db(Kind::Fm, p, env, C7, 1, 18_000.0, 511);
    assert!(band < -90.0, "4x below 18 kHz: {band:.1} dB");
    assert!(naive_band > -30.0, "1x below 18 kHz should show the fold: {naive_band:.1} dB");
}

#[test]
fn oversampling_keeps_the_demo_sounds_in_the_middle_of_the_keyboard() {
    let h = lowpass_fir(20_000.0 / SRD, 127);
    for kind in [Kind::Fm, Kind::Phase] {
        for s in demo_settings(kind) {
            let ev = [Event::on(0, A3, 0.8)];
            let one = render_with(kind, s.params, s.env, &ev, seconds(1.0, SR), SR, 1);
            let four = render_with(kind, s.params, s.env, &ev, seconds(1.0, SR), SR, 4);
            let (a, b) = (filter_decimate(&four, &h, 1), filter_decimate(&one, &h, 1));
            let e = error_db(&a[2000..42_000], &b[2000..42_000]);
            assert!(e < -60.0, "{} {}: 4x differs from 1x by {e:.1} dB at A3", kind.name(), s.label);
        }
    }
}

#[test]
fn feedback_topologies_match_the_high_rate_reference_at_a3() {
    let cases = [
        ("stack", [0.7, 0.15, 0.3, 0.0]),
        ("bright stack", [0.9, 0.15, 0.3, 0.0]),
        ("parallel", [0.8, 0.25, 0.9, 0.2]),
    ];
    for (label, p) in cases {
        let db = aliasing_db(Kind::Fm, p, HOLD, A3, 4);
        assert!(db < -90.0, "{label}: 4x differs from the 16x reference by {db:.1} dB");
    }
}

#[test]
fn decimator_is_flat_to_18_khz_and_rejects_the_fold_band() {
    let factor = 4;
    let rate = SRD * factor as f64;
    let level = |freq: f64| {
        let mut d = Decimator::new(factor);
        let n = 44_100;
        let input: Vec<f32> =
            (0..n * factor).map(|i| (std::f64::consts::TAU * freq * i as f64 / rate).sin() as f32).collect();
        let mut out = vec![0.0; n];
        d.process(&input, &mut out);
        let folded = freq % SRD;
        tone(&out[4000..40_000], folded.min(SRD - folded), SRD)
    };
    for f in [1000.0, 5000.0, 10_000.0, 15_000.0, 18_000.0] {
        let g = db(level(f));
        assert!(g.abs() < 0.1, "{f} Hz passes at {g:.3} dB");
    }
    for f in [24_100.0, 30_000.0, 60_000.0] {
        let g = db(level(f));
        assert!(g < -85.0, "{f} Hz leaks at {g:.1} dB");
    }
}

#[test]
fn decimator_delay_is_whole_output_samples_and_offline_renders_start_on_time() {
    let d = Decimator::new(4);
    assert_eq!((d.taps().len() - 1) / 2 % 4, 0);
    assert!(d.latency() > 0 && d.latency() < 64);
    let (p, env) = setting(Kind::Phase, "soft");
    let at = 1000;
    let x = render(Kind::Phase, p, env, &[Event::on(at, 69, 1.0)], 3000, SR);
    assert!(peak(&x[..at - 64]) < 1e-6, "sound before its event");
    assert!(peak(&x[at..at + 200]) > 0.01, "no sound right after its event");
}

#[test]
fn string_stays_at_the_base_rate() {
    assert_eq!(Kind::String.default_oversample(), 1);
    assert_eq!(Synth::new(Kind::String, [0.5; 4], setting(Kind::String, "bright_pluck").1, SR).latency(), 0);
    assert_eq!(Kind::Fm.default_oversample(), 4);
    assert_eq!(Kind::Phase.default_oversample(), 4);
}
