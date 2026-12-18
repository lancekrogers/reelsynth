//! The effect and modulator values as the encoders name, step and show them.

use super::params::{Param, engine_names};
use reel_core::modulation::{
    TREMOLO_FADE, TREMOLO_PITCH, TREMOLO_SHAPES, Target, VALUE_SHAPES, bipolar, destination, options, state,
};
use reel_core::{EffectKind, ModKind, Sound};
use reel_dsp::fx::{
    DIVISIONS, coil_delay, coil_seconds, coil_tone_hz, cutoff_hz, delay_seconds, gate_hold, hit_octaves, hit_power_db,
    hit_response_db, reverb_seconds,
};
use reel_dsp::lfo::{SYNC_BEATS, free_hz, sync_index};

pub const CLOCKS: [&str; 2] = ["free", "tempo"];
pub const RESTARTS: [&str; 2] = ["each note", "free"];

pub fn effect_names(kind: EffectKind) -> [&'static str; 4] {
    match kind {
        EffectKind::Delay => ["time", "speed", "feedback", "level"],
        EffectKind::Reverb => ["tone", "size", "damping", "mix"],
        EffectKind::LowPassDrive => ["cutoff", "drive", "resonance", "output"],
        EffectKind::GatedSpace => ["distance", "gate", "color", "mix"],
        EffectKind::DynamicLowPass => ["frequency", "punch", "rounds", "power"],
        EffectKind::CoilReverb => ["tone", "turns", "damping", "mix"],
    }
}

pub fn modulator_names(kind: ModKind) -> [&'static str; 4] {
    match kind {
        ModKind::Value => ["speed", "amount", "target", "value"],
        ModKind::Tremolo => ["speed", "pitch", "volume", "envelope"],
        ModKind::Velocity => ["amount", "volume", "target", "value"],
    }
}

/// The SHIFT row of a modulator, where it has one; the fourth encoder is unused there.
pub fn modulator_shift_names(kind: ModKind) -> Option<[&'static str; 3]> {
    match kind {
        ModKind::Value | ModKind::Tremolo => Some(["shape", "clock", "restart"]),
        ModKind::Velocity => None,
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
        Param::Modulator(0) if s.modulator.kind != ModKind::Velocity && options(&s.modulator).tempo => {
            Some(SYNC_BEATS.len())
        }
        Param::Modulator(2) if s.modulator.kind != ModKind::Tremolo => Some(3),
        Param::Modulator(3) if s.modulator.kind != ModKind::Tremolo => Some(4),
        Param::ModShift(0) if s.modulator.kind == ModKind::Tremolo => Some(TREMOLO_SHAPES.len()),
        Param::ModShift(0) => Some(VALUE_SHAPES.len()),
        Param::ModShift(_) => Some(2),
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

fn lfo_rate(v: f64) -> String {
    if v < 10.0 { format!("{v:.2} Hz") } else { format!("{v:.1} Hz") }
}

fn secs(v: f32) -> String {
    if v < 1.0 { format!("{:.0} ms", v * 1000.0) } else { format!("{v:.2} s") }
}

fn signed(v: f32) -> String {
    format!("{:+.0} %", v * 100.0)
}

/// The name of the value a value or velocity modulator moves, as "attack" or "FM amount".
pub fn destination_name(s: &Sound) -> String {
    let (target, i) = destination(&s.modulator);
    match target {
        Target::Engine => format!("{} {}", super::params::engine_label(s.engine), engine_names(s.engine)[i]),
        Target::Envelope => ["attack", "decay", "sustain", "release"][i].to_string(),
        Target::Effect => effect_names(s.effect.kind)[i].to_string(),
    }
}

/// A module value as shown.
pub fn text(p: Param, s: &Sound) -> String {
    let e = s.effect.params;
    let m = s.modulator.params;
    match (p, s.effect.kind, s.modulator.kind) {
        (Param::Effect(0), EffectKind::Delay, _) => match delay_seconds(e[0], delay_synced(s).then_some(120.0)) {
            (_, Some(i)) => DIVISIONS[i].1.to_string(),
            (t, None) => secs(t),
        },
        (Param::Effect(1), EffectKind::Delay, _) if e[1] <= 0.005 => "still".into(),
        (Param::Effect(1), EffectKind::Delay, _) => lfo_rate(reel_dsp::fx::log_scale(e[1], 0.1, 8.0) as f64),
        (Param::Effect(2), EffectKind::Delay, _) => format!("{:.0} %", e[2] * 95.0),
        (Param::Effect(0), EffectKind::Reverb, _) => hz(reel_dsp::fx::log_scale(e[0], 1_200.0, 18_000.0) as f64),
        (Param::Effect(1), EffectKind::Reverb, _) => format!("{} tail", secs(reverb_seconds(e[1]))),
        (Param::Effect(0), EffectKind::LowPassDrive, _) => hz(cutoff_hz(e[0], 44_100.0) as f64),
        (Param::Effect(1), EffectKind::LowPassDrive, _) => format!("+{:.0} dB", e[1] * 30.0),
        (Param::Effect(0), EffectKind::GatedSpace, _) => secs(reverb_seconds(e[0])),
        (Param::Effect(1), EffectKind::GatedSpace, _) => match gate_hold(e[1]) {
            Some(h) => secs(h),
            None => "open".into(),
        },
        (Param::Effect(2), EffectKind::GatedSpace, _) => match e[2] {
            c if c < 0.48 => format!("dark {:.0}", (0.5 - c) * 200.0),
            c if c > 0.52 => format!("bright {:.0}", (c - 0.5) * 200.0),
            _ => "even".into(),
        },
        (Param::Effect(0), EffectKind::DynamicLowPass, _) => hz(cutoff_hz(e[0], 44_100.0) as f64),
        (Param::Effect(1), EffectKind::DynamicLowPass, _) => format!("+{:.1} oct", hit_octaves(e[1])),
        (Param::Effect(2), EffectKind::DynamicLowPass, _) => {
            format!("{:+} dB", hit_response_db(1.0, e[2]).round() as i32)
        }
        (Param::Effect(3), EffectKind::DynamicLowPass, _) => format!("+{:.0} dB", hit_power_db(e[3])),
        (Param::Effect(0), EffectKind::CoilReverb, _) => hz(coil_tone_hz(e[0]) as f64),
        (Param::Effect(1), EffectKind::CoilReverb, _) => {
            format!(
                "{:.0} ms chirp",
                1000.0 * (coil_delay(e[1], 500.0, 44_100.0) - coil_delay(e[1], 4_000.0, 44_100.0))
            )
        }
        (Param::Effect(2), EffectKind::CoilReverb, _) => secs(coil_seconds(e[2])),
        (Param::Effect(_), _, _) => format!("{:.0} %", p.get(s) * 100.0),
        (Param::Modulator(0), _, ModKind::Value | ModKind::Tremolo) if options(&s.modulator).tempo => {
            SYNC_BEATS[sync_index(m[0])].1.to_string()
        }
        (Param::Modulator(0), _, ModKind::Value | ModKind::Tremolo) => lfo_rate(free_hz(m[0])),
        (Param::Modulator(1), _, ModKind::Tremolo) => {
            format!("{:+.1} st", bipolar(m[1]) as f64 * TREMOLO_PITCH)
        }
        (Param::Modulator(2), _, ModKind::Tremolo) => signed(bipolar(m[2])),
        (Param::Modulator(3), _, ModKind::Tremolo) if m[3] <= 0.0 => "at once".into(),
        (Param::Modulator(3), _, ModKind::Tremolo) => format!("fade {}", secs(m[3] * TREMOLO_FADE as f32)),
        (Param::Modulator(0), _, ModKind::Velocity) => signed(bipolar(m[0])),
        (Param::Modulator(1), _, ModKind::Velocity) => format!("{:.0} %", m[1] * 100.0),
        (Param::Modulator(1), _, ModKind::Value) => signed(bipolar(m[1])),
        (Param::Modulator(2), _, _) => Target::ALL[state(m[2], 3)].name().to_string(),
        (Param::Modulator(_), _, _) => destination_name(s),
        (Param::ModShift(0), _, _) => options(&s.modulator).shape.name().to_string(),
        (Param::ModShift(1), _, _) => CLOCKS[state(s.modulator.shifted[1], 2)].to_string(),
        (Param::ModShift(_), _, _) => RESTARTS[state(s.modulator.shifted[2], 2)].to_string(),
        _ => format!("{:.0}", p.get(s) * 100.0),
    }
}

/// What a module value does, for help.
pub fn describe(p: Param, s: &Sound) -> &'static str {
    match (p, s.effect.kind, s.modulator.kind) {
        (Param::Effect(0), EffectKind::Delay, _) => "time between echoes; tap the encoder to follow the tempo",
        (Param::Effect(1), EffectKind::Delay, _) => "how fast the echo time wobbles, like worn tape",
        (Param::Effect(2), EffectKind::Delay, _) => "how many echoes: each one this much of the last",
        (Param::Effect(3), EffectKind::Delay, _) => "how loud the echoes are",
        (Param::Effect(0), EffectKind::Reverb, _) => "bright or dark room",
        (Param::Effect(1), EffectKind::Reverb, _) => "room size: how long the tail rings",
        (Param::Effect(2), EffectKind::Reverb, _) => "how fast the high end of the tail dies",
        (Param::Effect(_), EffectKind::Reverb, _) => "dry sound against the room",
        (Param::Effect(0), EffectKind::LowPassDrive, _) => "where the filter starts cutting the highs",
        (Param::Effect(1), EffectKind::LowPassDrive, _) => "pushes the sound into soft clipping",
        (Param::Effect(2), EffectKind::LowPassDrive, _) => "a peak at the cutoff: a vocal ring",
        (Param::Effect(_), EffectKind::LowPassDrive, _) => "level after the filter",
        (Param::Effect(0), EffectKind::GatedSpace, _) => "how far away you hear it from: later and longer",
        (Param::Effect(1), EffectKind::GatedSpace, _) => {
            "cuts the space off soon after the sound stops; zero leaves it open"
        }
        (Param::Effect(2), EffectKind::GatedSpace, _) => "dark or bright space",
        (Param::Effect(_), EffectKind::GatedSpace, _) => "dry sound against the space",
        (Param::Effect(0), EffectKind::DynamicLowPass, _) => "where the filter rests: lower is darker",
        (Param::Effect(1), EffectKind::DynamicLowPass, _) => {
            "how far each hit throws the filter open before it falls back"
        }
        (Param::Effect(2), EffectKind::DynamicLowPass, _) => "the corner: a ringing peak at zero, rounded off at full",
        (Param::Effect(3), EffectKind::DynamicLowPass, _) => "drives the sound into the filter: thicker and grittier",
        (Param::Effect(0), EffectKind::CoilReverb, _) => "dark or bright coil",
        (Param::Effect(1), EffectKind::CoilReverb, _) => "a longer coil: later returns, a longer falling chirp",
        (Param::Effect(2), EffectKind::CoilReverb, _) => "how fast the coil stops ringing",
        (Param::Effect(_), EffectKind::CoilReverb, _) => "dry sound against the coil",
        (Param::Modulator(0), _, ModKind::Velocity) => "how far a hard key moves the target value",
        (Param::Modulator(0), _, _) => "how fast it moves; SHIFT row: shape, clock, restart",
        (Param::Modulator(1), _, ModKind::Value) => "how far it moves the value; below 0 it moves the other way",
        (Param::Modulator(1), _, ModKind::Tremolo) => "how far the pitch swings (vibrato)",
        (Param::Modulator(1), _, _) => "how much a soft key is quieter than a hard one",
        (Param::Modulator(2), _, ModKind::Tremolo) => "how far the level swings",
        (Param::Modulator(3), _, ModKind::Tremolo) => "how long the swing takes to grow after a note starts",
        (Param::Modulator(2), _, _) => "which part of the sound it moves: engine, envelope or effect",
        (Param::Modulator(_), _, _) => "which value of that part it moves",
        (Param::ModShift(0), _, _) => "the wave it moves in",
        (Param::ModShift(1), _, _) => "free in Hz, or in beats of the tempo",
        (Param::ModShift(_), _, _) => "start the wave again at each note, or let it run",
        _ => "",
    }
}
