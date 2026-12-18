use reel_core::{EffectKind, ModKind, Sound};
use reel_dsp::{Env, FM_RATIOS, Kind, Play, PlayMode};

/// A value of a sound that an encoder changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Param {
    Engine(usize),
    Attack,
    Decay,
    Sustain,
    Release,
    PlayMode,
    Portamento,
    BendRange,
    Volume,
    Effect(usize),
    Modulator(usize),
    /// The stored values of the modulator's SHIFT row: shape, clock, restart.
    ModShift(usize),
    /// The modulator's speed in fine steps.
    ModFine,
    /// The engine's SHIFT row, where it has one.
    EngineShift(usize),
    /// A value of drum slice `.1`: pitch, in, out, play mode, then the SHIFT row direction, pan,
    /// fade, gain; last the fine tune.
    Slice(usize, usize),
    /// A value of the sound of key `.1`: the first oscillator's four, then the SHIFT row.
    Tone(usize, usize),
}

/// How a value is stepped and shown.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Scale {
    /// 0 to 1, shown 0 to 100.
    Unit,
    /// One of these named states.
    Steps(&'static [&'static str]),
    /// Seconds on a logarithmic scale from `min` to 60.
    Time { min: f32 },
    /// Seconds 0 to `max`, 0 shown as off.
    Glide { max: f32 },
    /// Whole semitones 0 to `max`.
    Semis { max: f32 },
    /// One of this many states, named by the module.
    Count(usize),
    /// 0 to 1 in steps of this size (a tenth of it with SHIFT).
    Fine(f32),
}

const TIME_LO: f32 = 0.002;
const TIME_HI: f32 = 60.0;
/// Steps of an encoder across a whole continuous range.
pub const STEPS: f32 = 100.0;
/// A turn with SHIFT on a screen without a shifted row moves this much finer.
pub const FINE: f32 = 10.0;

const RATIOS: [&str; 10] = ["0.5", "1", "1.41", "2", "3", "3.5", "4", "5", "7", "9"];
const TOPOLOGIES: [&str; 4] = ["pair", "stack", "branch", "parallel"];
const IMPULSES: [&str; 4] = ["noise", "dark noise", "ramp", "sine"];
const MODES: [&str; 4] = ["poly", "mono", "legato", "unison"];

/// The four value names of an engine.
pub fn engine_names(kind: Kind) -> [&'static str; 4] {
    kind.param_names()
}

pub use super::modules::effect_names;

pub fn effect_label(kind: EffectKind) -> &'static str {
    match kind {
        EffectKind::Delay => "Delay",
        EffectKind::Reverb => "Reverb",
        EffectKind::LowPassDrive => "Low-pass drive",
        EffectKind::GatedSpace => "Gated space",
        EffectKind::DynamicLowPass => "Dynamic low-pass",
        EffectKind::CoilReverb => "Coil reverb",
        EffectKind::FeedbackPlate => "Feedback plate",
        EffectKind::DualFilter => "Dual filter",
        EffectKind::VoiceCodec => "Voice codec",
        EffectKind::SidebandDelay => "Sideband delay",
        EffectKind::Phaser => "Phaser",
        EffectKind::BitReducer => "Bit reducer",
    }
}

pub fn modulator_label(kind: ModKind) -> &'static str {
    match kind {
        ModKind::Value => "Value",
        ModKind::Tremolo => "Tremolo",
        ModKind::Velocity => "Velocity",
        ModKind::Follower => "Follower",
        ModKind::Randomiser => "Randomiser",
        ModKind::MidiControllers => "MIDI controllers",
    }
}

pub fn engine_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Fm => "FM",
        Kind::String => "String",
        Kind::Phase => "Phase",
        Kind::Dual => "Dual wave",
        Kind::Stack => "Wave stack",
        Kind::Shaper => "Wave shaper",
        Kind::PulsePair => "Pulse pair",
        Kind::Spectral => "Spectral wave",
        Kind::Bits => "Bit pattern",
        Kind::Layers => "Two-layer",
        Kind::Noisy => "Noisy saws",
        Kind::Sampler => "Sampler",
        Kind::Drums => "Drum sampler",
        Kind::InputProcessor => "Input processor",
        Kind::Vocoder => "Channel vocoder",
        Kind::TwoTone => "Two-tone drums",
    }
}

impl Param {
    pub fn name(self, s: &Sound) -> &'static str {
        match self {
            Param::Engine(i) => engine_names(s.engine)[i],
            Param::Attack => "attack",
            Param::Decay => "decay",
            Param::Sustain => "sustain",
            Param::Release => "release",
            Param::PlayMode => "play mode",
            Param::Portamento => "portamento",
            Param::BendRange => "bend range",
            Param::Volume => "volume",
            Param::Effect(i) => effect_names(s.effect.kind)[i],
            Param::Modulator(i) => super::modulators::names(s.modulator.kind)[i],
            Param::ModShift(i) => super::modulators::shift_name(s.modulator.kind, i.min(3)),
            Param::ModFine => "fine speed",
            Param::EngineShift(i) => s.engine.shift_names().map_or("-", |n| n[i.min(3)]),
            Param::Slice(f, _) => super::sampler::SLICE_NAMES[f.min(8)],
            Param::Tone(f, _) => super::two_tone::name(s, f),
        }
    }

    fn scale(self, s: &Sound) -> Scale {
        if let Some(names) = super::oscillators::steps(self, s) {
            return Scale::Steps(names);
        }
        if let Some(n) = super::oscillators::count(self, s) {
            return Scale::Count(n);
        }
        match self {
            Param::Engine(1) if s.engine == Kind::Fm => Scale::Steps(&RATIOS),
            Param::Engine(2) if s.engine == Kind::Fm => Scale::Steps(&TOPOLOGIES),
            Param::Engine(3) if s.engine == Kind::String => Scale::Steps(&IMPULSES),
            Param::Attack => Scale::Time { min: Env::MIN_ATTACK },
            Param::Decay => Scale::Time { min: TIME_LO },
            Param::Release => Scale::Time { min: Env::MIN_RELEASE },
            Param::PlayMode => Scale::Steps(&MODES),
            Param::Portamento => Scale::Glide { max: Play::MAX_PORTAMENTO },
            Param::BendRange => Scale::Semis { max: Play::MAX_BEND_RANGE },
            Param::Effect(_) => super::modules::count(self, s).map_or(Scale::Unit, Scale::Count),
            Param::Modulator(_) | Param::ModShift(_) | Param::ModFine => {
                super::modulators::count(self, s).map_or(Scale::Unit, Scale::Count)
            }
            Param::Engine(_) | Param::EngineShift(_) | Param::Slice(..) if s.engine.samples() => {
                match super::sampler::scale(self, s) {
                    (Some(n), _) => Scale::Count(n),
                    (None, Some(step)) => Scale::Fine(step),
                    (None, None) => Scale::Unit,
                }
            }
            _ => Scale::Unit,
        }
    }

    /// The stored value.
    pub fn get(self, s: &Sound) -> f32 {
        match self {
            Param::Engine(i) => s.params[i],
            Param::Attack => s.env.attack,
            Param::Decay => s.env.decay,
            Param::Sustain => s.env.sustain,
            Param::Release => s.env.release,
            Param::PlayMode => PlayMode::ALL.iter().position(|m| *m == s.play.mode).unwrap_or(0) as f32,
            Param::Portamento => s.play.portamento,
            Param::BendRange => s.play.bend_range,
            Param::Volume => s.play.volume,
            Param::Effect(i) => s.effect.params[i],
            Param::Modulator(i) => s.modulator.params[i],
            Param::ModShift(i) => s.modulator.shifted[i],
            Param::ModFine => s.modulator.params[0],
            Param::EngineShift(i) => s.engine_shifted[i],
            Param::Slice(f, k) => super::sampler::slice_get(s, f, k),
            Param::Tone(f, k) => *super::two_tone::value(&mut s.tones.clone(), f, k),
        }
    }

    fn put(self, s: &mut Sound, v: f32) {
        match self {
            Param::Engine(i) if s.engine == Kind::Drums => s.params[i] = super::sampler::settled(v),
            Param::Engine(i) => s.params[i] = v,
            Param::Attack => s.env.attack = v,
            Param::Decay => s.env.decay = v,
            Param::Sustain => s.env.sustain = v,
            Param::Release => s.env.release = v,
            Param::PlayMode => s.play.mode = PlayMode::ALL[(v as usize).min(3)],
            Param::Portamento => s.play.portamento = v,
            Param::BendRange => s.play.bend_range = v,
            Param::Volume => s.play.volume = v,
            Param::Effect(i) => s.effect.params[i] = v,
            Param::Modulator(i) => s.modulator.params[i] = v,
            Param::ModShift(i) => s.modulator.shifted[i] = v,
            Param::ModFine => s.modulator.params[0] = v,
            Param::EngineShift(i) => s.engine_shifted[i] = v,
            Param::Slice(f, k) => super::sampler::slice_put(s, f, k, v),
            Param::Tone(f, k) => *super::two_tone::value(&mut s.tones, f, k) = v,
        }
    }

    /// Where the value sits in its range, 0 to 1.
    pub fn position(self, s: &Sound) -> f32 {
        let v = self.get(s);
        match self.scale(s) {
            Scale::Unit | Scale::Fine(_) => v.clamp(0.0, 1.0),
            Scale::Steps(names) if self == Param::PlayMode => v / (names.len() - 1) as f32,
            Scale::Steps(names) => state(v, names.len()) as f32 / (names.len() - 1) as f32,
            Scale::Count(n) => state(v, n) as f32 / (n - 1) as f32,
            Scale::Time { .. } => ((v.max(TIME_LO) / TIME_LO).ln() / (TIME_HI / TIME_LO).ln()).clamp(0.0, 1.0),
            Scale::Glide { max } | Scale::Semis { max } => (v / max).clamp(0.0, 1.0),
        }
    }

    /// Sets the value from a position 0 to 1 (a MIDI controller's absolute value).
    pub fn set_position(self, s: &mut Sound, p: f32) {
        let p = p.clamp(0.0, 1.0);
        let v = match self.scale(s) {
            Scale::Unit | Scale::Fine(_) => p,
            Scale::Steps(names) => {
                let i = (p * (names.len() - 1) as f32).round() as usize;
                if self == Param::PlayMode { i as f32 } else { centre(i, names.len()) }
            }
            Scale::Count(n) => centre((p * (n - 1) as f32).round() as usize, n),
            Scale::Time { min } => (TIME_LO * (TIME_HI / TIME_LO).powf(p)).max(min),
            Scale::Glide { max } => p * max,
            Scale::Semis { max } => (p * max).round(),
        };
        self.put(s, v);
    }

    /// The value as shown.
    pub fn text(self, s: &Sound) -> String {
        match self {
            Param::Effect(_) => return super::modules::text(self, s),
            Param::Modulator(_) | Param::ModShift(_) | Param::ModFine => return super::modulators::text(self, s),
            _ => {}
        }
        if matches!(self, Param::Engine(_) | Param::EngineShift(_) | Param::Slice(..)) && s.engine.samples() {
            return super::sampler::text(self, s);
        }
        if let Some(t) = super::oscillators::text(self, s) {
            return t;
        }
        let v = self.get(s);
        match self.scale(s) {
            Scale::Unit => format!("{:.0}", v * 100.0),
            Scale::Steps(names) if self == Param::PlayMode => names[(v as usize).min(3)].to_string(),
            Scale::Steps(names) => names[state(v, names.len())].to_string(),
            Scale::Time { .. } => seconds(v),
            Scale::Glide { .. } if v <= 0.0 => "off".into(),
            Scale::Glide { .. } => seconds(v),
            Scale::Semis { .. } => format!("{v:.0} st"),
            Scale::Count(_) | Scale::Fine(_) => String::new(),
        }
    }

    /// Whether the value has named states, one per step.
    pub fn stepped(self, s: &Sound) -> bool {
        matches!(self.scale(s), Scale::Steps(_) | Scale::Semis { .. } | Scale::Count(_))
    }

    /// Turns by `steps`; `fine` moves continuous values ten times finer. Returns false when the
    /// value is already at the end it was turned toward.
    pub fn turn(self, s: &mut Sound, steps: i32, fine: bool) -> bool {
        let before = self.get(s);
        let fine = fine || self == Param::ModFine;
        let unit = if fine { 1.0 / (STEPS * FINE) } else { 1.0 / STEPS };
        let v = match self.scale(s) {
            Scale::Unit => (before + steps as f32 * unit).clamp(0.0, 1.0),
            Scale::Fine(step) => {
                let step = if fine { step / FINE } else { step };
                (before + steps as f32 * step).clamp(0.0, 1.0)
            }
            Scale::Steps(names) => {
                let n = names.len();
                let now = if self == Param::PlayMode { before as usize } else { state(before, n) };
                let i = (now as i64 + steps as i64).clamp(0, n as i64 - 1) as usize;
                if i == now {
                    return false;
                }
                if self == Param::PlayMode { i as f32 } else { centre(i, n) }
            }
            Scale::Count(n) => {
                let now = state(before, n);
                let i = (now as i64 + steps as i64).clamp(0, n as i64 - 1) as usize;
                if i == now {
                    return false;
                }
                centre(i, n)
            }
            Scale::Semis { max } => (before + steps as f32).round().clamp(0.0, max),
            Scale::Time { min } => {
                let p = self.position(s) + steps as f32 * unit;
                (TIME_LO * (TIME_HI / TIME_LO).powf(p.clamp(0.0, 1.0))).clamp(min, TIME_HI)
            }
            Scale::Glide { max } => (before + steps as f32 * unit * max).clamp(0.0, max),
        };
        if v == before {
            return false;
        }
        self.put(s, v);
        true
    }
}

pub(super) fn state(v: f32, n: usize) -> usize {
    ((v.clamp(0.0, 1.0) * (n as f32 - 0.001)) as usize).min(n - 1)
}

pub(super) fn centre(i: usize, n: usize) -> f32 {
    (i as f32 + 0.5) / n as f32
}

pub(super) fn seconds(v: f32) -> String {
    if v < 1.0 { format!("{:.0} ms", v * 1000.0) } else { format!("{v:.2} s") }
}

/// The ratio an FM frequency value stands for, for pictures.
pub fn fm_ratio(v: f32) -> f64 {
    FM_RATIOS[state(v, FM_RATIOS.len())]
}
