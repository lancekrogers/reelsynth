//! The MIDI monitor: the newest messages the MIDI input heard, in words. A wheel or knob being
//! turned takes one line that follows it, so what else arrives stays readable.

use super::model::{Model, note_name};
use crate::host::Heard;
use reel_audio::MidiEvent;
use std::collections::VecDeque;

const KEPT: usize = 64;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Monitor {
    lines: VecDeque<Line>,
    /// Nothing new is listed while this is on; it is only counted.
    pub hold: bool,
    waiting: u32,
    clocks: u64,
    missed: u32,
}

#[derive(Clone, Debug, PartialEq)]
struct Line {
    heard: Heard,
    times: u32,
}

/// One line as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub what: String,
    pub channel: String,
    pub value: String,
    pub time: String,
    /// The channel or a filter kept it out.
    pub kept_out: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MonitorView {
    /// The newest last.
    pub lines: Vec<Shown>,
    pub foot: String,
    pub hold: bool,
}

/// Messages that only say where a wheel, knob or finger now is.
fn follows(a: &MidiEvent, b: &MidiEvent) -> bool {
    use MidiEvent::*;
    match (a, b) {
        (PitchBend { channel: a, .. }, PitchBend { channel: b, .. })
        | (Pressure { channel: a, .. }, Pressure { channel: b, .. }) => a == b,
        (ControlChange { channel: a, controller: m, .. }, ControlChange { channel: b, controller: n, .. })
        | (KeyPressure { channel: a, note: m, .. }, KeyPressure { channel: b, note: n, .. }) => a == b && m == n,
        _ => false,
    }
}

impl Monitor {
    pub(super) fn add(&mut self, arrived: crate::host::Arrived) {
        self.clocks += arrived.clocks;
        self.missed = self.missed.saturating_add(arrived.missed);
        if self.hold {
            self.waiting = self.waiting.saturating_add(arrived.heard.len() as u32);
            return;
        }
        for heard in arrived.heard {
            match self.lines.back_mut().filter(|l| follows(&l.heard.event, &heard.event)) {
                Some(l) => *l = Line { heard, times: l.times.saturating_add(1) },
                None => {
                    if self.lines.len() == KEPT {
                        self.lines.pop_front();
                    }
                    self.lines.push_back(Line { heard, times: 1 });
                }
            }
        }
    }

    pub(super) fn set_hold(&mut self, on: bool) {
        self.hold = on;
        self.waiting = 0;
    }
}

fn words(e: &MidiEvent) -> (String, Option<u8>, String) {
    let note = |n: u8, v: u8| format!("{} {v}", note_name(n as i32));
    match *e {
        MidiEvent::NoteOn { channel, note: n, velocity } => ("note on".into(), Some(channel), note(n, velocity)),
        MidiEvent::NoteOff { channel, note: n } => ("note off".into(), Some(channel), note_name(n as i32)),
        MidiEvent::ControlChange { channel, controller, value } => {
            (format!("CC {controller}"), Some(channel), value.to_string())
        }
        MidiEvent::PitchBend { channel, value } => ("bend".into(), Some(channel), format!("{}", value as i32 - 8192)),
        MidiEvent::Program { channel, program } => ("program".into(), Some(channel), program.to_string()),
        MidiEvent::Pressure { channel, value } => ("pressure".into(), Some(channel), value.to_string()),
        MidiEvent::KeyPressure { channel, note: n, value } => ("press".into(), Some(channel), note(n, value)),
        MidiEvent::Clock => ("clock".into(), None, String::new()),
        MidiEvent::Start => ("start".into(), None, String::new()),
        MidiEvent::Continue => ("continue".into(), None, String::new()),
        MidiEvent::Stop => ("stop".into(), None, String::new()),
        MidiEvent::SongPosition(p) => ("position".into(), None, p.to_string()),
    }
}

pub(super) fn view(m: &Model) -> MonitorView {
    let o = &m.com.monitor;
    let from = m.settings.get("midi.label").map(super::settings_page::port_name).unwrap_or_default();
    let stamps = super::midi_set::stamps(m, from);
    let lines = o.lines.iter().map(|l| {
        let (mut what, channel, value) = words(&l.heard.event);
        if l.times > 1 {
            what = format!("{what} x{}", l.times);
        }
        let s = l.heard.micros as f64 / 1e6;
        Shown {
            what,
            channel: channel.map_or(String::new(), |c| format!("{:02}", c + 1)),
            value,
            time: if stamps { format!("{:.3}", s % 1_000.0) } else { String::new() },
            kept_out: !l.heard.played,
        }
    });
    let mut foot = match &m.midi {
        None => "no MIDI input: T3".to_string(),
        Some(Err(_)) => format!("{from} is not connected"),
        Some(Ok(_)) if o.clocks > 0 => format!("{from}; {} clocks", o.clocks),
        Some(Ok(_)) => from.to_string(),
    };
    if o.hold {
        foot = format!("Held; {} more since", o.waiting);
    } else if o.missed > 0 {
        foot = format!("{foot}; {} not shown", o.missed);
    }
    MonitorView { lines: lines.collect(), foot, hold: o.hold }
}
