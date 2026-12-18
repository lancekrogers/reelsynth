//! The modulators on the panel: what each encoder is called, how it steps and reads, what a tap
//! on one does, and what the coach says about them.

use super::model::Model;
use super::modules::{effect_names, lfo_rate, secs, signed};
use super::params::{Param, centre, engine_label, engine_names, state};
use super::screens::Slot;
use reel_core::modulation::{
    Follows, TREMOLO_FADE, TREMOLO_PITCH, TREMOLO_SHAPES, Target, VALUE_SHAPES, bipolar, destination, follows,
    follows_input, options, randomised, route, targets,
};
use reel_core::{ModKind, Sound};
use reel_dsp::lfo::{SYNC_BEATS, free_hz, sync_index};

const CLOCKS: [&str; 2] = ["free", "tempo"];
const RESTARTS: [&str; 2] = ["each note", "free"];
const NEW_VALUES: [&str; 2] = ["each note", "free"];

pub fn names(kind: ModKind) -> [&'static str; 4] {
    match kind {
        ModKind::Value => ["speed", "amount", "target", "value"],
        ModKind::Tremolo => ["speed", "pitch", "volume", "envelope"],
        ModKind::Velocity => ["amount", "volume", "target", "value"],
        ModKind::Follower => ["source", "amount", "target", "value"],
        ModKind::Randomiser => ["speed", "amount", "target", "envelope"],
        ModKind::MidiControllers => ["CC 1", "CC 2", "CC 3", "CC 4"],
    }
}

/// The names of the stored values of the SHIFT row.
pub fn shift_name(kind: ModKind, i: usize) -> &'static str {
    match kind {
        ModKind::Value | ModKind::Tremolo => ["shape", "clock", "restart", "-"][i],
        ModKind::Randomiser => ["value", "clock", "restart", "-"][i],
        ModKind::MidiControllers => ["CC 1 to", "CC 2 to", "CC 3 to", "CC 4 to"][i],
        ModKind::Velocity | ModKind::Follower => "-",
    }
}

/// What an encoder's help calls its value with SHIFT.
pub(super) fn shifted_help(p: Param, s: &Sound) -> &'static str {
    match (p, s.modulator.kind) {
        (Param::ModShift(_), ModKind::MidiControllers) => "which part of the sound",
        _ => p.name(s),
    }
}

/// What the encoders turn with SHIFT, where a modulator has a second row.
pub fn shift_row(kind: ModKind) -> Option<[Slot; 4]> {
    let stored = Param::ModShift;
    let row = match kind {
        ModKind::Value | ModKind::Tremolo | ModKind::Randomiser => [Param::ModFine, stored(1), stored(2), stored(0)],
        ModKind::MidiControllers => [0, 1, 2, 3].map(stored),
        ModKind::Velocity | ModKind::Follower => return None,
    };
    Some(row.map(Slot::Param))
}

fn has_speed(kind: ModKind) -> bool {
    matches!(kind, ModKind::Value | ModKind::Tremolo | ModKind::Randomiser)
}

/// How many named states a value has, if it is stepped.
pub fn count(p: Param, s: &Sound) -> Option<usize> {
    let m = &s.modulator;
    let kind = m.kind;
    match p {
        Param::ModFine | Param::Modulator(0) if has_speed(kind) => options(m).tempo.then_some(SYNC_BEATS.len()),
        Param::Modulator(i) if kind == ModKind::MidiControllers => Some(route(m, i).0.values()),
        Param::Modulator(0) if kind == ModKind::Follower => Some(Follows::ALL.len()),
        Param::Modulator(2) if kind != ModKind::Tremolo => Some(targets(kind).len()),
        Param::Modulator(3) if matches!(kind, ModKind::Value | ModKind::Velocity | ModKind::Follower) => {
            Some(destination(m).0.values())
        }
        Param::ModShift(_) if kind == ModKind::MidiControllers => Some(targets(kind).len()),
        Param::ModShift(0) if kind == ModKind::Tremolo => Some(TREMOLO_SHAPES.len()),
        Param::ModShift(0) if kind == ModKind::Randomiser => Some(randomised(m).0.values() + 1),
        Param::ModShift(0) => Some(VALUE_SHAPES.len()),
        Param::ModShift(_) => Some(2),
        _ => None,
    }
}

/// A value of a target as it is named on its own screen, as "attack" or "FM amount".
pub fn value_name(s: &Sound, target: Target, i: usize) -> String {
    match target {
        Target::Engine => format!("{} {}", engine_label(s.engine), engine_names(s.engine)[i]),
        Target::Envelope => ["attack", "decay", "sustain", "release"][i].into(),
        Target::Effect => effect_names(s.effect.kind)[i].into(),
        Target::Main => ["volume", "pan", "pitch"][i].into(),
    }
}

fn picked(s: &Sound) -> String {
    let (target, which) = randomised(&s.modulator);
    which.map_or("all".into(), |i| value_name(s, target, i))
}

fn fine_rate(hz: f64) -> String {
    match hz {
        v if v < 1.0 => format!("{v:.4} Hz"),
        v if v < 10.0 => format!("{v:.3} Hz"),
        v => format!("{v:.2} Hz"),
    }
}

/// A value as shown.
pub fn text(p: Param, s: &Sound) -> String {
    let m = &s.modulator;
    let v = m.params;
    match (p, m.kind) {
        (Param::ModFine | Param::Modulator(0), k) if has_speed(k) => match (options(m).tempo, p) {
            (true, _) => SYNC_BEATS[sync_index(v[0])].1.into(),
            (false, Param::ModFine) => fine_rate(free_hz(v[0])),
            (false, _) => lfo_rate(free_hz(v[0])),
        },
        (Param::Modulator(i), ModKind::MidiControllers) => {
            let (target, value) = route(m, i);
            value_name(s, target, value)
        }
        (Param::ModShift(i), ModKind::MidiControllers) => route(m, i).0.name().into(),
        (Param::Modulator(0), ModKind::Follower) => follows(m).name().into(),
        (Param::Modulator(1), ModKind::Tremolo) => format!("{:+.1} st", bipolar(v[1]) as f64 * TREMOLO_PITCH),
        (Param::Modulator(2), ModKind::Tremolo) => signed(bipolar(v[2])),
        (Param::Modulator(3), ModKind::Tremolo) if v[3] <= 0.0 => "at once".into(),
        (Param::Modulator(3), ModKind::Tremolo) => format!("fade {}", secs(v[3] * TREMOLO_FADE as f32)),
        (Param::Modulator(0), ModKind::Velocity) => signed(bipolar(v[0])),
        (Param::Modulator(1), ModKind::Velocity | ModKind::Randomiser) => format!("{:.0} %", v[1] * 100.0),
        (Param::Modulator(1), _) => signed(bipolar(v[1])),
        (Param::Modulator(3), ModKind::Randomiser) => match bipolar(v[3]) {
            e if e.abs() < 0.005 => "steps".into(),
            e if e < 0.0 => format!("attack {:.0}", -100.0 * e),
            e => format!("decay {:.0}", 100.0 * e),
        },
        (Param::Modulator(2), ModKind::Randomiser) => randomised(m).0.name().into(),
        (Param::Modulator(2), _) => destination(m).0.name().into(),
        (Param::Modulator(_), _) => {
            let (target, i) = destination(m);
            value_name(s, target, i)
        }
        (Param::ModShift(0), ModKind::Randomiser) => picked(s),
        (Param::ModShift(0), _) => options(m).shape.name().into(),
        (Param::ModShift(1), _) => CLOCKS[state(m.shifted[1], 2)].into(),
        (Param::ModShift(_), ModKind::Randomiser) => NEW_VALUES[state(m.shifted[2], 2)].into(),
        (Param::ModShift(_), _) => RESTARTS[state(m.shifted[2], 2)].into(),
        _ => String::new(),
    }
}

/// What a value does, for help.
pub fn describe(p: Param, s: &Sound) -> &'static str {
    match (p, s.modulator.kind) {
        (Param::ModFine, _) => "the speed in fine steps; on the tempo clock it goes in whole divisions",
        (Param::Modulator(0), ModKind::Velocity) => "how far a hard key moves the target value",
        (Param::Modulator(0), ModKind::Follower) => "what moves it: the input, the envelope or the main out",
        (Param::Modulator(_), ModKind::MidiControllers) => "which value this MIDI controller sets once it moves",
        (Param::ModShift(_), ModKind::MidiControllers) => "which part of the sound this controller reaches",
        (Param::Modulator(0), ModKind::Randomiser) => "how often new random values come",
        (Param::Modulator(0), ModKind::Value) => "how fast it moves; tap for the next shape",
        (Param::Modulator(0), _) => "how fast it moves",
        (Param::Modulator(1), ModKind::Randomiser) => "how far from where you set them the values go; 100 is anywhere",
        (Param::Modulator(1), ModKind::Value | ModKind::Follower) => {
            "how far it moves the value; below 0 it moves the other way"
        }
        (Param::Modulator(1), ModKind::Tremolo) => "how far the pitch swings (vibrato)",
        (Param::Modulator(1), _) => "how much a soft key is quieter than a hard one",
        (Param::Modulator(2), ModKind::Tremolo) => "how far the level swings",
        (Param::Modulator(3), ModKind::Tremolo) => "how long the swing takes to grow after a note starts",
        (Param::Modulator(3), ModKind::Randomiser) => {
            "attack glides to each new value, decay lets it fall back; tap picks one value or all"
        }
        (Param::Modulator(2), ModKind::Follower | ModKind::Randomiser) => {
            "which part of the sound it moves: engine, envelope, effect or main out"
        }
        (Param::Modulator(2), _) => "which part of the sound it moves: engine, envelope or effect",
        (Param::Modulator(_), _) => "which value of that part it moves; tap for the next",
        (Param::ModShift(0), ModKind::Randomiser) => "all the values of the target, or only one",
        (Param::ModShift(0), _) => "the wave it moves in",
        (Param::ModShift(1), _) => "free in Hz, or in beats of the tempo",
        (Param::ModShift(_), ModKind::Randomiser) => "new values at each note too, or only at its own speed",
        (Param::ModShift(_), _) => "start the wave again at each note, or let it run",
        _ => "",
    }
}

/// The value a tap on encoder `i` steps on, if any: the shape, or which value is moved.
fn tapped(kind: ModKind, i: usize) -> Option<Param> {
    match (kind, i) {
        (ModKind::Value, 0) | (ModKind::Randomiser, 3) => Some(Param::ModShift(0)),
        (ModKind::Value | ModKind::Velocity | ModKind::Follower, 3) => Some(Param::Modulator(3)),
        _ => None,
    }
}

/// An encoder tapped on the modulator's screen: steps on what a tap changes, or names the value.
/// False on any other screen.
pub(super) fn tap(m: &mut Model, i: usize, shift: bool) -> bool {
    if i > 3 || !m.mode.has_sounds() || m.page() != 3 {
        return false;
    }
    m.shift_latched = shift && !m.shift_held;
    let Some(p) = tapped(m.sound().modulator.kind, i) else {
        if let Slot::Param(p) = m.encoder_slot(i) {
            let s = m.sound();
            m.status = format!("{}: {}; {}", p.name(s), p.text(s), describe(p, s));
        }
        return true;
    };
    m.bank_mut().edit(|s| {
        let n = count(p, s).unwrap_or(1);
        let next = centre((state(p.get(s), n) + 1) % n, n);
        match p {
            Param::ModShift(k) => s.modulator.shifted[k] = next,
            Param::Modulator(k) => s.modulator.params[k] = next,
            _ => {}
        }
    });
    let s = m.sound();
    m.status = format!("{}: {}; tap again for the next{}", p.name(s), p.text(s), super::screens::off_note(s, p));
    m.send_sound();
    m.changed();
    true
}

/// What is missing before the modulator shown can do anything.
pub(super) fn unheard(m: &Model) -> Option<String> {
    let md = &m.sound().modulator;
    let shown = m.mode.has_sounds() && m.page() == 3 && md.on && md.kind == ModKind::MidiControllers;
    (shown && !matches!(m.midi, Some(Ok(_))))
        .then(|| "The MIDI controllers need a MIDI keyboard or box: MENU, then Settings, chooses one".into())
}

/// What to do next on the screen of a modulator that is on.
pub(super) fn coach(m: &Model) -> String {
    let s = m.sound();
    match s.modulator.kind {
        ModKind::MidiControllers if m.controllers == [None; 4] => {
            "Move controller 1 (the mod wheel), 2, 3 or 4; hold SHIFT to choose what each reaches".into()
        }
        ModKind::MidiControllers => "Each controller sets its value; hold SHIFT to choose what it reaches".into(),
        ModKind::Value => "Play a key; tap blue for the shape, orange for the value; SHIFT: clock, restart".into(),
        ModKind::Randomiser => "Play a key; tap orange for one value or all; SHIFT: clock, restart".into(),
        ModKind::Tremolo => "Play a key to hear it; hold SHIFT for fine speed, clock and shape".into(),
        ModKind::Follower if follows_input(&s.modulator) => {
            "Make a sound into the input while a key is held; SAMPLE turns the input off".into()
        }
        ModKind::Follower => "Play a key to hear it; tap orange for the next value it moves".into(),
        ModKind::Velocity => "Play a key to hear it; SHIFT then T4 picks another".into(),
    }
}

/// What drives the modulator now, for its picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModLive {
    /// The level the follower hears, 0 to 1 as it pushes.
    pub level: f32,
    /// Where MIDI controllers 1 to 4 stand, 0 to 1, once each has moved.
    pub controllers: [Option<f32>; 4],
}

pub(super) fn live(m: &Model) -> ModLive {
    let md = &m.sound().modulator;
    let level = match follows(md) {
        _ if md.kind != ModKind::Follower => 0.0,
        Follows::Input => m.intake.level,
        Follows::Sum => m.level,
        Follows::Envelope => 0.0,
    };
    ModLive {
        level: reel_core::modulation::push_of(level),
        controllers: m.controllers.map(|c| c.map(|v| v as f32 / 127.0)),
    }
}
