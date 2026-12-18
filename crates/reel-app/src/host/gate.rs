//! What happens to each message from the MIDI input, on the MIDI thread: whether it is played,
//! what the panel is told, and a copy for the monitor. Nothing here allocates or waits.

use super::{ignored_note, midi_command, on_channel};
use reel_audio::MidiEvent;
use reel_core::Command;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};

/// Messages kept for the monitor until the panel takes them.
pub const HEARD_ROOM: usize = 1024;

/// Which kinds of message get through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kinds {
    pub clock: bool,
    pub notes: bool,
    /// Controllers, pitch bend and the rest.
    pub other: bool,
}

impl Default for Kinds {
    fn default() -> Kinds {
        Kinds { clock: true, notes: true, other: true }
    }
}

/// A message as the monitor shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heard {
    /// When the system says it arrived, in microseconds from a start of its own choosing.
    pub micros: u64,
    pub event: MidiEvent,
    /// It was played; false when the channel or a filter kept it out.
    pub played: bool,
}

/// What arrived since the last look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arrived {
    pub heard: Vec<Heard>,
    /// Clocks, which are only counted.
    pub clocks: u64,
    /// Messages the monitor had no room for; they were played all the same.
    pub missed: u32,
}

/// Shared by the MIDI thread and the panel's side.
pub struct Gate {
    kinds: AtomicU8,
    /// The keys down on the MIDI input, a bit for each note of each channel.
    held: [AtomicU64; 32],
    /// One more than the channel of the last note the chosen channel kept out; 0 for none.
    ignored: AtomicU8,
    clocks: AtomicU64,
    missed: AtomicU32,
}

impl Default for Gate {
    fn default() -> Gate {
        let g = Gate {
            kinds: AtomicU8::new(0),
            held: [const { AtomicU64::new(0) }; 32],
            ignored: AtomicU8::new(0),
            clocks: AtomicU64::new(0),
            missed: AtomicU32::new(0),
        };
        g.let_in(Kinds::default());
        g
    }
}

/// The monitor's end.
pub struct Ear {
    pub gate: Arc<Gate>,
    heard: Consumer<Heard>,
}

impl Ear {
    pub fn new(gate: Arc<Gate>) -> (Producer<Heard>, Ear) {
        let (tx, heard) = RingBuffer::new(HEARD_ROOM);
        (tx, Ear { gate, heard })
    }

    pub fn take(&mut self) -> Arrived {
        let heard = std::iter::from_fn(|| self.heard.pop().ok()).collect();
        Arrived { heard, clocks: self.gate.clocks.swap(0, Relaxed), missed: self.gate.missed.swap(0, Relaxed) }
    }
}

impl Gate {
    pub fn let_in(&self, k: Kinds) {
        self.kinds.store(k.clock as u8 | (k.notes as u8) << 1 | (k.other as u8) << 2, Relaxed);
    }

    fn kinds(&self) -> Kinds {
        let k = self.kinds.load(Relaxed);
        Kinds { clock: k & 1 != 0, notes: k & 2 != 0, other: k & 4 != 0 }
    }

    fn held(&self, channel: u8, note: u8) -> (&AtomicU64, u64) {
        let i = (channel as usize % 16) * 2 + note as usize / 64 % 2;
        (&self.held[i], 1 << (note % 64))
    }

    /// Whether `e` is played. A note that got in gets out again, whatever was changed meanwhile.
    fn passes(&self, channel: Option<u8>, e: &MidiEvent) -> bool {
        let k = self.kinds();
        match *e {
            MidiEvent::Clock
            | MidiEvent::Start
            | MidiEvent::Continue
            | MidiEvent::Stop
            | MidiEvent::SongPosition(_) => k.clock,
            MidiEvent::NoteOn { channel: c, note, .. } => {
                let ok = k.notes && on_channel(e, channel);
                if ok {
                    let (word, bit) = self.held(c, note);
                    word.fetch_or(bit, Relaxed);
                }
                ok
            }
            MidiEvent::NoteOff { channel: c, note } => {
                let (word, bit) = self.held(c, note);
                word.fetch_and(!bit, Relaxed) & bit != 0 || k.notes && on_channel(e, channel)
            }
            _ => k.other && on_channel(e, channel),
        }
    }

    /// Takes one message: plays it through `play`, copies it to `heard`, and returns whether the
    /// panel is to know of it.
    pub fn hear(
        &self,
        channel: Option<u8>,
        micros: u64,
        e: MidiEvent,
        heard: &mut Producer<Heard>,
        play: impl FnOnce(Command),
    ) -> bool {
        let played = self.passes(channel, &e);
        if e == MidiEvent::Clock {
            self.clocks.fetch_add(1, Relaxed);
        } else if heard.push(Heard { micros, event: e, played }).is_err() {
            self.missed.fetch_add(1, Relaxed);
        }
        if !played {
            if let Some(c) = ignored_note(&e).filter(|_| !on_channel(&e, channel)) {
                self.ignored.store(c + 1, Relaxed);
            }
            return false;
        }
        if let Some(c) = midi_command(e) {
            play(c);
        }
        !matches!(
            e,
            MidiEvent::Clock | MidiEvent::Start | MidiEvent::Continue | MidiEvent::Stop | MidiEvent::SongPosition(_)
        )
    }

    pub fn take_ignored(&self) -> Option<u8> {
        self.ignored.swap(0, Relaxed).checked_sub(1)
    }

    /// Lets go of every key still down, as when the input closes under it.
    pub fn release(&self, mut play: impl FnMut(Command)) {
        for (i, word) in self.held.iter().enumerate() {
            let mut bits = word.swap(0, Relaxed);
            while bits != 0 {
                play(Command::NoteOff { note: (i % 2 * 64) as u8 + bits.trailing_zeros() as u8 });
                bits &= bits - 1;
            }
        }
    }
}
