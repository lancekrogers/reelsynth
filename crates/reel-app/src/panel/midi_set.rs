//! The values the system screen and the settings list share: how the keys play, what is sent to
//! and let in from MIDI, and the same for each MIDI device by name.

use super::model::{Model, TouchVelocity};
use crate::host::Kinds;
use reel_core::Command;
use reel_core::midi_out::{MidiCmd, MidiSend, Origin};

pub const CENTS: i32 = 100;
pub const NOTES: i32 = 12;

/// Which way a kind of message may go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flow {
    Off,
    In,
    Out,
    #[default]
    Both,
}

impl Flow {
    pub const ALL: [Flow; 4] = [Flow::Off, Flow::In, Flow::Out, Flow::Both];

    pub fn name(self) -> &'static str {
        match self {
            Flow::Off => "off",
            Flow::In => "in",
            Flow::Out => "out",
            Flow::Both => "both",
        }
    }

    fn read(v: Option<&str>) -> Flow {
        Flow::ALL.into_iter().find(|f| Some(f.name()) == v).unwrap_or_default()
    }

    pub fn lets_in(self) -> bool {
        matches!(self, Flow::In | Flow::Both)
    }

    pub fn lets_out(self) -> bool {
        matches!(self, Flow::Out | Flow::Both)
    }

    fn step(self, d: i32) -> Flow {
        let at = Flow::ALL.iter().position(|f| *f == self).unwrap_or(0) as i32;
        Flow::ALL[(at + d).clamp(0, 3) as usize]
    }
}

/// A kind of message a filter works on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Clock,
    Notes,
    Other,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Clock, Kind::Notes, Kind::Other];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Clock => "clock",
            Kind::Notes => "notes",
            Kind::Other => "other",
        }
    }

    fn what(self) -> &'static str {
        match self {
            Kind::Clock => "clock, start, stop and song position",
            Kind::Notes => "notes",
            Kind::Other => "controllers, bend and the rest",
        }
    }
}

/// One value of the system screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Touch,
    KeyLevel,
    Cents,
    Semitones,
    OutChannel,
    InChannel,
    Filter(Kind),
    Origin,
    /// How many channels go out.
    Channels,
}

impl Item {
    /// The values only the settings list and the system screen have, in the list's order.
    pub const LISTED: [Item; 7] = [
        Item::OutChannel,
        Item::Filter(Kind::Clock),
        Item::Filter(Kind::Notes),
        Item::Filter(Kind::Other),
        Item::Origin,
        Item::Cents,
        Item::Semitones,
    ];

    /// Its name on the display.
    pub fn name(self) -> &'static str {
        match self {
            Item::Touch => "velocity",
            Item::KeyLevel => "key level",
            Item::Cents => "detune cents",
            Item::Semitones => "detune notes",
            Item::OutChannel => "channel out",
            Item::InChannel => "channel in",
            Item::Filter(k) => k.name(),
            Item::Origin => "song origin",
            Item::Channels => "channels",
        }
    }

    /// Its name in the settings list.
    pub fn label(self) -> String {
        match self {
            Item::OutChannel => "MIDI channel sent on".into(),
            Item::Filter(k) => format!("MIDI {} pass", k.name()),
            Item::Origin => "Song position counts from".into(),
            Item::Cents => "Detune, cents".into(),
            Item::Semitones => "Detune, notes".into(),
            Item::Channels => "Channels out".into(),
            _ => self.name().into(),
        }
    }

    pub fn text(self, m: &Model) -> String {
        match self {
            Item::Touch if m.touch_velocity() == TouchVelocity::Full => "off".into(),
            Item::Touch => "by place".into(),
            Item::KeyLevel => format!("{:.0}", m.key_velocity() * 100.0),
            Item::Cents => format!("{}", cents(m)),
            Item::Semitones => format!("{}", semitones(m)),
            Item::OutChannel => format!("{}", out_channel(m) + 1),
            Item::InChannel => super::settings_page::midi_channel(m).map_or("all".into(), |c| (c + 1).to_string()),
            Item::Filter(k) => filter(m, k).name().into(),
            Item::Origin if origin(m) == Origin::LoopIn => "loop".into(),
            Item::Origin => "tape".into(),
            Item::Channels => super::outs::text(m),
        }
    }

    /// Where it stands, 0 to 1.
    pub fn position(self, m: &Model) -> f32 {
        let within = |v: i32, most: i32| (v + most) as f32 / (2 * most) as f32;
        match self {
            Item::Touch => f32::from(u8::from(m.touch_velocity() != TouchVelocity::Full)),
            Item::KeyLevel => m.key_velocity(),
            Item::Cents => within(cents(m), CENTS),
            Item::Semitones => within(semitones(m), NOTES),
            Item::OutChannel => out_channel(m) as f32 / 15.0,
            Item::InChannel => super::settings_page::midi_channel(m).map_or(0.0, |c| (c + 1) as f32 / 16.0),
            Item::Filter(k) => Flow::ALL.iter().position(|f| *f == filter(m, k)).unwrap_or(0) as f32 / 3.0,
            Item::Origin => f32::from(u8::from(origin(m) == Origin::LoopIn)),
            Item::Channels => super::outs::position(m),
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Item::Touch => "off: every touch plays at full velocity; by place: higher on a key is louder",
            Item::KeyLevel => "how hard the computer's keys play",
            Item::Cents => "tunes every pitched sound in hundredths of a note; drums stay",
            Item::Semitones => "moves every pitched sound by whole notes; drums and what is sent stay",
            Item::OutChannel => "the channel notes and controllers are sent on",
            Item::InChannel => "the channel listened to",
            Item::Filter(Kind::Clock) => "which way clock, start, stop and song position may go",
            Item::Filter(Kind::Notes) => "which way notes may go",
            Item::Filter(Kind::Other) => "which way controllers and the rest may go",
            Item::Origin => "where on the tape song position 0 is, for what follows this clock",
            Item::Channels => "2: the main out; 8: each track on its own pair; 10: the main out, then the tracks",
        }
    }

    pub fn turn(self, m: &mut Model, d: i32) {
        let toggled = |on: bool, yes: &'static str| on.then_some(yes);
        match self {
            Item::Channels => return super::outs::turn(m, d),
            Item::Touch => {
                m.settings.set("touch.velocity", Some(if d > 0 { "position" } else { "full" }));
            }
            Item::KeyLevel => {
                let v = ((m.key_velocity() * 10.0).round() as i32 + d).clamp(1, 10) * 10;
                m.settings.set("keys.velocity", Some(&v.to_string()));
            }
            Item::Cents => keep(m, "detune.cents", (cents(m) + d).clamp(-CENTS, CENTS), 0),
            Item::Semitones => keep(m, "detune.notes", (semitones(m) + d).clamp(-NOTES, NOTES), 0),
            Item::OutChannel => keep(m, "midi.out_channel", (out_channel(m) as i32 + 1 + d).clamp(1, 16), 1),
            Item::InChannel => {
                let at = super::settings_page::midi_channel(m).map_or(0, |c| c as i32 + 1);
                let next = (at + d).clamp(0, 16);
                if next != at {
                    m.settings.set("midi.channel", Some(&if next == 0 { "all".into() } else { next.to_string() }));
                    super::settings_page::apply_midi(m);
                }
            }
            Item::Filter(k) => {
                let next = filter(m, k).step(d);
                m.settings.set(&format!("midi.{}", k.name()), (next != Flow::Both).then_some(next.name()));
            }
            Item::Origin => {
                m.settings.set("midi.origin", toggled(d > 0, "loop"));
            }
        }
        m.status = self.said(m);
        m.changed();
        apply(m);
    }

    fn said(self, m: &Model) -> String {
        let text = self.text(m);
        match self {
            Item::Filter(k) => {
                let way = match filter(m, k) {
                    Flow::Off => "neither sent nor let in",
                    Flow::In => "let in, not sent",
                    Flow::Out => "sent, not let in",
                    Flow::Both => "sent and let in",
                };
                let what = k.what();
                format!("MIDI {what}: {way}")
            }
            Item::Cents | Item::Semitones => {
                format!("Detune {} notes {} cents; drums stay as they are", semitones(m), cents(m))
            }
            Item::OutChannel => format!("Notes and controllers are sent on MIDI channel {text}"),
            Item::InChannel => format!("Listening to MIDI channel {text}"),
            Item::Origin => {
                format!("Song position 0 is the {}", if text == "loop" { "loop's start" } else { "tape's start" })
            }
            Item::Touch | Item::Channels => self.help().into(),
            Item::KeyLevel => format!("Computer keys play at velocity {text}"),
        }
    }
}

/// Keeps a number in the settings, and nothing while it is as it starts out.
fn keep(m: &mut Model, key: &str, v: i32, start: i32) {
    let text = v.to_string();
    m.settings.set(key, (v != start).then_some(text.as_str()));
}

fn whole(m: &Model, key: &str, start: i32, range: std::ops::RangeInclusive<i32>) -> i32 {
    m.settings.number(key).map_or(start, |v| (v as i32).clamp(*range.start(), *range.end()))
}

pub fn cents(m: &Model) -> i32 {
    whole(m, "detune.cents", 0, -CENTS..=CENTS)
}

pub fn semitones(m: &Model) -> i32 {
    whole(m, "detune.notes", 0, -NOTES..=NOTES)
}

/// The channel sent on, 0 to 15.
pub fn out_channel(m: &Model) -> u8 {
    whole(m, "midi.out_channel", 1, 1..=16) as u8 - 1
}

pub fn filter(m: &Model, k: Kind) -> Flow {
    Flow::read(m.settings.get(&format!("midi.{}", k.name())))
}

fn origin(m: &Model) -> Origin {
    if m.settings.get("midi.origin") == Some("loop") { Origin::LoopIn } else { Origin::TapeStart }
}

/// The settings kept for the device called `name`: the key they start with, if it has any.
fn device_key(m: &Model, name: &str) -> Result<String, String> {
    let mut n = 1;
    loop {
        let key = format!("midi.device.{n}");
        match m.settings.get(&key) {
            Some(have) if have == name => return Ok(key),
            Some(_) => n += 1,
            None => return Err(key),
        }
    }
}

pub fn device_filter(m: &Model, name: &str, k: Kind) -> Flow {
    let key = device_key(m, name).ok();
    Flow::read(key.and_then(|key| m.settings.get(&format!("{key}.{}", k.name()))))
}

/// Whether the monitor says when this device's messages arrived.
pub fn stamps(m: &Model, name: &str) -> bool {
    device_key(m, name).is_ok_and(|key| m.settings.get(&format!("{key}.time")) == Some("on"))
}

fn set_device(m: &mut Model, name: &str, what: &str, v: Option<&str>) {
    let key = match device_key(m, name) {
        Ok(key) => key,
        Err(key) => {
            m.settings.set(&key, Some(name));
            key
        }
    };
    m.settings.set(&format!("{key}.{what}"), v);
    m.changed();
    apply(m);
}

pub fn turn_device_filter(m: &mut Model, name: &str, k: Kind, d: i32) {
    let next = device_filter(m, name, k).step(d);
    set_device(m, name, k.name(), (next != Flow::Both).then_some(next.name()));
}

pub fn set_stamps(m: &mut Model, name: &str, on: bool) {
    set_device(m, name, "time", on.then_some("on"));
}

/// What has been told to the instrument and the MIDI input.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Told {
    kinds: Kinds,
    send: MidiSend,
    detune: f32,
    outs: reel_core::outs::Outs,
}

fn wanted(m: &Model) -> Told {
    let name = |key: &str| m.settings.get(key).map(super::settings_page::port_name).unwrap_or_default();
    let (from, to) = (name("midi.label"), name("midi.output_label"));
    let lets_in = |k| filter(m, k).lets_in() && device_filter(m, from, k).lets_in();
    let lets_out = |k| filter(m, k).lets_out() && device_filter(m, to, k).lets_out();
    Told {
        kinds: Kinds { clock: lets_in(Kind::Clock), notes: lets_in(Kind::Notes), other: lets_in(Kind::Other) },
        send: MidiSend {
            channel: out_channel(m),
            notes: lets_out(Kind::Notes),
            clock: lets_out(Kind::Clock),
            other: lets_out(Kind::Other),
            remote: super::com::controlling(m),
            origin: origin(m),
        },
        detune: semitones(m) as f32 + cents(m) as f32 / 100.0,
        outs: super::outs::wanted(m),
    }
}

/// Tells the instrument and the MIDI input what has changed since they were last told.
pub fn apply(m: &mut Model) {
    let want = wanted(m);
    let told = std::mem::replace(&mut m.com.told, want);
    if want.kinds != told.kinds {
        m.host.let_in(want.kinds);
    }
    if want.send != told.send {
        m.send(Command::Midi(MidiCmd::Set(want.send)));
    }
    if want.detune != told.detune {
        m.send(Command::Detune(want.detune));
    }
    if want.outs != told.outs {
        m.send(Command::Outs(want.outs));
    }
}

/// A newly opened output has an instrument that has been told nothing.
pub fn resend(m: &mut Model) {
    let told = Told { kinds: m.com.told.kinds, ..Told::default() };
    m.com.told = told;
    apply(m);
}
