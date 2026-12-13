use reel_dsp::SR;
use reel_dsp::analysis::*;
use reel_dsp::*;

const SRD: f64 = SR as f64;
const HOLD: Env = Env { attack: 0.005, decay: 0.2, sustain: 1.0, release: 0.2 };

fn one_note(kind: Kind, p: Params, env: Env, note: u8, secs: f32, off: Option<f32>) -> Vec<f32> {
    let mut ev = vec![Event::on(0, note, 1.0)];
    if let Some(o) = off {
        ev.push(Event::off(seconds(o, SR), note));
    }
    render(kind, p, env, &ev, seconds(secs, SR), SR)
}

fn seg(x: &[f32], from: f32, to: f32) -> &[f32] {
    &x[seconds(from, SR)..seconds(to, SR)]
}

#[test]
fn fm_sidebands_sit_at_carrier_plus_minus_n_times_modulator() {
    // Pair topology, ratio sqrt(2): carrier 440, modulator 622.25.
    let p = [0.6, 0.25, 0.0, 0.0];
    assert_eq!(fm_ratio(p[1]), std::f64::consts::SQRT_2);
    let x = one_note(Kind::Fm, p, HOLD, 69, 2.0, None);
    let s = seg(&x, 1.0, 2.0);
    let fc = 440.0;
    let fm = 440.0 * std::f64::consts::SQRT_2;
    let carrier = tone(s, fc, SRD);
    let expected = [fc, (fc - fm).abs(), fc + fm, (fc - 2.0 * fm).abs(), fc + 2.0 * fm];
    for f in expected {
        assert!(db(tone(s, f, SRD) / carrier) > -40.0, "missing sideband at {f:.1} Hz");
    }
    for f in [2.0 * fc, 3.0 * fc, fm, 1500.0, 2500.0] {
        assert!(db(tone(s, f, SRD) / carrier) < -60.0, "unexpected energy at {f:.1} Hz");
    }
}

#[test]
fn fm_amount_controls_sideband_level() {
    let level = |amount: f32| {
        let x = one_note(Kind::Fm, [amount, 0.25, 0.0, 0.0], HOLD, 69, 2.0, None);
        let s = seg(&x, 1.0, 2.0);
        tone(s, 440.0 + 440.0 * std::f64::consts::SQRT_2, SRD) / tone(s, 440.0, SRD).max(1e-9)
    };
    assert!(db(level(0.0)) < -80.0, "amount 0 should be a pure sine");
    let (a, b, c) = (level(0.3), level(0.5), level(0.7));
    assert!(a < b && b < c, "first sideband should grow with amount: {a} {b} {c}");
}

#[test]
fn string_pitch_tracks_note_within_three_cents() {
    for tension in [0.2, 0.8] {
        for note in [40u8, 52, 64, 76, 88] {
            let x = one_note(Kind::String, [tension, 0.1, 0.0, 0.0], HOLD, note, 0.8, None);
            let f0 = note_hz(note as f32) as f64;
            let s = seg(&x, 0.05, 0.75);
            let f = peak_freq(s, f0 * 0.97, f0 * 1.03, SRD);
            let c = cents(f, f0);
            assert!(c.abs() < 3.0, "note {note} tension {tension}: {f:.3} Hz is {c:.2} cents off");
        }
    }
}

#[test]
fn string_decays_and_tension_lengthens_it() {
    let t20 = |tension: f32| {
        let x = one_note(Kind::String, [tension, 0.05, 0.0, 0.0], HOLD, 57, 6.0, None);
        assert!(rms(seg(&x, 3.0, 3.2)) < rms(seg(&x, 0.05, 0.25)) * 0.5, "tension {tension} does not decay");
        decay_time(&x, seconds(0.05, SR), 20.0, SRD).expect("no 20 dB decay")
    };
    let (slack, tight) = (t20(0.2), t20(0.8));
    assert!(tight > slack * 1.5, "tight {tight:.2}s vs slack {slack:.2}s");
}

#[test]
fn phase_spectrum_widens_with_distortion_amount() {
    let f0 = note_hz(57.0) as f64;
    for shape in [0.0, 1.0] {
        let mut last = 0.0;
        for amount in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let x = one_note(Kind::Phase, [shape, amount, 0.0, 0.0], HOLD, 57, 1.0, None);
            let c = harmonic_centroid(seg(&x, 0.5, 1.0), f0, 40, SRD);
            assert!(c > last, "shape {shape}: centroid {c:.2} at amount {amount} not above {last:.2}");
            last = c;
        }
        assert!(last > 3.0, "full distortion should spread well past the fundamental, got {last:.2}");
    }
}

#[test]
fn phase_filter_closes_distortion_over_the_note() {
    let f0 = note_hz(57.0) as f64;
    let x = one_note(Kind::Phase, [0.0, 1.0, 1.0, 0.0], HOLD, 57, 2.0, None);
    let early = harmonic_centroid(seg(&x, 0.02, 0.12), f0, 40, SRD);
    let late = harmonic_centroid(seg(&x, 1.8, 2.0), f0, 40, SRD);
    assert!(late < early * 0.6, "early {early:.2} late {late:.2}");
}

fn corners() -> Vec<Params> {
    (0..16).map(|m| std::array::from_fn(|i| if m & (1 << i) != 0 { 1.0 } else { 0.0 })).collect()
}

#[test]
fn no_nan_and_no_clipping_at_parameter_corners() {
    let env = Env { attack: 0.0, decay: 0.3, sustain: 0.8, release: 0.1 };
    for kind in Kind::MODELLED {
        for p in corners() {
            let mut ev = Vec::new();
            for &n in &[36u8, 48, 60, 64, 67, 72, 84, 96] {
                ev.push(Event::on(0, n, 1.0));
                ev.push(Event::off(seconds(0.6, SR), n));
            }
            let x = render(kind, p, env, &ev, seconds(1.0, SR), SR);
            assert_eq!(ev.len() / 2, MAX_VOICES);
            assert!(x.iter().all(|v| v.is_finite()), "{kind:?} {p:?}: non-finite");
            let pk = peak(&x);
            assert!(pk < 1.0, "{kind:?} {p:?}: peak {pk}");
            assert!(pk > 0.01, "{kind:?} {p:?}: silent");
        }
    }
}

#[test]
fn no_click_at_note_off() {
    let env = Env { attack: 0.002, decay: 0.1, sustain: 0.9, release: 0.0 };
    for kind in Kind::MODELLED {
        let p = match kind {
            Kind::String => [0.9, 0.9, 0.0, 0.75],
            _ => [0.0, 0.0, 0.0, 0.0],
        };
        let held = one_note(kind, p, env, 81, 0.8, None);
        let steady = max_step(seg(&held, 0.3, 0.5));
        for off in [0.001f32, 0.5] {
            let x = one_note(kind, p, env, 81, 0.8, Some(off));
            let at = seconds(off, SR);
            let around = max_step(&x[at..at + 400]);
            let limit = steady.max(max_step(&held[at..at + 400])) * 1.05;
            assert!(around <= limit, "{kind:?} off at {off}s: step {around} vs held note's {limit}");
            assert!(peak(&x[at + seconds(0.06, SR)..]) < 1e-3, "{kind:?}: release did not finish");
        }
    }
}

#[test]
fn release_starts_from_current_level() {
    let env = Env { attack: 0.1, decay: 0.1, sustain: 0.5, release: 0.05 };
    let mut a = Adsr::new(env, SR);
    a.gate_on();
    for _ in 0..seconds(0.02, SR) {
        a.step();
    }
    let level = a.level;
    assert!(level > 0.1 && level < 0.3);
    a.gate_off();
    let next = a.step();
    assert!(next < level && next > level * 0.99, "{next} vs {level}");
}

#[test]
fn polyphony_caps_and_steals() {
    let mut s = Synth::new(Kind::Phase, [0.0; 4], HOLD, SR);
    for n in 0..12 {
        s.note_on(48 + n, 1.0);
    }
    assert_eq!(s.active_voices(), MAX_VOICES);
    let mut buf = vec![0.0; 512];
    s.render(&mut buf);
    assert!(buf.iter().all(|v| v.is_finite()));
}
