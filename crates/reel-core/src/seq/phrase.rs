//! What a sequencer plays and how: the kinds, their settings and the note values they step on.

use super::line::{DIVIDERS, Line};
use super::pairs::Pairs;
use super::tumble::Tumble;

pub const MAX_NOTES: usize = 128;
pub const STEPS: usize = 16;
/// Notes one step of the grid can hold.
pub const CHORD: usize = 4;
/// A rest in the note loop, or an empty place in a step.
pub const REST: u8 = 255;
/// The key that plays a sequence as it was entered.
pub const ROOT: u8 = 60;
/// The note loop's triggers: on how many of how many steps it moves to its next note.
pub const TRIGGERS: [(u32, u32); 8] = [(1, 1), (1, 2), (3, 4), (2, 3), (3, 8), (5, 8), (1, 4), (5, 16)];
/// Note values: name and length in sixteenths.
pub const NOTE_VALUES: [(&str, f64); 6] =
    [("1/4", 4.0), ("1/8", 2.0), ("1/8 triplet", 4.0 / 3.0), ("1/16", 1.0), ("1/16 triplet", 2.0 / 3.0), ("1/32", 0.5)];
/// The sixteenth, the note value every sequence starts on.
pub const SIXTEENTH: u8 = 3;
/// Keys the arpeggiator plays from at once.
pub const ARP_KEYS: usize = 16;
/// The longest arpeggiator pass: every key over four octaves, up and back down.
pub const ARP_MAX: usize = 2 * ARP_KEYS * 4;
/// Notes the note latch keeps at once.
pub const LATCHED: usize = 8;
/// The longest arpeggiator note, in MIDI clocks (24 to the beat).
pub const MAX_GATE: u8 = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SeqKind {
    #[default]
    NoteLoop,
    Steps,
    Arp,
    Latch,
    /// A loop on every white key, two playing together.
    Pairs,
    /// A drawn line, its height the pitch.
    Line,
    /// Notes bouncing in a turning container.
    Bounce,
}

impl SeqKind {
    /// New kinds go at the end.
    pub const ALL: [SeqKind; 7] = [
        SeqKind::NoteLoop,
        SeqKind::Steps,
        SeqKind::Arp,
        SeqKind::Latch,
        SeqKind::Pairs,
        SeqKind::Line,
        SeqKind::Bounce,
    ];

    /// Permanent id in saved settings.
    pub fn id(self) -> &'static str {
        match self {
            SeqKind::NoteLoop => "loop",
            SeqKind::Steps => "steps",
            SeqKind::Arp => "arp",
            SeqKind::Latch => "latch",
            SeqKind::Pairs => "pairs",
            SeqKind::Line => "line",
            SeqKind::Bounce => "bounce",
        }
    }

    /// The note loop and the step grid, which share `Phrase::swing` and `Phrase::hold`.
    pub fn stores_notes(self) -> bool {
        matches!(self, SeqKind::NoteLoop | SeqKind::Steps)
    }

    /// SHIFT and the keys enter notes.
    pub fn takes_entry(self) -> bool {
        self.stores_notes() || self == SeqKind::Pairs
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Forward,
    Reverse,
    /// Forward then back again (the step grid).
    Cycle,
    /// Any next note (the note loop).
    Random,
}

impl Direction {
    pub const ALL: [Direction; 4] = [Direction::Forward, Direction::Reverse, Direction::Cycle, Direction::Random];

    pub fn name(self) -> &'static str {
        match self {
            Direction::Forward => "forward",
            Direction::Reverse => "reverse",
            Direction::Cycle => "back and forth",
            Direction::Random => "random",
        }
    }
}

/// When the arpeggiator starts again from its first note.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArpTrigger {
    /// Runs on from wherever it is; keys only change the notes.
    #[default]
    Free,
    /// Plays the notes once from a new chord, then waits.
    Once,
    /// Starts again at every key pressed.
    EachKey,
    /// Starts again when a key goes down with none held.
    NewChord,
    /// No clock: every key pressed plays the next note.
    KeySteps,
}

impl ArpTrigger {
    pub const ALL: [ArpTrigger; 5] =
        [ArpTrigger::Free, ArpTrigger::Once, ArpTrigger::EachKey, ArpTrigger::NewChord, ArpTrigger::KeySteps];

    pub fn name(self) -> &'static str {
        match self {
            ArpTrigger::Free => "free",
            ArpTrigger::Once => "once",
            ArpTrigger::EachKey => "each key",
            ArpTrigger::NewChord => "new chord",
            ArpTrigger::KeySteps => "key steps",
        }
    }
}

/// The order the arpeggiator plays the keys in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArpOrder {
    #[default]
    Up,
    Down,
    /// Up, then down without repeating the top and bottom notes.
    UpDown,
    /// In the order the keys went down.
    AsPlayed,
    Random,
    /// Every key together, an octave higher each step up to the octave range.
    Chord,
}

impl ArpOrder {
    pub const ALL: [ArpOrder; 6] =
        [ArpOrder::Up, ArpOrder::Down, ArpOrder::UpDown, ArpOrder::AsPlayed, ArpOrder::Random, ArpOrder::Chord];

    pub fn name(self) -> &'static str {
        match self {
            ArpOrder::Up => "up",
            ArpOrder::Down => "down",
            ArpOrder::UpDown => "up and down",
            ArpOrder::AsPlayed => "as played",
            ArpOrder::Random => "random",
            ArpOrder::Chord => "chord",
        }
    }
}

/// Steps the arpeggiator leaves out: none, a rest on every nth step (the notes wait), or every
/// nth note passed over (the notes go on without it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gaps {
    #[default]
    None,
    Rest(u8),
    Skip(u8),
}

impl Gaps {
    pub const ALL: [Gaps; 7] =
        [Gaps::None, Gaps::Rest(2), Gaps::Rest(3), Gaps::Rest(4), Gaps::Skip(2), Gaps::Skip(3), Gaps::Skip(4)];

    pub fn name(self) -> String {
        match self {
            Gaps::None => "none".into(),
            Gaps::Rest(n) => format!("rest 1 in {n}"),
            Gaps::Skip(n) => format!("skip 1 in {n}"),
        }
    }

    /// Whether step `step` (counted from 0) is the one left out.
    pub fn hits(self, step: u64) -> bool {
        match self {
            Gaps::None => false,
            Gaps::Rest(n) | Gaps::Skip(n) => (step + 1).is_multiple_of(n.max(1) as u64),
        }
    }
}

/// The arpeggiator's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arp {
    /// Index into `NOTE_VALUES`.
    pub value: u8,
    pub trigger: ArpTrigger,
    pub order: ArpOrder,
    pub hold: bool,
    /// How long each note sounds, in MIDI clocks (6 to the sixteenth), 1 to `MAX_GATE`.
    pub gate: u8,
    /// Octaves the keys are played over, 1 to 4.
    pub octaves: u8,
    pub gaps: Gaps,
    /// 0 to 1: how late every second note comes, up to half a note.
    pub swing: f32,
}

impl Default for Arp {
    fn default() -> Arp {
        Arp {
            value: SIXTEENTH,
            trigger: ArpTrigger::Free,
            order: ArpOrder::Up,
            hold: false,
            gate: 3,
            octaves: 1,
            gaps: Gaps::None,
            swing: 0.0,
        }
    }
}

/// One arpeggiator pass over `keys` (in the order they went down) under `a`, into `out`; its length.
pub fn arp_notes(keys: &[u8], a: &Arp, out: &mut [u8; ARP_MAX]) -> usize {
    let n = keys.len().min(ARP_KEYS);
    let mut base = [0u8; ARP_KEYS];
    base[..n].copy_from_slice(&keys[..n]);
    if a.order != ArpOrder::AsPlayed {
        base[..n].sort_unstable();
    }
    let mut up = 0;
    for o in 0..a.octaves.clamp(1, 4) as u16 {
        for k in &base[..n] {
            let v = *k as u16 + 12 * o;
            if v <= 127 {
                out[up] = v as u8;
                up += 1;
            }
        }
    }
    match a.order {
        ArpOrder::Down => {
            out[..up].reverse();
            up
        }
        ArpOrder::UpDown if up > 2 => {
            for i in 0..up - 2 {
                out[up + i] = out[up - 2 - i];
            }
            2 * up - 2
        }
        _ => up,
    }
}

/// The note latch's settings: keys from the split up stay on, keys below it play as usual.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Latch {
    /// The lowest key that latches; 0 latches every key.
    pub split: u8,
    /// One note at a time: a new key takes the place of the one latched.
    pub mono: bool,
    /// Semitones the latched notes sound away from their keys, -24 to 24.
    pub transpose: i8,
    /// On: they stay until cleared. Off: they stay while any latching key is held.
    pub hold: bool,
}

impl Default for Latch {
    fn default() -> Latch {
        Latch { split: 0, mono: false, transpose: 0, hold: true }
    }
}

/// What a sequencer plays and how.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phrase {
    pub kind: SeqKind,
    pub notes: [u8; MAX_NOTES],
    pub count: u8,
    pub steps: [[u8; CHORD]; STEPS],
    pub length: u8,
    /// 0 to 1: how late every second note comes, up to half a note.
    pub swing: f32,
    /// Index into `TRIGGERS`.
    pub trigger: u8,
    /// Where the note loop starts, for its notes and its trigger rhythm.
    pub rotate: u8,
    pub direction: Direction,
    /// Keeps playing after the key is let go.
    pub hold: bool,
    /// The swing and hold of whichever of the note loop and step grid is not `feel_of`.
    pub kept: (f32, bool),
    /// Which of the note loop and the step grid `swing` and `hold` belong to.
    pub feel_of: SeqKind,
    /// The note loop's note value, an index into `NOTE_VALUES`.
    pub value: u8,
    /// The note loop steps on with each key pressed instead of the tempo.
    pub manual: bool,
    /// The step grid's first played step.
    pub start: u8,
    pub arp: Arp,
    pub latch: Latch,
    pub pairs: Pairs,
    pub line: Line,
    pub tumble: Tumble,
}

impl Default for Phrase {
    fn default() -> Phrase {
        Phrase {
            kind: SeqKind::NoteLoop,
            notes: [REST; MAX_NOTES],
            count: 0,
            steps: [[REST; CHORD]; STEPS],
            length: STEPS as u8,
            swing: 0.0,
            trigger: 0,
            rotate: 0,
            direction: Direction::Forward,
            hold: false,
            kept: (0.0, false),
            feel_of: SeqKind::NoteLoop,
            value: SIXTEENTH,
            manual: false,
            start: 0,
            arp: Arp::default(),
            latch: Latch::default(),
            pairs: Pairs::default(),
            line: Line::default(),
            tumble: Tumble::default(),
        }
    }
}

impl Phrase {
    /// Whether a sequence is stored that can play from its start.
    pub fn has_notes(&self) -> bool {
        match self.kind {
            SeqKind::NoteLoop => self.notes[..self.count as usize].iter().any(|n| *n != REST),
            SeqKind::Steps => (0..self.length as usize).any(|i| self.step(i).iter().any(|n| *n != REST)),
            SeqKind::Line => self.line.columns.iter().any(|c| *c != 0),
            SeqKind::Arp | SeqKind::Latch | SeqKind::Pairs | SeqKind::Bounce => false,
        }
    }

    /// Whether keys go to it: it has notes, or the keys themselves are what it plays.
    pub fn ready(&self) -> bool {
        !(self.kind.stores_notes() || self.kind == SeqKind::Line) || self.has_notes()
    }

    /// Step `i` of the played section of the grid.
    pub fn step(&self, i: usize) -> [u8; CHORD] {
        self.steps[(self.start as usize + i) % STEPS]
    }

    /// The same sequence playing as `kind`: the note loop and the step grid each keep their own
    /// swing and hold.
    pub fn with_kind(mut self, kind: SeqKind) -> Phrase {
        if kind.stores_notes() && kind != self.feel_of {
            let now = (self.swing, self.hold);
            (self.swing, self.hold) = self.kept;
            self.kept = now;
            self.feel_of = kind;
        }
        self.kind = kind;
        self
    }

    /// Whether the trigger lets step `s` move the note loop on.
    pub fn triggers(&self, s: u64) -> bool {
        let (k, n) = TRIGGERS[self.trigger as usize % TRIGGERS.len()];
        let i = (s + self.rotate as u64) % n as u64;
        (i * k as u64) % (n as u64) < k as u64
    }

    /// Whether it keeps playing after the keys are let go.
    pub fn holds(&self) -> bool {
        match self.kind {
            SeqKind::Arp => self.arp.hold,
            SeqKind::Latch => self.latch.hold,
            SeqKind::Pairs => self.pairs.hold,
            SeqKind::Line => self.line.hold,
            SeqKind::Bounce => true,
            SeqKind::NoteLoop | SeqKind::Steps => self.hold,
        }
    }

    /// The length of one step, in sixteenths.
    pub fn step_len(&self) -> f64 {
        let value = match self.kind {
            SeqKind::NoteLoop => self.value,
            SeqKind::Arp => self.arp.value,
            SeqKind::Line => return DIVIDERS[self.line.speed as usize % DIVIDERS.len()].1,
            _ => SIXTEENTH,
        };
        NOTE_VALUES[value as usize % NOTE_VALUES.len()].1
    }

    pub fn swing_now(&self) -> f32 {
        match self.kind {
            SeqKind::Arp => self.arp.swing,
            SeqKind::Pairs => self.pairs.swing,
            SeqKind::NoteLoop | SeqKind::Steps => self.swing,
            SeqKind::Latch | SeqKind::Line | SeqKind::Bounce => 0.0,
        }
    }
}
