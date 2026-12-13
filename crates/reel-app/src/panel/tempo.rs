//! The tempo screen: beats per minute by encoder or by tapping TEMPO, whether the tempo follows
//! the tape's speed or a MIDI clock, and the metronome.

use super::model::Model;
use super::screens::Encoder;
use super::types::Hue;
use reel_core::Command;
use reel_core::seq::SeqCmd;

pub const MIN_BPM: f64 = 40.0;
pub const MAX_BPM: f64 = 240.0;
/// Taps further apart than this start a new count.
const TAP_GAP: f64 = 2.0;
/// The most recent taps the tempo is worked out from.
const TAPS: usize = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct Tempo {
    pub bpm: f64,
    /// The tempo rises and falls with the tape's speed.
    pub follows_tape: bool,
    pub midi_clock: bool,
    /// 0 to 1.
    pub metronome: f32,
    pub screen: bool,
    taps: Vec<f64>,
}

impl Default for Tempo {
    fn default() -> Tempo {
        Tempo { bpm: 120.0, follows_tape: false, midi_clock: false, metronome: 0.0, screen: false, taps: Vec::new() }
    }
}

impl Tempo {
    pub fn from_settings(s: &crate::settings::Settings) -> Tempo {
        Tempo {
            bpm: s.number("tempo.bpm").map_or(120.0, |b| b.clamp(MIN_BPM, MAX_BPM)),
            follows_tape: s.get("tempo.sync") == Some("tape"),
            midi_clock: s.get("tempo.clock") == Some("midi"),
            metronome: s.number("tempo.metronome").map_or(0.0, |v| (v as f32 / 100.0).clamp(0.0, 1.0)),
            ..Tempo::default()
        }
    }

    fn store(&self, s: &mut crate::settings::Settings) {
        s.set("tempo.bpm", Some(&format!("{:.1}", self.bpm)));
        s.set("tempo.sync", Some(if self.follows_tape { "tape" } else { "free" }));
        s.set("tempo.clock", Some(if self.midi_clock { "midi" } else { "internal" }));
        s.set("tempo.metronome", Some(&format!("{:.0}", self.metronome * 100.0)));
    }
}

/// Tells the callback the tempo settings.
pub fn send(m: &mut Model) {
    let t = &m.tempo;
    let cmd =
        SeqCmd::Tempo { bpm: t.bpm, follows_tape: t.follows_tape, midi_clock: t.midi_clock, metronome: t.metronome };
    m.send(Command::Seq(cmd));
}

fn changed(m: &mut Model) {
    let t = m.tempo.clone();
    t.store(&mut m.settings);
    send(m);
    let beats = super::tape::beats(m);
    super::tape::send(m, reel_tape::TapeCmd::CountIn { beats, bpm: m.tempo.bpm as f32 });
    m.changed();
}

/// The tempo in use: the set one, or what the MIDI clock or the tape's speed make of it.
pub fn shown_bpm(m: &Model) -> f64 {
    match m.seq.shared.as_ref() {
        Some(s) if m.tempo.midi_clock || m.tempo.follows_tape => s.bpm(),
        _ => m.tempo.bpm,
    }
}

/// TEMPO opens the tempo screen; each press while it is open is a tap.
pub fn press(m: &mut Model) {
    if !m.tempo.screen {
        super::sequencer::close_screens(m);
        m.tempo.screen = true;
        m.tempo.taps = vec![m.now];
        m.status = format!("Tempo {:.1} BPM: tap TEMPO in time to set it, or turn the blue encoder", shown_bpm(m));
        return;
    }
    tap(m);
}

fn tap(m: &mut Model) {
    let now = m.now;
    let taps = &mut m.tempo.taps;
    if taps.last().is_some_and(|t| now - t > TAP_GAP || now <= *t) {
        taps.clear();
    }
    taps.push(now);
    if taps.len() > TAPS {
        taps.remove(0);
    }
    if taps.len() < 2 {
        m.status = "Tap TEMPO again in time".into();
        return;
    }
    if m.tempo.midi_clock {
        m.status = format!(
            "The tempo follows the MIDI clock: turn the {} encoder for the internal clock",
            super::types::Hue::Green.name()
        );
        return;
    }
    let span = taps[taps.len() - 1] - taps[0];
    let bpm = (60.0 * (taps.len() - 1) as f64 / span).clamp(MIN_BPM, MAX_BPM);
    m.tempo.bpm = (bpm * 10.0).round() / 10.0;
    m.status = format!("Tempo {:.1} BPM from {} taps", m.tempo.bpm, taps.len());
    changed(m);
}

/// The tempo screen's encoders.
pub fn encoders(m: &Model) -> Option<[Encoder; 4]> {
    if !m.tempo.screen {
        return None;
    }
    let t = &m.tempo;
    let e = |i: usize, name: &str, value: String, position: f32, help: &str| Encoder {
        hue: Hue::ALL[i],
        name: name.into(),
        value,
        position,
        other: None,
        dead: false,
        help: help.into(),
    };
    let bpm = shown_bpm(m);
    let (tempo_name, tempo_help) = if t.midi_clock {
        ("nudge", "moves the beat one MIDI clock earlier or later")
    } else {
        ("tempo", "beats per minute; SHIFT turns it finely; or tap TEMPO in time")
    };
    Some([
        e(0, tempo_name, format!("{bpm:.1} BPM"), ((bpm - MIN_BPM) / (MAX_BPM - MIN_BPM)) as f32, tempo_help),
        e(
            1,
            "clock",
            if t.midi_clock { "MIDI".into() } else { "internal".into() },
            t.midi_clock as u8 as f32,
            "internal, or the clock of the MIDI keyboard chosen in Settings",
        ),
        e(
            2,
            "tape speed",
            if t.follows_tape { "moves tempo".into() } else { "free".into() },
            t.follows_tape as u8 as f32,
            "free: tape speed leaves the tempo alone; moves tempo: the tempo rises and falls with it",
        ),
        e(
            3,
            "metronome",
            if t.metronome <= 0.0 { "off".into() } else { format!("{:.0}", t.metronome * 100.0) },
            t.metronome,
            "how loud the click on each beat is; it is heard, never recorded",
        ),
    ])
}

/// A turn on the tempo screen.
pub fn turn(m: &mut Model, i: usize, steps: i32, fine: bool) {
    match i {
        0 if m.tempo.midi_clock => {
            m.send(Command::Seq(SeqCmd::Nudge(steps.signum() as i8)));
            let way = if steps < 0 { "back: the next notes come later" } else { "ahead: the next notes come sooner" };
            m.status = format!("Nudged one clock {way}");
            return;
        }
        0 => {
            let step = if fine { 0.1 } else { 1.0 };
            let bpm = ((m.tempo.bpm + steps as f64 * step) / step).round() * step;
            m.tempo.bpm = bpm.clamp(MIN_BPM, MAX_BPM);
            m.status = format!("Tempo {:.1} BPM", m.tempo.bpm);
        }
        1 => {
            m.tempo.midi_clock = steps > 0;
            m.status = if m.tempo.midi_clock {
                match &m.midi {
                    Some(Ok(name)) => format!("The tempo follows {name}'s clock"),
                    _ => "The tempo will follow a MIDI clock: MENU, then Settings, chooses the MIDI keyboard".into(),
                }
            } else {
                "The internal clock sets the tempo".into()
            };
        }
        2 => {
            m.tempo.follows_tape = steps > 0;
            m.status = if m.tempo.follows_tape {
                "The tempo rises and falls with the tape's speed; bars are marked on the tape".into()
            } else {
                "The tempo stays as set whatever the tape's speed".into()
            };
        }
        _ => {
            m.tempo.metronome = (m.tempo.metronome + steps as f32 * 0.05).clamp(0.0, 1.0);
            m.status = match m.tempo.metronome {
                0.0 => "Metronome off".into(),
                v => format!("Metronome {:.0}: it clicks while the tape or a sequencer plays", v * 100.0),
            };
        }
    }
    changed(m);
}

/// The coach line on the tempo screen.
pub fn coach(m: &Model) -> Option<String> {
    if !m.tempo.screen {
        return None;
    }
    Some(if m.tempo.midi_clock {
        "Following the MIDI clock: the blue encoder nudges; BACK closes".into()
    } else {
        "Tap TEMPO in time, or turn the blue encoder (SHIFT first: finely)".into()
    })
}

/// What the tempo picture shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TempoView {
    pub bpm: f64,
    /// Beats counted since the clock started, for the moving light.
    pub beat: u64,
    pub source: String,
    pub metronome: f32,
}

pub fn view(m: &Model) -> Option<TempoView> {
    if !m.tempo.screen || m.overlay.is_some() {
        return None;
    }
    let t = &m.tempo;
    let beat = m.seq.shared.as_ref().map_or(0, |s| s.beats.load(std::sync::atomic::Ordering::Relaxed));
    let source = match (t.midi_clock, t.follows_tape) {
        (true, _) => "MIDI clock".into(),
        (false, true) => format!("{:.1} BPM set; the tape's speed moves it", t.bpm),
        (false, false) => "internal".into(),
    };
    Some(TempoView { bpm: shown_bpm(m), beat, source, metronome: t.metronome })
}

pub fn title(m: &Model) -> Option<String> {
    (m.tempo.screen && m.overlay.is_none()).then(|| "Tempo".into())
}
