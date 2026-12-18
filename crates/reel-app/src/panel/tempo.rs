//! The tempo screen: beats per minute by encoder or by tapping TEMPO, where the tempo comes
//! from, the tape's speed and the metronome.

use super::model::Model;
use super::screens::Encoder;
use super::sync::{self, Sync};
use super::types::{Hue, Skin};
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
    pub sync: Sync,
    /// Under a MIDI clock, the tape's speed follows it too.
    pub linked: bool,
    /// Click sync keeps the beat of the MIDI clock, not of the tempo set.
    pub external: bool,
    /// Under a MIDI clock, the tempo rises and falls with the tape until the clock arrives.
    pub(super) tied: bool,
    /// The pulse comes four times a beat, not twice.
    pub sixteenths: bool,
    /// Click sync is picked and waits for a tap.
    pub offer: bool,
    /// The output that was split, by id.
    pub(super) split_on: Option<String>,
    /// 0 to 1.
    pub metronome: f32,
    /// The level a tap on the metronome brings back.
    metronome_was: f32,
    pub screen: bool,
    taps: Vec<f64>,
}

impl Default for Tempo {
    fn default() -> Tempo {
        Tempo {
            bpm: 120.0,
            sync: Sync::Free,
            linked: false,
            external: false,
            tied: false,
            sixteenths: false,
            offer: false,
            split_on: None,
            metronome: 0.0,
            metronome_was: 0.5,
            screen: false,
            taps: Vec::new(),
        }
    }
}

impl Tempo {
    pub fn from_settings(s: &crate::settings::Settings) -> Tempo {
        Tempo {
            bpm: s.number("tempo.bpm").map_or(120.0, |b| b.clamp(MIN_BPM, MAX_BPM)),
            sync: match (s.get("tempo.clock"), s.get("tempo.sync")) {
                (Some("midi"), _) => Sync::Midi,
                (_, Some("tape")) => Sync::Beat,
                _ => Sync::Free,
            },
            linked: s.get("tempo.link") == Some("on"),
            tied: s.get("tempo.clock") == Some("midi") && s.get("tempo.sync") == Some("tape"),
            sixteenths: s.get("tempo.pulse") == Some("1/16"),
            metronome: s.number("tempo.metronome").map_or(0.0, |v| (v as f32 / 100.0).clamp(0.0, 1.0)),
            ..Tempo::default()
        }
    }

    /// Click sync is kept as the sync it would leave behind, so a launch never splits the output.
    pub(super) fn store(&self, s: &mut crate::settings::Settings) {
        s.set("tempo.bpm", Some(&format!("{:.1}", self.bpm)));
        s.set("tempo.sync", Some(if self.follows_tape() { "tape" } else { "free" }));
        s.set("tempo.clock", Some(if self.midi_clock() { "midi" } else { "internal" }));
        s.set("tempo.link", self.linked.then_some("on"));
        s.set("tempo.pulse", self.sixteenths.then_some("1/16"));
        s.set("tempo.split", self.click().then_some("was on"));
        s.set("tempo.metronome", Some(&format!("{:.0}", self.metronome * 100.0)));
    }
}

/// Tells the callback the tempo settings.
pub fn send(m: &mut Model) {
    let t = &m.tempo;
    let (follows_tape, midi_clock) = (t.follows_tape(), t.midi_clock());
    m.send(Command::Seq(SeqCmd::Tempo { bpm: t.bpm, follows_tape, midi_clock, metronome: t.metronome }));
}

/// After a launch: says that click sync was on when the app closed and is not now.
pub fn reopened(m: &mut Model) -> Option<String> {
    m.settings.get("tempo.split")?;
    m.settings.set("tempo.split", None);
    m.changed();
    Some("Click sync is off after a restart; TEMPO has it".into())
}

pub(super) fn changed(m: &mut Model) {
    let t = m.tempo.clone();
    t.store(&mut m.settings);
    send(m);
    sync::send(m);
    let beats = super::tape::beats(m);
    super::tape::send(m, reel_tape::TapeCmd::CountIn { beats, bpm: m.tempo.bpm as f32 });
    m.changed();
}

/// The tempo in use: the set one, or what the MIDI clock or the tape's speed make of it.
pub fn shown_bpm(m: &Model) -> f64 {
    match m.seq.shared.as_ref() {
        Some(s) if m.tempo.midi_clock() || m.tempo.follows_tape() => s.bpm(),
        _ => m.tempo.bpm,
    }
}

/// TEMPO opens the tempo screen; each press while it is open is a tap.
pub fn press(m: &mut Model) {
    if !m.tempo.screen {
        super::sequencer::close_screens(m);
        m.tempo.screen = true;
        m.tempo.offer = false;
        m.tempo.taps = vec![m.now];
        m.status = format!("Tempo {:.1} BPM: tap TEMPO in time to set it, or turn the blue encoder", shown_bpm(m));
        return;
    }
    tap(m);
}

fn tap(m: &mut Model) {
    let (now, clocked) = (m.now, m.tempo.midi_clock());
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
    if clocked {
        let way = if m.tempo.click() { "tap the violet encoder" } else { "turn the green encoder back" };
        let way = way.replace("violet", Hue::Violet.name()).replace("green", Hue::Green.name());
        m.status = format!("The tempo follows the MIDI clock: {way} for the tempo set here");
        return;
    }
    let taps = &m.tempo.taps;
    let (n, span) = (taps.len(), taps[taps.len() - 1] - taps[0]);
    let bpm = (60.0 * (n - 1) as f64 / span).clamp(MIN_BPM, MAX_BPM);
    m.tempo.bpm = (bpm * 10.0).round() / 10.0;
    m.status = format!("Tempo {:.1} BPM from {} taps", m.tempo.bpm, n);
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
    let (tempo_name, tempo_help) = if t.midi_clock() {
        ("nudge", "moves the beat one MIDI clock earlier or later, as << and >> do")
    } else {
        ("tempo", "beats per minute; SHIFT turns it finely; or tap TEMPO in time")
    };
    let place = t.sync as usize + t.offer as usize;
    let chosen = match (t.offer, t.click()) {
        (true, _) => "click sync?".into(),
        (_, true) => format!("click {}", t.pulse()),
        _ => t.sync.name().into(),
    };
    let sync_help = if t.click() {
        "click sync is on: a tap leaves it; SHIFT and a turn set the pulse, 1/8 or 1/16"
    } else {
        "free, beat match (tempo tied to the tape's speed), MIDI clock, or click sync, which splits the output"
    };
    let speed = super::tape::speed_now(m);
    let speed_help = match t.sync {
        Sync::Midi => "the tape's speed; a tap ties it to the MIDI clock or frees it",
        Sync::Click => "the tape's speed; a tap changes whose beat the pulse keeps, this tempo's or a MIDI clock's",
        _ => "the tape's speed and pitch; with SHIFT in octaves, fifths and fourths",
    };
    let click = if t.metronome <= 0.0 { "off".into() } else { format!("{:.0}", t.metronome * 100.0) };
    Some([
        e(0, tempo_name, format!("{bpm:.1} BPM"), ((bpm - MIN_BPM) / (MAX_BPM - MIN_BPM)) as f32, tempo_help),
        e(1, "sync", chosen, place as f32 / 3.0, sync_help),
        e(2, "tape speed", super::tape::percent(speed), ((speed.log2() + 2.0) / 4.0) as f32, speed_help),
        e(
            3,
            "metronome",
            click,
            t.metronome,
            "how loud the click on each beat is; a tap turns it on or off; heard, never recorded",
        ),
    ])
}

/// A turn on the tempo screen.
pub fn turn(m: &mut Model, i: usize, steps: i32, shift: bool) {
    match i {
        0 if m.tempo.midi_clock() => return sync::nudge(m, steps.signum() as i8, shift),
        0 => {
            let step = if shift { 0.1 } else { 1.0 };
            let bpm = ((m.tempo.bpm + steps as f64 * step) / step).round() * step;
            m.tempo.bpm = bpm.clamp(MIN_BPM, MAX_BPM);
            m.status = format!("Tempo {:.1} BPM", m.tempo.bpm);
        }
        1 => return sync::turn(m, steps, shift),
        2 => return sync::speed(m, steps, shift),
        _ => {
            m.tempo.metronome = (m.tempo.metronome + steps as f32 * 0.05).clamp(0.0, 1.0);
            m.status = metronome_line(m);
        }
    }
    changed(m);
}

fn metronome_line(m: &Model) -> String {
    match m.tempo.metronome {
        0.0 => "Metronome off".into(),
        v => format!("Metronome {:.0}: it clicks while the tape or a sequencer plays", v * 100.0),
    }
}

/// An encoder tapped on the tempo screen: a tap of the tempo, click sync, the tape's link to the
/// clock, the metronome. False when the screen is not open.
pub fn tap_encoder(m: &mut Model, i: usize) -> bool {
    if !m.tempo.screen || m.overlay.is_some() {
        return false;
    }
    match i {
        0 => tap(m),
        1 => sync::tap(m),
        2 => sync::link(m),
        _ => {
            let t = &mut m.tempo;
            if t.metronome > 0.0 {
                t.metronome_was = t.metronome;
                t.metronome = 0.0;
            } else {
                t.metronome = t.metronome_was;
            }
            m.status = metronome_line(m);
            changed(m);
        }
    }
    true
}

/// The coach line on the tempo screen.
pub fn coach(m: &Model) -> Option<String> {
    if !m.tempo.screen {
        return None;
    }
    let green = Hue::Green.name();
    Some(if m.tempo.offer {
        format!("Headphones off? Tap the {green} encoder to split the output, or turn it back to stay whole")
    } else if m.tempo.click() {
        format!("Pulses left, sound right: tap the {green} encoder to leave; SHIFT and a turn set 1/16")
    } else if m.tempo.midi_clock() {
        "Following the MIDI clock: << and >> nudge the beat; BACK closes".into()
    } else {
        format!("Tap TEMPO in time or turn the blue encoder (SHIFT first: finely); << >> nudge, {green} picks the sync")
    })
}

/// What the arrows say while they nudge; the hardware look draws its arrows on the keys.
pub fn arrow_labels(m: &Model) -> Option<[String; 2]> {
    let labels = if m.skin() == Skin::Studio { ["BEAT <", "BEAT >"] } else { ["NUDGE", "NUDGE"] };
    (m.tempo.screen && m.overlay.is_none()).then(|| labels.map(String::from))
}

/// What ties the tempo to the tape's speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    None,
    /// The tempo set here leads.
    Own,
    /// The MIDI clock leads; whether the tape follows it.
    Clock(bool),
}

/// What the tempo picture shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TempoView {
    pub bpm: f64,
    /// Beats counted since the clock started, for the moving light.
    pub beat: u64,
    /// The tempo set, where the one in use differs.
    pub set: Option<f64>,
    pub link: Link,
    pub speed: String,
    pub metronome: f32,
    /// The pulse's note value while the output is split.
    pub split: Option<&'static str>,
    pub offer: bool,
}

pub fn view(m: &Model) -> Option<TempoView> {
    if !m.tempo.screen || m.overlay.is_some() {
        return None;
    }
    let t = &m.tempo;
    let beat = m.seq.shared.as_ref().map_or(0, |s| s.beats.load(std::sync::atomic::Ordering::Relaxed));
    let bpm = shown_bpm(m);
    Some(TempoView {
        bpm,
        beat,
        set: ((bpm - t.bpm).abs() >= 0.05).then_some(t.bpm),
        link: match (t.midi_clock(), t.follows_tape()) {
            (true, _) => Link::Clock(t.linked),
            (_, true) => Link::Own,
            _ => Link::None,
        },
        speed: super::tape::percent(super::tape::speed_now(m)),
        metronome: t.metronome,
        split: t.click().then(|| t.pulse()),
        offer: t.offer,
    })
}

pub fn title(m: &Model) -> Option<String> {
    (m.tempo.screen && m.overlay.is_none()).then(|| "Tempo".into())
}
