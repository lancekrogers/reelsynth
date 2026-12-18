//! What the instrument sends to a MIDI output: its notes on one channel, controllers, and a clock
//! while it keeps the beat for others. Every note is let go on the channel it was started on.

use crate::instrument::Command;
use rtrb::Producer;

/// A MIDI message; `wire` gives the bytes of it that are sent.
pub type Message = [u8; 3];

pub const CLOCK: u8 = 0xF8;
pub const START: u8 = 0xFA;
pub const CONTINUE: u8 = 0xFB;
pub const STOP: u8 = 0xFC;
pub const POSITION: u8 = 0xF2;

/// Sixteenth steps a song position can hold.
const POSITIONS: i64 = 1 << 14;
/// Clocks to a sixteenth step.
const CLOCKS: i64 = 6;
/// Frames a place may be worked out late by before it counts as the next frame.
const SLACK: f64 = 1e-5;

/// The part of `m` that goes over the wire: a clock is one byte, a program two.
pub fn wire(m: &Message) -> &[u8] {
    match m[0] {
        0xF4..=0xFF => &m[..1],
        0xC0..=0xDF | 0xF1 | 0xF3 => &m[..2],
        _ => m,
    }
}

/// Where song position 0 lies on the tape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    #[default]
    TapeStart,
    /// The loop's start, or the tape's while no loop is set.
    LoopIn,
}

/// What may be sent, and on which channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiSend {
    /// 0 to 15.
    pub channel: u8,
    pub notes: bool,
    pub clock: bool,
    /// Controllers.
    pub other: bool,
    /// The keys only send: nothing they play is heard here.
    pub remote: bool,
    pub origin: Origin,
}

impl Default for MidiSend {
    fn default() -> MidiSend {
        MidiSend { channel: 0, notes: true, clock: true, other: true, remote: false, origin: Origin::TapeStart }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiCmd {
    /// A port is open to send to, or none is.
    Port(bool),
    Set(MidiSend),
    Controller {
        number: u8,
        value: u8,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Note {
    Idle,
    /// Sounding there, on this channel.
    On(u8),
    /// Already let go by a change of settings; its own release is not sent again.
    Gone,
    /// Its release found the ring full and is tried again.
    Owed(u8),
}

pub struct MidiOut {
    ring: Option<Producer<Message>>,
    port: bool,
    pub send: MidiSend,
    notes: [Note; 128],
    owed: usize,
    clock: ClockOut,
}

impl MidiOut {
    pub fn new(ring: Option<Producer<Message>>) -> MidiOut {
        MidiOut {
            ring,
            port: true,
            send: MidiSend::default(),
            notes: [Note::Idle; 128],
            owed: 0,
            clock: ClockOut::default(),
        }
    }

    fn push(&mut self, m: Message) -> bool {
        self.port && self.ring.as_mut().is_some_and(|r| r.push(m).is_ok())
    }

    fn let_go(&mut self, note: u8, channel: u8, then: Note) {
        let sent = self.push([0x80 | channel, note, 0]);
        self.notes[note as usize] = if sent { then } else { Note::Owed(channel) };
        self.owed += usize::from(!sent);
    }

    /// Sends what `c` means to another instrument. False when it is not to be heard here.
    pub fn pass(&mut self, c: &Command) -> bool {
        let MidiSend { channel, notes, remote, .. } = self.send;
        match *c {
            Command::NoteOn { note, velocity } => {
                let n = note.min(127);
                if let Note::Owed(_) = self.notes[n as usize] {
                    self.retry();
                }
                let free = !matches!(self.notes[n as usize], Note::Owed(_));
                let velocity = (velocity * 127.0).round().clamp(1.0, 127.0) as u8;
                if notes && free && self.push([0x90 | channel, n, velocity]) {
                    self.notes[n as usize] = Note::On(channel);
                }
                !remote
            }
            Command::NoteOff { note } => {
                let n = note.min(127);
                match self.notes[n as usize] {
                    Note::On(on) => self.let_go(n, on, Note::Idle),
                    Note::Gone => self.notes[n as usize] = Note::Idle,
                    Note::Idle if notes => {
                        self.push([0x80 | channel, n, 0]);
                    }
                    Note::Idle | Note::Owed(_) => {}
                }
                true
            }
            Command::AllNotesOff => {
                if notes && self.push([0xB0 | channel, 123, 0]) {
                    self.notes = [Note::Idle; 128];
                    self.owed = 0;
                } else {
                    self.release(Note::Idle);
                }
                true
            }
            _ => true,
        }
    }

    /// Lets go of every note sent, each on its own channel.
    fn release(&mut self, then: Note) {
        for n in 0..128u8 {
            if let Note::On(on) = self.notes[n as usize] {
                self.let_go(n, on, then);
            }
        }
    }

    fn retry(&mut self) {
        for n in 0..128u8 {
            if let Note::Owed(on) = self.notes[n as usize]
                && self.push([0x80 | on, n, 0])
            {
                self.notes[n as usize] = Note::Idle;
                self.owed -= 1;
            }
        }
    }

    /// True when the notes sounding here have to stop too.
    pub fn apply(&mut self, c: MidiCmd) -> bool {
        match c {
            MidiCmd::Port(on) => {
                if !on {
                    // Another port may be reading the ring already, with one of these started.
                    self.release(Note::Gone);
                    for n in self.notes.iter_mut().filter(|n| matches!(n, Note::Owed(_))) {
                        *n = Note::Gone;
                    }
                    self.owed = 0;
                    self.clock.joined = false;
                }
                self.port = on;
                false
            }
            MidiCmd::Set(to) => {
                let to = MidiSend { channel: to.channel.min(15), ..to };
                let was = self.send;
                if to.channel != was.channel || to.remote != was.remote || !to.notes {
                    self.release(Note::Gone);
                }
                self.send = to;
                to.remote != was.remote
            }
            MidiCmd::Controller { number, value } => {
                if self.send.other {
                    self.push([0xB0 | self.send.channel, number.min(127), value.min(127)]);
                }
                false
            }
        }
    }

    /// Before each block: `leads` while this clock is the one to send, `running` while the tape
    /// or a sequencer plays, and `place` in steps from the song's origin.
    pub fn follow(&mut self, leads: bool, running: bool, place: f64) {
        if self.owed > 0 {
            self.retry();
        }
        let active = leads && running && self.port && self.send.clock && self.ring.is_some();
        if active && !self.clock.active {
            self.clock.start(place);
        }
        if !active && self.clock.joined {
            self.push([STOP, 0, 0]);
            self.clock.joined = false;
        }
        self.clock.active = active;
    }

    /// Sends the clocks due in the next `n` frames at `per_frame` steps a frame.
    pub fn clocks(&mut self, n: usize, per_frame: f64) {
        if !self.clock.active {
            return;
        }
        self.clock.set_speed(per_frame);
        while self.clock.due(n) {
            let next = self.clock.next;
            self.clock.next += 1;
            if !self.clock.joined {
                if next % CLOCKS != 0 {
                    continue;
                }
                let at = (next / CLOCKS).rem_euclid(POSITIONS);
                if at == 0 {
                    self.push([START, 0, 0]);
                } else {
                    self.push([POSITION, (at & 0x7F) as u8, (at >> 7) as u8]);
                    self.push([CONTINUE, 0, 0]);
                }
                self.clock.joined = true;
            }
            self.push([CLOCK, 0, 0]);
        }
        self.clock.frames += n as u64;
    }

    /// Moves the clocks to come by `steps`, sooner when positive.
    pub fn nudge(&mut self, steps: f64) {
        self.clock.anchor += steps;
    }
}

/// The clocks, counted in whole frames from the last change of tempo so their places do not
/// depend on the block size or drift.
#[derive(Default)]
struct ClockOut {
    active: bool,
    /// The start or continue has been sent; it waits for a sixteenth of the song.
    joined: bool,
    /// Steps at the last change of tempo, and the frames since.
    anchor: f64,
    frames: u64,
    per_frame: f64,
    next: i64,
}

impl ClockOut {
    fn start(&mut self, place: f64) {
        (self.anchor, self.frames, self.joined) = (place, 0, false);
        self.next = ((place * CLOCKS as f64 - 1e-6).ceil() as i64).max(0);
    }

    fn set_speed(&mut self, per_frame: f64) {
        if per_frame != self.per_frame {
            self.anchor += self.frames as f64 * self.per_frame;
            self.frames = 0;
            self.per_frame = per_frame;
        }
    }

    fn due(&self, n: usize) -> bool {
        let ahead = self.next as f64 / CLOCKS as f64 - self.anchor;
        self.per_frame > 0.0 && (ahead / self.per_frame - SLACK).ceil() < (self.frames + n as u64) as f64
    }
}
