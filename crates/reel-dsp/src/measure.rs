//! Measurements shared by tests and the demos tool.

use crate::analysis::{error_db, filter_decimate, lowpass_fir};
use crate::layers::second_value;
use crate::{Env, Event, Kind, Params, SR, Values, render_with, seconds};

const REFERENCE_FACTOR: usize = 16;
/// The reference keeps content up to just below the output Nyquist, so the 20 kHz
/// comparison band is not shaped by the reference's own filter.
const REFERENCE_CUTOFF_HZ: f64 = 22_000.0;

/// Aliasing of one held note at the given oversampling, in dB relative to the signal from
/// 0.2 to 0.9 s. The reference is rendered at 16 times the rate and decimated with a long
/// FIR cutting at 22 kHz; both are low-passed at 20 kHz with a 127-tap FIR before the
/// difference is taken.
/// About -100 dB is the method's own floor.
pub fn aliasing_db(kind: Kind, params: impl Into<Values>, env: Env, note: u8, oversample: usize) -> f64 {
    aliasing_in_band_db(kind, params, env, note, oversample, 20_000.0, 127)
}

/// As [`aliasing_db`], with the final low-pass at `band_hz` and `taps` long.
pub fn aliasing_in_band_db(
    kind: Kind,
    params: impl Into<Values>,
    env: Env,
    note: u8,
    oversample: usize,
    band_hz: f64,
    taps: usize,
) -> f64 {
    let params = params.into();
    let ev = [Event::on(0, note, 1.0)];
    let direct = render_with(kind, params, env, &ev, seconds(1.0, SR), SR, oversample);
    let high = REFERENCE_FACTOR as f32 * SR;
    let over = render_with(kind, params, env, &ev, seconds(1.0, high), high, 1);
    let rate = REFERENCE_FACTOR as f64 * SR as f64;
    let reference = filter_decimate(&over, &lowpass_fir(REFERENCE_CUTOFF_HZ / rate, 4095), REFERENCE_FACTOR);
    let h = lowpass_fir(band_hz / SR as f64, taps);
    let a = filter_decimate(&direct, &h, 1);
    let b = filter_decimate(&reference, &h, 1);
    let (from, to) = (seconds(0.2, SR), seconds(0.9, SR));
    error_db(&a[from..to], &b[from..to])
}

/// The demo settings, by engine.
pub struct Setting {
    pub label: &'static str,
    pub params: Params,
    pub shifted: Params,
    pub env: Env,
}

impl Setting {
    pub fn values(&self) -> Values {
        Values { params: self.params, shifted: Some(self.shifted) }
    }
}

pub fn demo_settings(kind: Kind) -> Vec<Setting> {
    let e = |attack, decay, sustain, release| Env { attack, decay, sustain, release };
    let s = |label, params, env| Setting { label, params, shifted: kind.starting_shifted(), env };
    let two = |label, params, (cents, wave, envelope, cutoff): (f64, f32, f32, f32), env| Setting {
        label,
        params,
        shifted: [second_value(cents), wave, envelope, cutoff],
        env,
    };
    match kind {
        Kind::Fm => vec![
            s("soft_sine", [0.25, 0.15, 0.0, 0.0], e(0.005, 0.8, 0.5, 0.4)),
            s("bell_pair", [0.6, 0.25, 0.0, 0.3], e(0.002, 1.5, 0.0, 1.0)),
            s("brass_stack", [0.55, 0.15, 0.3, 0.2], e(0.04, 0.4, 0.7, 0.2)),
            s("metal_branch", [0.9, 0.55, 0.6, 0.6], e(0.002, 0.6, 0.2, 0.5)),
        ],
        Kind::String => vec![
            s("bright_pluck", [0.8, 0.0, 0.0, 0.0], e(0.001, 0.1, 1.0, 0.3)),
            s("dull_nylon", [0.25, 0.1, 0.0, 0.3], e(0.001, 0.1, 1.0, 0.3)),
            s("double_detuned", [0.7, 0.2, 0.6, 0.0], e(0.001, 0.1, 1.0, 0.4)),
            s("bowed_sine", [0.9, 0.9, 0.2, 0.9], e(0.08, 0.1, 1.0, 0.5)),
        ],
        Kind::Phase => vec![
            s("soft", [0.0, 0.2, 0.0, 0.0], e(0.01, 0.4, 0.6, 0.3)),
            s("saw_bright", [0.0, 0.85, 0.0, 0.0], e(0.005, 0.4, 0.7, 0.3)),
            s("square_closing", [1.0, 0.9, 0.8, 0.0], e(0.005, 0.6, 0.6, 0.3)),
            s("resonant", [0.3, 0.7, 0.5, 0.8], e(0.005, 0.5, 0.5, 0.3)),
        ],
        Kind::Dual => vec![
            s("centred_bass", [0.8, 0.0, 0.3, 0.4], e(0.002, 0.3, 0.6, 0.15)),
            s("wide_pad", [0.2, 0.6, 0.65, 0.1], e(0.3, 0.8, 0.8, 1.2)),
            s("spread_saw", [0.67, 0.85, 0.75, 0.2], e(0.01, 0.5, 0.7, 0.4)),
            s("ringing_square", [1.0, 0.25, 0.45, 0.8], e(0.005, 0.5, 0.5, 0.3)),
        ],
        Kind::Stack => vec![
            s("one_saw", [0.0, 0.0, 0.0, 0.0], e(0.005, 0.4, 0.7, 0.2)),
            s("rising_pad", [0.9, 0.7, 0.5, 0.5], e(0.1, 0.8, 0.8, 1.2)),
            s("wide_lead", [0.9, 0.0, 0.75, 0.6], e(0.01, 0.5, 0.7, 0.3)),
            s("thick_bass", [0.4, 0.0, 0.4, 0.2], e(0.002, 0.3, 0.6, 0.15)),
        ],
        Kind::Shaper => vec![
            s("near_sine", [0.1, 0.5, 0.0, 0.0], e(0.005, 0.5, 0.6, 0.3)),
            s("folded_lead", [0.55, 0.5, 0.25, 0.0], e(0.005, 0.4, 0.7, 0.25)),
            s("ring_bell", [0.15, 0.7, 0.7, 0.0], e(0.002, 1.5, 0.0, 1.0)),
            s("crushed_bass", [0.4, 0.3, 0.1, 0.75], e(0.002, 0.3, 0.6, 0.15)),
        ],
        Kind::PulsePair => vec![
            s("one_square", [0.85, 0.0, 0.0, 0.0], e(0.005, 0.4, 0.7, 0.2)),
            s("swept_pad", [0.6, 0.7, 0.0, 0.8], e(0.3, 0.8, 0.8, 1.2)),
            s("fifth_lead", [0.75, 0.8, 0.3, 0.3], e(0.005, 0.4, 0.7, 0.25)),
            s("octave_bass", [0.5, 0.6, 0.5, 0.2], e(0.002, 0.3, 0.6, 0.15)),
        ],
        Kind::Spectral => vec![
            s("coarse_saw", [0.1, 1.0, 0.0, 0.0], e(0.002, 0.3, 0.7, 0.15)),
            s("organ_chorus", [0.65, 0.8, 0.0, 0.6], e(0.02, 0.2, 1.0, 0.15)),
            s("vowel_pad", [0.97, 0.7, 0.3, 0.4], e(0.2, 0.8, 0.8, 1.0)),
            s("eight_step_square", [0.28, 1.0, 0.0, 0.0], e(0.002, 0.4, 0.5, 0.15)),
        ],
        Kind::Bits => vec![
            s("bright_row", [0.8, 0.0, 0.5, 0.0], e(0.002, 0.4, 0.7, 0.2)),
            s("dark_row", [0.4, 0.4, 0.7, 0.05], e(0.02, 0.6, 0.6, 0.4)),
            s("short_row_lead", [0.7, 0.7, 0.2, 0.15], e(0.005, 0.4, 0.7, 0.25)),
            s("dust", [0.6, 0.9, 0.9, 0.8], e(0.05, 0.8, 0.6, 1.0)),
        ],
        Kind::Layers => vec![
            s("plain_saw", [0.0, 0.5, 0.5, 0.0], e(0.005, 0.4, 0.7, 0.2)),
            two("pluck_into_pad", [0.55, 0.9, 0.2, 0.0], (8.0, 0.5, 0.8, 0.55), e(0.003, 0.4, 0.9, 0.8)),
            two("clang_fading", [0.1, 0.1, 0.4, 0.7], (700.0, 0.1, 0.3, 0.9), e(0.002, 1.2, 0.5, 0.8)),
            two("octave_bass", [0.45, 0.5, 0.4, 0.15], (-1200.0, 0.7, 0.5, 0.35), e(0.002, 0.4, 0.7, 0.15)),
        ],
        Kind::Noisy => vec![
            s("clean_saw", [0.0, 0.0, 0.0, 0.0], e(0.005, 0.4, 0.7, 0.2)),
            s("half_pitch_growl", [0.85, 0.05, 0.0, 0.35], e(0.005, 0.4, 0.7, 0.25)),
            s("hollow_drift", [0.15, 0.1, 0.35, 0.5], e(0.1, 0.8, 0.8, 1.0)),
            s("bad_earth", [0.5, 0.65, 0.55, 0.6], e(0.02, 0.6, 0.7, 0.8)),
        ],
        Kind::Sampler | Kind::Drums | Kind::InputProcessor | Kind::Vocoder | Kind::TwoTone => Vec::new(),
    }
}
