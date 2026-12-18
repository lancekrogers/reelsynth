use reel_dsp::sampler::{DrumSlice, SLICES};
use reel_dsp::two_tone::{Tones, first_kit};
use reel_dsp::{Env, Kind, Params, Play, Synth, Values};

pub const NAME_LIMIT: usize = 40;
/// Longest envelope stage in seconds.
pub const MAX_TIME: f32 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectKind {
    Delay,
    Reverb,
    LowPassDrive,
    GatedSpace,
    DynamicLowPass,
    CoilReverb,
    FeedbackPlate,
    DualFilter,
    VoiceCodec,
    SidebandDelay,
    Phaser,
    BitReducer,
}

impl EffectKind {
    pub const ALL: [EffectKind; 12] = [
        EffectKind::Delay,
        EffectKind::Reverb,
        EffectKind::LowPassDrive,
        EffectKind::GatedSpace,
        EffectKind::DynamicLowPass,
        EffectKind::CoilReverb,
        EffectKind::FeedbackPlate,
        EffectKind::DualFilter,
        EffectKind::VoiceCodec,
        EffectKind::SidebandDelay,
        EffectKind::Phaser,
        EffectKind::BitReducer,
    ];

    pub fn fx(self) -> reel_dsp::fx::FxKind {
        match self {
            EffectKind::Delay => reel_dsp::fx::FxKind::Delay,
            EffectKind::Reverb => reel_dsp::fx::FxKind::Reverb,
            EffectKind::LowPassDrive => reel_dsp::fx::FxKind::Drive,
            EffectKind::GatedSpace => reel_dsp::fx::FxKind::Space,
            EffectKind::DynamicLowPass => reel_dsp::fx::FxKind::DynamicLowPass,
            EffectKind::CoilReverb => reel_dsp::fx::FxKind::Coil,
            EffectKind::FeedbackPlate => reel_dsp::fx::FxKind::Plate,
            EffectKind::DualFilter => reel_dsp::fx::FxKind::DualFilter,
            EffectKind::VoiceCodec => reel_dsp::fx::FxKind::Codec,
            EffectKind::SidebandDelay => reel_dsp::fx::FxKind::SidebandDelay,
            EffectKind::Phaser => reel_dsp::fx::FxKind::Phaser,
            EffectKind::BitReducer => reel_dsp::fx::FxKind::Reducer,
        }
    }

    /// Identifier in sound files; never changes.
    pub fn id(self) -> &'static str {
        match self {
            EffectKind::Delay => "delay",
            EffectKind::Reverb => "reverb",
            EffectKind::LowPassDrive => "low-pass-drive",
            EffectKind::GatedSpace => "gated-space",
            EffectKind::DynamicLowPass => "dynamic-low-pass",
            EffectKind::CoilReverb => "coil-reverb",
            EffectKind::FeedbackPlate => "feedback-plate",
            EffectKind::DualFilter => "dual-filter",
            EffectKind::VoiceCodec => "voice-codec",
            EffectKind::SidebandDelay => "sideband-delay",
            EffectKind::Phaser => "phaser",
            EffectKind::BitReducer => "bit-reducer",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModKind {
    Value,
    Tremolo,
    Velocity,
    Follower,
    Randomiser,
    MidiControllers,
}

impl ModKind {
    pub const ALL: [ModKind; 6] = [
        ModKind::Value,
        ModKind::Tremolo,
        ModKind::Velocity,
        ModKind::Follower,
        ModKind::Randomiser,
        ModKind::MidiControllers,
    ];

    /// Identifier in sound files; never changes.
    pub fn id(self) -> &'static str {
        match self {
            ModKind::Value => "value",
            ModKind::Tremolo => "tremolo",
            ModKind::Velocity => "velocity",
            ModKind::Follower => "follower",
            ModKind::Randomiser => "randomiser",
            ModKind::MidiControllers => "midi-controllers",
        }
    }
}

/// Identifier of an engine in sound files; never changes.
pub fn engine_id(kind: Kind) -> &'static str {
    kind.name()
}

pub fn engine_from_id(s: &str) -> Option<Kind> {
    Kind::ALL.into_iter().find(|k| k.name() == s)
}

/// The effect or modulator module of a sound: which one, its four values and the four the
/// SHIFT row turns, and whether it is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Module<K> {
    pub kind: K,
    pub params: [f32; 4],
    pub shifted: [f32; 4],
    pub on: bool,
}

/// A kind of module with the values it starts with, chosen so it is heard when switched on.
pub trait Starting: Copy {
    fn starting(self) -> ([f32; 4], [f32; 4]);
}

impl Starting for EffectKind {
    fn starting(self) -> ([f32; 4], [f32; 4]) {
        match self {
            EffectKind::Delay => ([0.6, 0.0, 0.45, 0.5], [0.0; 4]),
            EffectKind::Reverb => ([0.6, 0.55, 0.35, 0.35], [0.0; 4]),
            EffectKind::LowPassDrive => ([0.4, 0.35, 0.35, 0.7], [0.0; 4]),
            EffectKind::GatedSpace => ([0.6, 0.0, 0.5, 0.4], [0.0; 4]),
            EffectKind::DynamicLowPass => ([0.4, 0.6, 0.4, 0.4], [0.0; 4]),
            EffectKind::CoilReverb => ([0.55, 0.5, 0.45, 0.35], [0.0; 4]),
            EffectKind::FeedbackPlate => ([0.45, 0.6, 0.55, 0.4], [0.0; 4]),
            EffectKind::DualFilter => ([0.35, 0.35, 0.45, 0.45], [0.0; 4]),
            EffectKind::VoiceCodec => ([0.5, 0.45, 0.75, 0.3], [0.0; 4]),
            EffectKind::SidebandDelay => ([0.3, 0.65, 0.55, 0.85], [0.0; 4]),
            EffectKind::Phaser => ([0.5, 0.5, 0.4, 0.45], [0.0; 4]),
            EffectKind::BitReducer => ([0.65, 0.34, 0.625, 0.7], [0.0; 4]),
        }
    }
}

impl Starting for ModKind {
    fn starting(self) -> ([f32; 4], [f32; 4]) {
        match self {
            ModKind::Value => ([0.45, 0.8, 0.0, 0.0], [0.0; 4]),
            ModKind::Tremolo => ([0.75, 0.5, 0.9, 0.0], [0.0; 4]),
            ModKind::Velocity => ([0.8, 0.7, 0.0, 0.0], [0.0; 4]),
            ModKind::Follower => ([0.5, 0.8, 0.0, 0.0], [0.0; 4]),
            ModKind::Randomiser => ([0.7, 0.5, 0.0, 0.5], [0.0; 4]),
            ModKind::MidiControllers => ([0.125, 0.375, 0.625, 0.875], [0.0; 4]),
        }
    }
}

impl<K: Starting> Module<K> {
    /// `kind` with its starting values, switched off.
    pub fn off(kind: K) -> Self {
        let (params, shifted) = kind.starting();
        Module { kind, params, shifted, on: false }
    }
}

/// One sound: engine, envelope, effect and modulator, with its play-mode settings and name.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub name: String,
    pub engine: Kind,
    pub params: Params,
    /// The engine's SHIFT row, named by `Kind::shift_names`.
    pub engine_shifted: Params,
    pub env: Env,
    pub effect: Module<EffectKind>,
    pub modulator: Module<ModKind>,
    pub play: Play,
    /// The file name of the sampler's recording, in the samples folder.
    pub sample: Option<String>,
    /// The drum sampler's slices, one per key.
    pub slices: [DrumSlice; SLICES],
    /// The sound of every key, for an engine that keeps one for each.
    pub tones: Tones,
    /// Lines of a sound file this version does not understand, written back unchanged.
    pub extra: Vec<String>,
}

impl Sound {
    pub fn new(name: &str, engine: Kind, params: Params, env: Env) -> Self {
        Sound {
            name: name.to_string(),
            engine,
            params,
            engine_shifted: engine.starting_shifted(),
            env,
            effect: Module::off(EffectKind::Delay),
            modulator: Module::off(ModKind::Value),
            play: Play::default(),
            sample: None,
            slices: [DrumSlice::default(); SLICES],
            tones: first_kit(),
            extra: Vec::new(),
        }
    }

    /// The command that makes the instrument play this sound.
    pub fn command(&self) -> crate::Command {
        crate::Command::Sound(crate::Voice {
            engine: self.engine,
            params: self.params,
            engine_shifted: self.engine_shifted,
            env: self.env,
            play: self.play,
            effect: self.effect,
            modulator: self.modulator,
        })
    }

    /// The commands that give the instrument the sound's own value for every key, where its
    /// engine has one.
    pub fn key_commands(&self) -> impl Iterator<Item = crate::Command> + '_ {
        let slices = self.slices.iter().enumerate().map(|(i, s)| crate::Command::Slice(i as u8, *s));
        let tones = self.tones.iter().enumerate().map(|(i, t)| crate::Command::Tone(i as u8, *t));
        let (drums, keyed) = (self.engine == Kind::Drums, self.engine.keyed());
        slices.filter(move |_| drums).chain(tones.filter(move |_| keyed))
    }

    /// A voice pool playing this sound at `sr`.
    pub fn synth(&self, sr: f32) -> Synth {
        let values = Values { params: self.params, shifted: Some(self.engine_shifted) };
        let mut s = Synth::new(self.engine, values, self.env, sr);
        s.set_play(self.play);
        self.tones.iter().enumerate().filter(|_| self.engine.keyed()).for_each(|(i, t)| s.set_tone(i, *t));
        s
    }

    /// Replaces the engine and its values, SHIFT row included, keeping envelope, effect, modulator
    /// and play mode.
    pub fn with_engine(&self, engine: Kind) -> Sound {
        Sound { engine, params: default_params(engine), engine_shifted: engine.starting_shifted(), ..self.clone() }
    }

    /// The same sound with every value inside the range a sound file holds: values 0 to 1,
    /// envelope times 0 to `MAX_TIME` seconds, play settings in range, and a clean name.
    pub fn clamped(&self) -> Sound {
        let unit = |x: f32| if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
        let time = |x: f32| if x.is_finite() { x.clamp(0.0, MAX_TIME) } else { 0.0 };
        let mut s = self.clone();
        s.name = clean_name(&s.name).unwrap_or_else(|| "untitled".into());
        let all = s.params.iter_mut().chain(&mut s.effect.params).chain(&mut s.modulator.params);
        let shifted = s.effect.shifted.iter_mut().chain(&mut s.modulator.shifted).chain(&mut s.engine_shifted);
        let tones = s.tones.iter_mut().flat_map(|t| t.main.iter_mut().chain(&mut t.shifted));
        for v in all.chain(shifted).chain(tones) {
            *v = unit(*v);
        }
        s.slices = s.slices.map(DrumSlice::clamped);
        s.env = Env {
            attack: time(s.env.attack),
            decay: time(s.env.decay),
            sustain: unit(s.env.sustain),
            release: time(s.env.release),
        };
        s.play = s.play.clamped();
        s
    }

    /// Gives the engine, effect and modulator values new random values in their ranges. The
    /// envelope and play mode are kept, so the sound stays playable.
    pub fn randomised(&self, seed: u64) -> Sound {
        let mut rng = Rng::new(seed);
        let mut s = self.clone();
        for v in s.params.iter_mut().chain(&mut s.effect.params).chain(&mut s.modulator.params) {
            *v = rng.unit();
        }
        if s.modulator.kind == ModKind::Follower {
            s.modulator.params[0] = self.modulator.params[0];
        }
        if s.engine == Kind::InputProcessor {
            // A live input is never made louder by chance.
            s.params[0] = self.params[0];
        }
        if s.engine == Kind::Sampler {
            let start = 0.3 * rng.unit();
            let loop_in = start + (1.0 - start) * 0.5 * rng.unit();
            let loop_out = loop_in + (1.0 - loop_in) * (0.3 + 0.7 * rng.unit());
            s.params = [start, loop_in, loop_out, loop_out.max(1.0 - 0.3 * rng.unit())];
        } else if s.engine.keyed() {
            s.params = self.params;
            for t in &mut s.tones {
                t.main = std::array::from_fn(|_| rng.unit());
                t.shifted = std::array::from_fn(|_| rng.unit());
                // No key is left silent or shut behind the filter.
                t.main[2] = 0.1 + 0.9 * t.main[2];
                t.shifted[3] = 0.4 + 0.6 * t.shifted[3];
            }
        } else if s.engine.shift_names().is_some() {
            s.engine_shifted = std::array::from_fn(|_| rng.unit());
        }
        s
    }
}

/// The envelope of a drum sound whose keys fall by themselves: each hit rings out, its key held or
/// not.
pub const HIT_ENV: Env = Env { attack: 0.0, decay: 0.1, sustain: 1.0, release: 2.0 };
/// The envelope a sound gets on leaving a drum engine when nothing better is known.
const EVERYDAY_ENV: Env = Env { attack: 0.005, decay: 0.3, sustain: 0.7, release: 0.3 };

/// The envelope for a sound changing from engine `from` to `to`, and the one to keep for the way
/// back. Drums with a sound per key get one that lets them ring; the others get their own again,
/// unless it was changed meanwhile.
pub(crate) fn swapped_env(from: Kind, to: Kind, env: Env, kept: Option<Env>) -> (Env, Option<Env>) {
    let drums = |k: Kind| k.keyed() || k == Kind::Drums;
    if to.keyed() && !from.keyed() {
        (HIT_ENV, if drums(from) && env == HIT_ENV { kept } else { Some(env) })
    } else if drums(from) && !drums(to) && env == HIT_ENV {
        (kept.unwrap_or(EVERYDAY_ENV), None)
    } else {
        (env, kept.filter(|_| drums(to)))
    }
}

/// Values an engine starts with when a sound changes to it.
pub fn default_params(engine: Kind) -> Params {
    match engine {
        Kind::Fm => [0.25, 0.15, 0.0, 0.0],
        Kind::String => [0.8, 0.0, 0.0, 0.0],
        Kind::Phase => [0.0, 0.2, 0.0, 0.0],
        Kind::Dual => [0.67, 0.5, 0.7, 0.2],
        Kind::Stack => [0.75, 0.0, 0.45, 0.3],
        Kind::Shaper => [0.45, 0.5, 0.2, 0.0],
        Kind::PulsePair => [0.7, 0.6, 0.0, 0.5],
        Kind::Spectral => [0.1, 0.8, 0.0, 0.4],
        Kind::Bits => [0.7, 0.2, 0.5, 0.1],
        Kind::Layers => [0.4, 0.5, 0.5, 0.1],
        Kind::Noisy => [0.35, 0.15, 0.3, 0.35],
        Kind::Sampler => [0.0, 0.0, 1.0, 1.0],
        Kind::Drums => [0.5, 0.5, 0.5, 0.5],
        Kind::InputProcessor => [reel_dsp::input_proc::UNITY_VOLUME, 0.3, 0.5, 0.0],
        Kind::Vocoder => [0.1, 0.5, 0.7, 1.0],
        Kind::TwoTone => first_kit()[0].main,
    }
}

/// A sound name: control characters become spaces, ends trimmed, at most `NAME_LIMIT` characters.
pub fn clean_name(name: &str) -> Option<String> {
    let s: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let s = s.trim();
    (!s.is_empty()).then(|| s.chars().take(NAME_LIMIT).collect::<String>().trim_end().to_string())
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}
