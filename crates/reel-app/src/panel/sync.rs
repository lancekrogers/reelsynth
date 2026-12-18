//! The tempo screen's sync: where the tempo comes from, what the tape's speed has to do with
//! it, click sync with its split output, and nudging the beat with the arrows.

use super::model::Model;
use super::tempo::{Tempo, changed, shown_bpm};
use super::types::{Control, Hue};
use reel_core::Command;
use reel_core::click_sync::ClickRate;
use reel_core::outs::Layout;
use reel_core::seq::SeqCmd;
use reel_tape::TapeCmd;
use reel_tape::live::PLAYING;

/// What the green encoder chooses, in its order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sync {
    /// The tempo set, whatever the tape's speed.
    #[default]
    Free,
    /// The tempo set, rising and falling with the tape's speed.
    Beat,
    Midi,
    /// The output splits: a pulse on the left, all sound on the right. Never kept for the next
    /// launch or another output.
    Click,
}

impl Sync {
    pub const ALL: [Sync; 4] = [Sync::Free, Sync::Beat, Sync::Midi, Sync::Click];

    pub fn name(self) -> &'static str {
        match self {
            Sync::Free => "free",
            Sync::Beat => "beat match",
            Sync::Midi => "MIDI clock",
            Sync::Click => "click sync",
        }
    }
}

impl Tempo {
    pub fn midi_clock(&self) -> bool {
        self.sync == Sync::Midi || self.click() && self.external
    }

    /// The tempo rises and falls with the tape's speed.
    pub fn follows_tape(&self) -> bool {
        self.sync == Sync::Beat || self.click() && !self.external || self.sync == Sync::Midi && self.tied
    }

    /// The tape's speed is the MIDI clock's.
    pub fn leads_tape(&self) -> bool {
        self.linked && self.midi_clock()
    }

    /// The output is split.
    pub fn click(&self) -> bool {
        self.sync == Sync::Click
    }

    pub fn pulse(&self) -> &'static str {
        if self.sixteenths { "1/16" } else { "1/8" }
    }

    fn rate(&self) -> ClickRate {
        match (self.click(), self.sixteenths) {
            (false, _) => ClickRate::Off,
            (_, false) => ClickRate::Eighths,
            (_, true) => ClickRate::Sixteenths,
        }
    }
}

fn green() -> &'static str {
    Hue::Green.name()
}

fn violet() -> &'static str {
    Hue::Violet.name()
}

/// Tells the callback whether the output is split and whether the tape follows the clock. A
/// split output that has been swapped for another is joined first: the new one may be speakers.
pub(super) fn send(m: &mut Model) {
    if m.tempo.click() && (output(m) != m.tempo.split_on || no_main(m)) {
        join(m);
        m.tempo.store(&mut m.settings);
        m.status = "The sound output changed, so click sync was turned off".into();
        super::record::warn(m, "CLICK SYNC OFF", None);
    }
    let (rate, leads) = (m.tempo.rate(), m.tempo.leads_tape());
    m.send(Command::Seq(SeqCmd::Click(rate)));
    m.send(Command::Seq(SeqCmd::TapeFollows(leads)));
}

fn output(m: &Model) -> Option<String> {
    m.audio.as_ref().ok().map(|o| o.id.clone())
}

/// The output whole again, with the tempo going on as it was.
fn join(m: &mut Model) {
    let t = &mut m.tempo;
    t.sync = if t.external { Sync::Midi } else { Sync::Beat };
    t.split_on = None;
    t.offer = false;
}

/// The tracks have the whole output, or are to have it once it has the channels.
fn no_main(m: &Model) -> bool {
    super::outs::chosen(m) == Layout::Tracks
}

fn cannot_split(m: &Model) -> Option<&'static str> {
    match &m.audio {
        Ok(_) if no_main(m) => {
            Some("Click sync needs the main out, and 8 channels have only the tracks: choose 2 or 10 in Settings")
        }
        Err(_) => Some("Click sync needs a sound output, and none is open"),
        Ok(o) if o.channels < 2 => Some("Click sync needs a left and a right; this sound output has one channel"),
        Ok(_) => None,
    }
}

/// The green encoder: free, beat match, MIDI clock, then click sync, which waits for a tap.
pub(super) fn turn(m: &mut Model, steps: i32, shift: bool) {
    if shift {
        return pulse(m, steps > 0);
    }
    if m.tempo.click() {
        if steps < 0 {
            leave(m);
        } else {
            m.status = format!("Click sync is on: tap the {} encoder, or turn it back, to leave it", green());
        }
        return;
    }
    let at = Sync::ALL.iter().position(|s| *s == m.tempo.sync).unwrap_or(0) as i32 + m.tempo.offer as i32;
    let next = (at + steps).clamp(0, 3) as usize;
    let was = m.tempo.leads_tape();
    m.tempo.sync = Sync::ALL[next.min(2)];
    m.tempo.tied = false;
    m.tempo.offer = next == 3;
    m.status = match (Sync::ALL[next], &m.midi) {
        (Sync::Free, _) => "Free: the tempo stays as set whatever the tape's speed".into(),
        (Sync::Beat, _) => "Beat match: the tempo rises and falls with the tape's speed, so both stay in time".into(),
        (Sync::Midi, Some(Ok(name))) => format!("The tempo follows {name}'s clock"),
        (Sync::Midi, _) => "The tempo will follow a MIDI clock: MENU, then Settings, chooses the MIDI keyboard".into(),
        (Sync::Click, _) => match cannot_split(m) {
            Some(why) => {
                m.tempo.offer = false;
                why.into()
            }
            None => format!(
                "Click sync splits the output: a LOUD pulse left, all sound right. Tap the {} encoder to start it",
                green()
            ),
        },
    };
    settle(m, was);
}

/// Tells the callback, and gives the tape its own speed back if the clock has let go of it.
fn settle(m: &mut Model, led: bool) {
    changed(m);
    if led && !m.tempo.leads_tape() {
        let speed = super::memories::now(m).speed;
        super::tape::send(m, TapeCmd::Speed(speed));
    }
}

fn pulse(m: &mut Model, sixteenths: bool) {
    if !m.tempo.click() && !m.tempo.offer {
        m.status = format!("SHIFT and the {} encoder set click sync's pulse; click sync is off", green());
        return;
    }
    m.tempo.sixteenths = sixteenths;
    m.status = if sixteenths {
        "Pulse 1/16: four to the beat, for modular gear".into()
    } else {
        "Pulse 1/8: two to the beat, as most small drum machines expect".into()
    };
    changed(m);
}

pub(super) fn leave(m: &mut Model) {
    join(m);
    m.status = format!("Click sync off: both sides carry the sound again; tempo {}", m.tempo.sync.name());
    changed(m);
}

/// A tap on the green encoder: the only way into click sync, and a way out of it.
pub(super) fn tap(m: &mut Model) {
    if m.tempo.click() {
        return leave(m);
    }
    if !m.tempo.offer {
        m.status = format!("Turn the {} encoder to choose the sync: {}", green(), Sync::ALL.map(Sync::name).join(", "));
        return;
    }
    if let Some(why) = cannot_split(m) {
        m.tempo.offer = false;
        m.status = why.into();
        return;
    }
    let was = m.tempo.leads_tape();
    let split_on = output(m);
    let t = &mut m.tempo;
    (t.sync, t.external, t.offer, t.split_on) = (Sync::Click, false, false, split_on);
    m.status = format!(
        "Click sync on: pulses left while the tape or a sequencer plays, sound right. A tap on {} ends it",
        green()
    );
    settle(m, was);
}

/// A tap on the violet encoder: whether the tape follows the MIDI clock, or in click sync whose
/// beat the pulses keep.
pub(super) fn link(m: &mut Model) {
    let was = m.tempo.leads_tape();
    match m.tempo.sync {
        Sync::Free => m.status = "Free: tempo and tape speed are apart; beat match ties them".into(),
        Sync::Beat => m.status = "Beat match: the tempo already moves with the tape's speed".into(),
        Sync::Midi => {
            m.tempo.linked = !was;
            m.status = if m.tempo.linked {
                format!("The tape's speed follows the MIDI clock too: 100% is {:.1} BPM, the tempo set", m.tempo.bpm)
            } else {
                "The tape's speed is set by hand again".into()
            };
            settle(m, was);
        }
        Sync::Click => {
            m.tempo.external = !m.tempo.external;
            m.status = if m.tempo.external {
                "The pulses follow the MIDI clock".into()
            } else {
                "The pulses follow the tempo set here".into()
            };
            settle(m, was);
        }
    }
}

/// The violet encoder: the tape's speed, as on the tape's own screen.
pub(super) fn speed(m: &mut Model, steps: i32, shift: bool) {
    if m.tempo.leads_tape() {
        m.status = led(m);
        return;
    }
    super::memories::turned(m, |m| super::tape_keys::turn(m, 2, steps, shift));
}

/// Why the tape's speed cannot be turned while the clock sets it.
pub(super) fn led(m: &Model) -> String {
    let how = if m.tempo.screen { "tap" } else { "TEMPO, then tap" };
    format!("The tape's speed follows the MIDI clock: {how} the {} encoder to set it by hand", violet())
}

/// << and >> on the tempo screen: the beat a MIDI clock later or sooner, or with SHIFT a quarter
/// of one, with the tempo as it was.
pub(super) fn nudge(m: &mut Model, dir: i8, fine: bool) {
    let clocked = m.tempo.midi_clock();
    let l = m.tape.live;
    let sequenced = m.seq.shared.as_ref().is_some_and(|s| s.playing.load(std::sync::atomic::Ordering::Relaxed));
    if !clocked && l.state != PLAYING && !sequenced {
        m.status = "Nothing plays yet: << and >> shift the beat once the tape or a sequencer runs".into();
        return;
    }
    if !clocked && l.recording.is_some() {
        m.status = "Nudging waits until the recording stops".into();
        return;
    }
    m.send(Command::Seq(if fine { SeqCmd::NudgeFine(dir) } else { SeqCmd::Nudge(dir) }));
    let bpm = shown_bpm(m);
    let ms = 60_000.0 / bpm / 24.0 * if fine { 0.25 } else { 1.0 };
    let way = if dir < 0 { "back: the next beats come later" } else { "ahead: the next beats come sooner" };
    m.status = format!("Nudged {ms:.0} ms {way}; still {bpm:.1} BPM");
}

/// What help says of the controls that do something else on the tempo screen.
pub(super) fn explain(m: &Model, c: Control) -> Option<(String, String)> {
    if !m.tempo.screen || m.overlay.is_some() {
        return None;
    }
    let job = match (c, m.shift()) {
        (Control::OctaveDown, false) => "moves the beat back a twenty-fourth; the tempo stays",
        (Control::OctaveUp, false) => "moves the beat ahead a twenty-fourth; the tempo stays",
        (Control::OctaveDown | Control::OctaveUp, true) => "moves the beat a quarter as far, for lining up by ear",
        (Control::Tempo, _) => "tap it in time to set the tempo",
        _ => return None,
    };
    let name = match c {
        Control::OctaveDown => "<<".into(),
        Control::OctaveUp => ">>".into(),
        _ => c.label(),
    };
    Some((if m.shift() { format!("SHIFT + {name}") } else { name }, job.into()))
}
