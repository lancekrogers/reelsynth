//! The effect values as the encoders name, step and show them.

use super::params::Param;
use reel_core::{EffectKind, Sound};
use reel_dsp::fx::{
    DIVISIONS, MAX_BITS, REDUCER_MODELS, baud_rate, codec_band, coil_delay, coil_seconds, coil_tone_hz, cutoff_hz,
    delay_seconds, dual_high_hz, dual_low_hz, dual_octaves, gate_hold, hit_octaves, hit_power_db, hit_response_db,
    phaser_hz, phaser_octaves, phaser_speed, plate_feedback, plate_seconds, reducer_bits, reducer_hz, reducer_model,
    reverb_seconds, shift_hz, sideband_balance, sideband_feedback,
};

pub fn effect_names(kind: EffectKind) -> [&'static str; 4] {
    match kind {
        EffectKind::Delay => ["time", "speed", "feedback", "level"],
        EffectKind::Reverb => ["tone", "size", "damping", "mix"],
        EffectKind::LowPassDrive => ["cutoff", "drive", "resonance", "output"],
        EffectKind::GatedSpace => ["distance", "gate", "color", "mix"],
        EffectKind::DynamicLowPass => ["frequency", "punch", "rounds", "power"],
        EffectKind::CoilReverb => ["tone", "turns", "damping", "mix"],
        EffectKind::FeedbackPlate => ["x size", "y size", "z feedback", "mix"],
        EffectKind::DualFilter => ["low", "follow", "feedback", "high"],
        EffectKind::VoiceCodec => ["tone", "codec", "baud", "telemetry"],
        EffectKind::SidebandDelay => ["frequency", "delay", "feedback", "sideband"],
        EffectKind::Phaser => ["frequency", "feedback", "speed", "depth"],
        EffectKind::BitReducer => ["rate", "bits", "model", "mix"],
    }
}

/// Whether the delay's time follows the tempo.
pub fn delay_synced(s: &Sound) -> bool {
    s.effect.shifted[0] >= 0.5
}

/// How many named states a module value has, if it is stepped.
pub fn count(p: Param, s: &Sound) -> Option<usize> {
    match p {
        Param::Effect(0) if s.effect.kind == EffectKind::Delay && delay_synced(s) => Some(DIVISIONS.len()),
        Param::Effect(1) if s.effect.kind == EffectKind::BitReducer => Some(MAX_BITS),
        Param::Effect(2) if s.effect.kind == EffectKind::BitReducer => Some(REDUCER_MODELS.len()),
        _ => None,
    }
}

fn hz(v: f64) -> String {
    match v {
        v if v >= 9_950.0 => format!("{:.0} kHz", v / 1000.0),
        v if v >= 1_000.0 => format!("{:.1} kHz", v / 1000.0),
        _ => format!("{v:.0} Hz"),
    }
}

pub(super) fn lfo_rate(v: f64) -> String {
    if v < 10.0 { format!("{v:.2} Hz") } else { format!("{v:.1} Hz") }
}

pub(super) fn secs(v: f32) -> String {
    if v < 1.0 { format!("{:.0} ms", v * 1000.0) } else { format!("{v:.2} s") }
}

pub(super) fn signed(v: f32) -> String {
    format!("{:+.0} %", v * 100.0)
}

/// A module value as shown.
pub fn text(p: Param, s: &Sound) -> String {
    let e = s.effect.params;
    match (p, s.effect.kind) {
        (Param::Effect(0), EffectKind::Delay) => match delay_seconds(e[0], delay_synced(s).then_some(120.0)) {
            (_, Some(i)) => DIVISIONS[i].1.to_string(),
            (t, None) => secs(t),
        },
        (Param::Effect(1), EffectKind::Delay) if e[1] <= 0.005 => "still".into(),
        (Param::Effect(1), EffectKind::Delay) => lfo_rate(reel_dsp::fx::log_scale(e[1], 0.1, 8.0) as f64),
        (Param::Effect(2), EffectKind::Delay) => format!("{:.0} %", e[2] * 95.0),
        (Param::Effect(0), EffectKind::Reverb) => hz(reel_dsp::fx::log_scale(e[0], 1_200.0, 18_000.0) as f64),
        (Param::Effect(1), EffectKind::Reverb) => format!("{} tail", secs(reverb_seconds(e[1]))),
        (Param::Effect(0), EffectKind::LowPassDrive) => hz(cutoff_hz(e[0], 44_100.0) as f64),
        (Param::Effect(1), EffectKind::LowPassDrive) => format!("+{:.0} dB", e[1] * 30.0),
        (Param::Effect(0), EffectKind::GatedSpace) => secs(reverb_seconds(e[0])),
        (Param::Effect(1), EffectKind::GatedSpace) => match gate_hold(e[1]) {
            Some(h) => secs(h),
            None => "open".into(),
        },
        (Param::Effect(2), EffectKind::GatedSpace) => match e[2] {
            c if c < 0.48 => format!("dark {:.0}", (0.5 - c) * 200.0),
            c if c > 0.52 => format!("bright {:.0}", (c - 0.5) * 200.0),
            _ => "even".into(),
        },
        (Param::Effect(0), EffectKind::DynamicLowPass) => hz(cutoff_hz(e[0], 44_100.0) as f64),
        (Param::Effect(1), EffectKind::DynamicLowPass) => format!("+{:.1} oct", hit_octaves(e[1])),
        (Param::Effect(2), EffectKind::DynamicLowPass) => {
            format!("{:+} dB", hit_response_db(1.0, e[2]).round() as i32)
        }
        (Param::Effect(3), EffectKind::DynamicLowPass) => format!("+{:.0} dB", hit_power_db(e[3])),
        (Param::Effect(0), EffectKind::CoilReverb) => hz(coil_tone_hz(e[0]) as f64),
        (Param::Effect(1), EffectKind::CoilReverb) => {
            format!(
                "{:.0} ms chirp",
                1000.0 * (coil_delay(e[1], 500.0, 44_100.0) - coil_delay(e[1], 4_000.0, 44_100.0))
            )
        }
        (Param::Effect(2), EffectKind::CoilReverb) => secs(coil_seconds(e[2])),
        (Param::Effect(i @ (0 | 1)), EffectKind::FeedbackPlate) => {
            let ms = 1000.0 * plate_seconds(e[i]);
            if ms < 10.0 { format!("{ms:.1} ms") } else { format!("{ms:.0} ms") }
        }
        (Param::Effect(2), EffectKind::FeedbackPlate) => format!("{:.0} %", 100.0 * plate_feedback(e[2])),
        (Param::Effect(0), EffectKind::DualFilter) => hz(dual_low_hz(e[0]) as f64),
        (Param::Effect(1), EffectKind::DualFilter) => format!("+{:.1} oct", dual_octaves(e[1])),
        (Param::Effect(3), EffectKind::DualFilter) => hz(dual_high_hz(e[3]) as f64),
        (Param::Effect(0), EffectKind::VoiceCodec) => {
            let [low, high] = codec_band(e[0]);
            hz((low * high).sqrt() as f64)
        }
        (Param::Effect(2), EffectKind::VoiceCodec) => format!("{:.0}", baud_rate(e[2])),
        (Param::Effect(0), EffectKind::SidebandDelay) => match shift_hz(e[0]) {
            v if v < 9.95 => format!("{v:.1} Hz"),
            v => hz(v as f64),
        },
        (Param::Effect(1), EffectKind::SidebandDelay) => secs(delay_seconds(e[1], None).0),
        (Param::Effect(2), EffectKind::SidebandDelay) => format!("{:.0} %", 100.0 * sideband_feedback(e[2])),
        (Param::Effect(3), EffectKind::SidebandDelay) => match sideband_balance(e[3]) {
            b if b.abs() < 0.005 => "both".into(),
            b => signed(b),
        },
        (Param::Effect(0), EffectKind::Phaser) => hz(phaser_hz(e[0]) as f64),
        (Param::Effect(2), EffectKind::Phaser) => lfo_rate(phaser_speed(e[2]) as f64),
        (Param::Effect(3), EffectKind::Phaser) => format!("{:.1} oct", phaser_octaves(e[3])),
        (Param::Effect(0), EffectKind::BitReducer) => hz(reducer_hz(e[0], 48_000.0) as f64),
        (Param::Effect(1), EffectKind::BitReducer) => reducer_bits(e[1]).to_string(),
        (Param::Effect(2), EffectKind::BitReducer) => REDUCER_MODELS[reducer_model(e[2])].into(),
        (Param::Effect(_), _) => format!("{:.0} %", p.get(s) * 100.0),
        _ => format!("{:.0}", p.get(s) * 100.0),
    }
}

/// What a module value does, for help.
pub fn describe(p: Param, s: &Sound) -> &'static str {
    match (p, s.effect.kind) {
        (Param::Effect(0), EffectKind::Delay) => "time between echoes; tap the encoder to follow the tempo",
        (Param::Effect(1), EffectKind::Delay) => "how fast the echo time wobbles, like worn tape",
        (Param::Effect(2), EffectKind::Delay) => "how many echoes: each one this much of the last",
        (Param::Effect(3), EffectKind::Delay) => "how loud the echoes are",
        (Param::Effect(0), EffectKind::Reverb) => "bright or dark room",
        (Param::Effect(1), EffectKind::Reverb) => "room size: how long the tail rings",
        (Param::Effect(2), EffectKind::Reverb) => "how fast the high end of the tail dies",
        (Param::Effect(_), EffectKind::Reverb) => "dry sound against the room",
        (Param::Effect(0), EffectKind::LowPassDrive) => "where the filter starts cutting the highs",
        (Param::Effect(1), EffectKind::LowPassDrive) => "pushes the sound into soft clipping",
        (Param::Effect(2), EffectKind::LowPassDrive) => "a peak at the cutoff: a vocal ring",
        (Param::Effect(_), EffectKind::LowPassDrive) => "level after the filter",
        (Param::Effect(0), EffectKind::GatedSpace) => "how far away you hear it from: later and longer",
        (Param::Effect(1), EffectKind::GatedSpace) => {
            "cuts the space off soon after the sound stops; zero leaves it open"
        }
        (Param::Effect(2), EffectKind::GatedSpace) => "dark or bright space",
        (Param::Effect(_), EffectKind::GatedSpace) => "dry sound against the space",
        (Param::Effect(0), EffectKind::DynamicLowPass) => "where the filter rests: lower is darker",
        (Param::Effect(1), EffectKind::DynamicLowPass) => {
            "how far each hit throws the filter open before it falls back"
        }
        (Param::Effect(2), EffectKind::DynamicLowPass) => "the corner: a ringing peak at zero, rounded off at full",
        (Param::Effect(3), EffectKind::DynamicLowPass) => "drives the sound into the filter: thicker and grittier",
        (Param::Effect(0), EffectKind::CoilReverb) => "dark or bright coil",
        (Param::Effect(1), EffectKind::CoilReverb) => "a longer coil: later returns, a longer falling chirp",
        (Param::Effect(2), EffectKind::CoilReverb) => "how fast the coil stops ringing",
        (Param::Effect(_), EffectKind::CoilReverb) => "dry sound against the coil",
        (Param::Effect(0), EffectKind::FeedbackPlate) => "how long a wave takes to cross the plate one way",
        (Param::Effect(1), EffectKind::FeedbackPlate) => "how long it takes the other way: unequal sizes sound denser",
        (Param::Effect(2), EffectKind::FeedbackPlate) => "how much each crossing feeds back: a longer ring",
        (Param::Effect(_), EffectKind::FeedbackPlate) => "dry sound against the plate",
        (Param::Effect(0), EffectKind::DualFilter) => "the lower filter: cuts what is below it, and peaks there",
        (Param::Effect(1), EffectKind::DualFilter) => "how far a loud sound lifts both filters before they fall back",
        (Param::Effect(2), EffectKind::DualFilter) => "raises both peaks and pushes the sound into clipping",
        (Param::Effect(_), EffectKind::DualFilter) => "the upper filter: cuts what is above it, and peaks there",
        (Param::Effect(0), EffectKind::VoiceCodec) => "the narrow band the line carries: muffled to thin",
        (Param::Effect(1), EffectKind::VoiceCodec) => "a worse codec: fewer levels, then lost pieces past half way",
        (Param::Effect(2), EffectKind::VoiceCodec) => "how fast the line sends: slow is rough and full of false tones",
        (Param::Effect(_), EffectKind::VoiceCodec) => "data tones leaking in while there is sound",
        (Param::Effect(0), EffectKind::SidebandDelay) => "how many Hz each repeat moves, and the next moves again",
        (Param::Effect(1), EffectKind::SidebandDelay) => "time between repeats",
        (Param::Effect(2), EffectKind::SidebandDelay) => "how many repeats: each one this much of the last",
        (Param::Effect(_), EffectKind::SidebandDelay) => "which way repeats move: down, both ways at once, or up",
        (Param::Effect(0), EffectKind::Phaser) => "where the notches sit",
        (Param::Effect(1), EffectKind::Phaser) => "sharpens the peaks between the notches: a vowel-like ring",
        (Param::Effect(2), EffectKind::Phaser) => "how fast the notches sweep",
        (Param::Effect(_), EffectKind::Phaser) => "how far they sweep; none holds them still",
        (Param::Effect(0), EffectKind::BitReducer) => "how often the sound is sampled: lower adds false tones",
        (Param::Effect(1), EffectKind::BitReducer) => "how many steps of level: fewer is grittier",
        (Param::Effect(2), EffectKind::BitReducer) => "which converter: plain, smooth, curved or wrapped",
        (Param::Effect(_), EffectKind::BitReducer) => "dry sound against the reduced one",
        _ => "",
    }
}
