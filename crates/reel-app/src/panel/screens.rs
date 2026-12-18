use super::params::{Param, effect_label, engine_label, modulator_label};
use super::sampler::Editing;
use super::types::{Hue, Mode};
use reel_core::Sound;
use reel_dsp::Kind;

/// What an encoder does on a screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Param(Param),
    /// Shown but does nothing yet; the text says why.
    Dead {
        name: &'static str,
        why: &'static str,
    },
}

/// The encoders of a screen: the main row, and the row SHIFT brings where the screen has one.
pub struct Row {
    pub main: [Slot; 4],
    pub shifted: Option<[Slot; 4]>,
}

/// The encoders of `mode`'s page for sound `s`: the engine's and the modulator's
/// SHIFT rows depend on their kind.
pub fn row_for(mode: Mode, page: usize, s: &Sound, editing: Editing) -> Row {
    if mode.has_sounds()
        && let Some(r) = super::sampler::row(s, page, editing)
    {
        return r;
    }
    if super::hits::here(mode, page, s) {
        return super::hits::row(editing);
    }
    if mode.has_sounds() && page == 0 && s.engine.keyed() {
        return super::two_tone::row(editing);
    }
    if mode.has_sounds() && page == 1 && s.engine == Kind::InputProcessor {
        return Row { main: super::intake::tuner_row(), shifted: None };
    }
    let mut r = row(mode, page);
    if mode.has_sounds() && page == 0 && s.engine.shift_names().is_some() {
        r.shifted = Some([0, 1, 2, 3].map(|i| Slot::Param(Param::EngineShift(i))));
    }
    if mode.has_sounds() && page == 3 {
        r.shifted = super::modulators::shift_row(s.modulator.kind);
    }
    r
}

pub fn row(mode: Mode, page: usize) -> Row {
    let params = |f: fn(usize) -> Param| [0, 1, 2, 3].map(|i| Slot::Param(f(i)));
    match (mode, page) {
        (Mode::Synth | Mode::Drum, 0) => Row { main: params(Param::Engine), shifted: None },
        (Mode::Synth | Mode::Drum, 1) => Row {
            main: [Param::Attack, Param::Decay, Param::Sustain, Param::Release].map(Slot::Param),
            shifted: Some([Param::PlayMode, Param::Portamento, Param::BendRange, Param::Volume].map(Slot::Param)),
        },
        (Mode::Synth | Mode::Drum, 2) => Row { main: params(Param::Effect), shifted: None },
        (Mode::Synth | Mode::Drum, _) => Row { main: params(Param::Modulator), shifted: None },
        (Mode::Tape, _) => Row {
            main: ["scrub", "loop out", "speed", "record level"].map(|name| Slot::Dead { name, why: "tape mode" }),
            shifted: None,
        },
        (Mode::Mixer, p) => {
            let names = match p {
                0 => ["track 1", "track 2", "track 3", "track 4"],
                1 => ["low", "mid", "high", "amount"],
                2 => ["value 1", "value 2", "value 3", "value 4"],
                _ => ["left", "right", "drive", "release"],
            };
            Row { main: names.map(|name| Slot::Dead { name, why: "mixer mode" }), shifted: None }
        }
    }
}

/// One encoder as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Encoder {
    pub hue: Hue,
    pub name: String,
    pub value: String,
    /// 0 to 1, for the ring.
    pub position: f32,
    /// The other row's name and value, shown small.
    pub other: Option<(String, String)>,
    pub dead: bool,
    /// What it does, for help.
    pub help: String,
}

fn slot_text(slot: &Slot, s: &Sound) -> (String, String, f32, bool) {
    match slot {
        Slot::Param(p) => (p.name(s).to_string(), p.text(s), p.position(s), false),
        Slot::Dead { name, .. } => (name.to_string(), "-".into(), 0.0, true),
    }
}

/// The encoders of `mode`'s page as drawn, with SHIFT active or not.
pub fn encoders(mode: Mode, page: usize, s: &Sound, shift: bool, editing: Editing) -> [Encoder; 4] {
    let r = row_for(mode, page, s, editing);
    std::array::from_fn(|i| {
        let active = match (&r.shifted, shift) {
            (Some(sh), true) => &sh[i],
            _ => &r.main[i],
        };
        let other = r.shifted.as_ref().map(|sh| {
            let o = if shift { &r.main[i] } else { &sh[i] };
            let (n, v, _, _) = slot_text(o, s);
            (n, v)
        });
        let (name, value, position, dead) = slot_text(active, s);
        Encoder { hue: Hue::ALL[i], name, value, position, other, dead, help: help(active, &r, i, s) }
    })
}

fn help(slot: &Slot, r: &Row, i: usize, s: &Sound) -> String {
    match slot {
        Slot::Dead { name, why } => format!("{name}: {why}"),
        Slot::Param(p) => {
            let what = describe(*p, s);
            match &r.shifted {
                Some(sh) => {
                    let (other, how) = if slot == &sh[i] { (&r.main[i], "without") } else { (&sh[i], "with") };
                    let Slot::Param(o) = other else { return what.into() };
                    format!("{what}; {how} SHIFT: {}", super::modulators::shifted_help(*o, s))
                }
                None if p.stepped(s) => format!("{what}; each step is the next choice"),
                None => format!("{what}; with SHIFT it moves in fine steps"),
            }
        }
    }
}

pub(super) fn describe(p: Param, s: &Sound) -> &'static str {
    if s.engine == Kind::Drums
        && let Some(what) = super::hits::describe(p)
    {
        return what;
    }
    match p {
        Param::Engine(i) => match (s.engine, i) {
            (Kind::Fm, 0) => "how much the upper operators bend the lower ones: brighter, harsher",
            (Kind::Fm, 1) => "the upper operators' pitch ratio: whole numbers ring, others clang",
            (Kind::Fm, 2) => "how the four operators connect",
            (Kind::Fm, _) => "spreads the operators' pitches apart for a wider sound",
            (Kind::String, 0) => "how tight the string is: brighter and longer ringing",
            (Kind::String, 1) => "how long the pluck that excites the string lasts",
            (Kind::String, 2) => "adds a second string a little out of tune",
            (Kind::String, _) => "what plucks the string",
            (Kind::Phase, 0) => "turns the wave from saw-like to square-like",
            (Kind::Phase, 1) => "how far the wave is bent: brighter",
            (Kind::Phase, 2) => "closes the brightness over the start of each note",
            (Kind::Phase, _) => "blends in a resonant, vocal tone",
            (Kind::Dual, 0) => "the wave: sine, triangle, saw, square, and blends between them",
            (Kind::Dual, 1) => "pulls the two waves apart in pitch and spreads them left and right",
            (Kind::Dual, 2) => "where the filter starts cutting the highs",
            (Kind::Dual, _) => "a peak at the cutoff: a ringing, vocal tone",
            (Kind::Sampler | Kind::Drums, _) => super::sampler::describe(p, s),
            (kind, i) => super::oscillators::describe(kind, i),
        },
        Param::Attack => "how fast a note rises",
        Param::Decay => "how fast it falls to the sustain level",
        Param::Sustain => "the level while a key is held",
        Param::Release => "how long it rings after the key is let go",
        Param::PlayMode => "poly, mono, legato or unison",
        Param::Portamento => "glide time between notes (mono, legato, unison)",
        Param::BendRange => "how far pitch bend reaches",
        Param::Volume => "the sound's level",
        Param::Effect(_) => super::modules::describe(p, s),
        Param::Modulator(_) | Param::ModShift(_) | Param::ModFine => super::modulators::describe(p, s),
        Param::EngineShift(i) if !s.engine.samples() => super::oscillators::describe_shifted(s.engine, i),
        Param::EngineShift(_) | Param::Slice(..) => super::sampler::describe(p, s),
        Param::Tone(f, _) => super::two_tone::describe(f),
    }
}

/// What to add after a module value when the module is off, so a turn that is not heard says why.
pub fn off_note(s: &Sound, p: Param) -> &'static str {
    match p {
        Param::Effect(_) if !s.effect.on => " (the effect is off: tap T3 to hear it)",
        Param::Modulator(_) | Param::ModShift(_) | Param::ModFine if !s.modulator.on => {
            " (the modulator is off: tap T4 to hear it)"
        }
        _ => "",
    }
}

/// The title of a screen.
pub fn title(mode: Mode, page: usize, s: &Sound, shift: bool, editing: Editing) -> String {
    if super::hits::here(mode, page, s) {
        return super::hits::title(shift, editing).into();
    }
    match (mode, page) {
        (Mode::Synth | Mode::Drum, 0) => format!("{} engine", engine_label(s.engine)),
        (Mode::Synth | Mode::Drum, 1) if s.engine == Kind::InputProcessor => "Tuner".into(),
        (Mode::Synth | Mode::Drum, 1) if shift => "Play mode".into(),
        (Mode::Synth | Mode::Drum, 1) => "Envelope".into(),
        (Mode::Synth | Mode::Drum, 2) => {
            format!("{} effect ({})", effect_label(s.effect.kind), if s.effect.on { "on" } else { "off" })
        }
        (Mode::Synth | Mode::Drum, _) => {
            format!("{} modulator ({})", modulator_label(s.modulator.kind), if s.modulator.on { "on" } else { "off" })
        }
        (Mode::Tape, p) => format!("Tape, track {}", p + 1),
        (Mode::Mixer, p) => {
            let p = Mode::Mixer.pages()[p.min(3)];
            let mut c = p.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
    }
}
