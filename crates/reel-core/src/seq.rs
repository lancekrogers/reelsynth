//! The sequencers, run in the audio callback: a note loop that repeats the notes entered and a
//! sixteen-step grid. Both step on sixteenth notes of the tempo and are transposed by the key
//! that plays them.

use crate::instrument::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};

pub const MAX_NOTES: usize = 128;
pub const STEPS: usize = 16;
/// Notes one step of the grid can hold.
pub const CHORD: usize = 4;
/// A rest in the note loop, or an empty place in a step.
pub const REST: u8 = 255;
/// The key that plays a sequence as it was entered.
pub const ROOT: u8 = 60;
/// Steps per beat: sixteenth notes.
pub const STEPS_PER_BEAT: f64 = 4.0;
/// MIDI clock pulses per step (24 per beat).
pub const PULSES_PER_STEP: f64 = 6.0;
/// How long a note sounds, in steps.
const GATE: f64 = 0.5;
/// The note loop's triggers: on how many of how many steps it moves to its next note.
pub const TRIGGERS: [(u32, u32); 8] = [(1, 1), (1, 2), (3, 4), (2, 3), (3, 8), (5, 8), (1, 4), (5, 16)];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SeqKind {
    #[default]
    NoteLoop,
    Steps,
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

/// What a sequencer plays and how.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phrase {
    pub kind: SeqKind,
    pub notes: [u8; MAX_NOTES],
    pub count: u8,
    pub steps: [[u8; CHORD]; STEPS],
    pub length: u8,
    /// 0 to 1: how late every second sixteenth comes, up to half a step.
    pub swing: f32,
    /// Index into `TRIGGERS`.
    pub trigger: u8,
    pub rotate: u8,
    pub direction: Direction,
    /// Keeps playing after the key is let go.
    pub hold: bool,
    /// The other kind's swing and hold, put back when it is chosen again.
    pub kept: (f32, bool),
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
        }
    }
}

impl Phrase {
    /// Whether there is anything to play.
    pub fn has_notes(&self) -> bool {
        match self.kind {
            SeqKind::NoteLoop => self.notes[..self.count as usize].iter().any(|n| *n != REST),
            SeqKind::Steps => self.steps[..self.length as usize].iter().any(|s| s.iter().any(|n| *n != REST)),
        }
    }

    /// The same sequence playing as `kind`: each kind keeps its own swing and hold.
    pub fn with_kind(mut self, kind: SeqKind) -> Phrase {
        if kind != self.kind {
            let now = (self.swing, self.hold);
            (self.swing, self.hold) = self.kept;
            self.kept = now;
            self.kind = kind;
        }
        self
    }

    /// Whether the trigger lets step `s` move the note loop on.
    pub fn triggers(&self, s: u64) -> bool {
        let (k, n) = TRIGGERS[self.trigger as usize % TRIGGERS.len()];
        let i = (s + self.rotate as u64) % n as u64;
        (i * k as u64) % (n as u64) < k as u64
    }
}

/// What the panel reads back from the callback.
#[derive(Debug, Default)]
pub struct SeqShared {
    /// The note or step playing, or -1.
    pub at: AtomicI32,
    pub playing: AtomicBool,
    /// The tempo in use, as `f64` bits (it follows MIDI clock and the tape when asked to).
    pub bpm: AtomicU64,
    /// Beats counted since the clock started, for the metronome light.
    pub beats: AtomicU64,
}

impl SeqShared {
    pub fn new() -> Arc<SeqShared> {
        let s = SeqShared::default();
        s.at.store(-1, Ordering::Relaxed);
        s.bpm.store(120f64.to_bits(), Ordering::Relaxed);
        Arc::new(s)
    }

    pub fn bpm(&self) -> f64 {
        f64::from_bits(self.bpm.load(Ordering::Relaxed))
    }

    pub fn at(&self) -> Option<usize> {
        usize::try_from(self.at.load(Ordering::Relaxed)).ok()
    }
}

const MAX_SOUNDING: usize = 16;

/// A command to the sequencer or the clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SeqCmd {
    Phrase(Phrase),
    /// Keys go to the sequencer while it is on and has notes.
    Arm(bool),
    /// Notes are being entered: keys play the sound as usual.
    Entry(bool),
    /// Plays from the start, transposed by this key, until stopped.
    Start(u8),
    Stop,
    Tempo {
        bpm: f64,
        follows_tape: bool,
        midi_clock: bool,
        metronome: f32,
    },
    /// A MIDI clock pulse, 24 to the beat.
    Pulse,
    ClockStart,
    ClockContinue,
    ClockStop,
    /// Moves the beat this many MIDI clocks.
    Nudge(i8),
}

/// The sequencer the callback runs.
pub struct Sequencer {
    phrase: Phrase,
    armed: bool,
    entry: bool,
    playing: bool,
    latched: bool,
    held: [u8; 8],
    held_n: usize,
    root: u8,
    /// Steps since it started, with the fraction of the one under way.
    phase: f64,
    /// The next step to start, counted from 0.
    next: u64,
    index: usize,
    backwards: bool,
    sounding: [(u8, f64); MAX_SOUNDING],
    sounding_n: usize,
    rng: u32,
    shared: Option<Arc<SeqShared>>,
    /// Steps move only with MIDI clock: the first note waits for the first clock.
    clocked: bool,
    /// Every key was let go; it stops at the next block unless a key comes first (a slide).
    stop_pending: bool,
    /// Where a MIDI stop left it, for a MIDI continue.
    paused: Option<Paused>,
}

#[derive(Clone, Copy, Debug)]
struct Paused {
    latched: bool,
    root: u8,
    phase: f64,
    next: u64,
    index: usize,
    backwards: bool,
}

impl Default for Sequencer {
    fn default() -> Sequencer {
        Sequencer::new()
    }
}

impl Sequencer {
    pub fn new() -> Sequencer {
        Sequencer {
            phrase: Phrase::default(),
            armed: false,
            entry: false,
            playing: false,
            latched: false,
            held: [0; 8],
            held_n: 0,
            root: ROOT,
            phase: 0.0,
            next: 0,
            index: 0,
            backwards: false,
            sounding: [(0, 0.0); MAX_SOUNDING],
            sounding_n: 0,
            rng: 0x2545_f491,
            shared: None,
            clocked: false,
            stop_pending: false,
            paused: None,
        }
    }

    pub fn share(&mut self, shared: Arc<SeqShared>) {
        self.shared = Some(shared);
    }

    /// Started on MIDI clock and waiting for the clock that plays its first note.
    pub fn waiting(&self) -> bool {
        self.playing && self.clocked && self.next == 0
    }

    pub fn set_clocked(&mut self, on: bool) {
        self.clocked = on;
    }

    /// Ends a stop left pending by the last key let go.
    pub fn settle(&mut self, out: &mut impl FnMut(Command)) {
        if std::mem::take(&mut self.stop_pending) {
            self.stop(out);
        }
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn phrase(&self) -> &Phrase {
        &self.phrase
    }

    /// Whether keys go to the sequencer rather than straight to the sound.
    pub fn takes_keys(&self) -> bool {
        self.armed && !self.entry && self.phrase.has_notes()
    }

    pub fn set_phrase(&mut self, p: Phrase, out: &mut impl FnMut(Command)) {
        let kind_changed = p.kind != self.phrase.kind;
        self.phrase = p;
        if kind_changed || !p.has_notes() {
            self.stop(out);
        }
        if !p.hold && !self.latched && self.held_n == 0 && self.playing {
            self.stop(out);
        }
    }

    pub fn arm(&mut self, on: bool, out: &mut impl FnMut(Command)) {
        self.armed = on;
        if !on {
            self.stop(out);
            self.held_n = 0;
        }
    }

    pub fn set_entry(&mut self, on: bool) {
        self.entry = on;
    }

    /// Starts from the first note, transposed by `root`, and keeps playing until stopped.
    pub fn start_latched(&mut self, root: u8, out: &mut impl FnMut(Command)) {
        if !self.phrase.has_notes() {
            return;
        }
        self.root = root;
        self.latched = true;
        self.begin(out);
    }

    fn begin(&mut self, out: &mut impl FnMut(Command)) {
        self.paused = None;
        self.release_all(out);
        self.playing = true;
        self.phase = 0.0;
        self.next = 0;
        self.backwards = false;
        self.index = self.first_index();
        self.stop_pending = false;
        if !self.clocked {
            self.fire(out);
        }
    }

    fn first_index(&self) -> usize {
        let n = self.len().max(1);
        let rot = self.phrase.rotate as usize % n;
        match self.phrase.direction {
            Direction::Reverse => (n - 1 + n - rot) % n,
            _ => rot % n,
        }
    }

    fn len(&self) -> usize {
        match self.phrase.kind {
            SeqKind::NoteLoop => self.phrase.count as usize,
            SeqKind::Steps => self.phrase.length.clamp(1, STEPS as u8) as usize,
        }
    }

    pub fn stop(&mut self, out: &mut impl FnMut(Command)) {
        self.paused = None;
        self.playing = false;
        self.stop_pending = false;
        self.latched = false;
        self.release_all(out);
        if let Some(s) = &self.shared {
            s.at.store(-1, Ordering::Relaxed);
            s.playing.store(false, Ordering::Relaxed);
        }
    }

    fn release_all(&mut self, out: &mut impl FnMut(Command)) {
        for (note, _) in &self.sounding[..self.sounding_n] {
            out(Command::NoteOff { note: *note });
        }
        self.sounding_n = 0;
    }

    /// Whether `note` is a key the sequencer was given.
    pub fn holds(&self, note: u8) -> bool {
        self.held[..self.held_n].contains(&note)
    }

    /// Stops, remembering where, so `resume` goes on from the next step.
    pub fn pause(&mut self, out: &mut impl FnMut(Command)) {
        if !self.playing {
            return;
        }
        let at = Paused {
            latched: self.latched,
            root: self.root,
            phase: self.phase,
            next: self.next,
            index: self.index,
            backwards: self.backwards,
        };
        self.stop(out);
        self.paused = Some(at);
    }

    /// Goes on from where `pause` left it; false when nothing was paused.
    pub fn resume(&mut self) -> bool {
        let Some(p) = self.paused.take() else { return false };
        if !self.phrase.has_notes() {
            return false;
        }
        self.latched = p.latched;
        self.root = p.root;
        self.phase = p.phase;
        self.next = p.next;
        self.index = p.index.min(self.len().saturating_sub(1));
        self.backwards = p.backwards;
        self.playing = true;
        self.stop_pending = false;
        true
    }

    /// Plays again from the first note if playing.
    pub fn restart(&mut self, out: &mut impl FnMut(Command)) {
        if self.playing {
            self.begin(out);
        }
    }

    /// A key pressed or let go while the sequencer takes the keys.
    pub fn key(&mut self, note: u8, down: bool, out: &mut impl FnMut(Command)) {
        if down {
            if self.held_n < self.held.len() && !self.held[..self.held_n].contains(&note) {
                self.held[self.held_n] = note;
                self.held_n += 1;
            }
            self.root = note;
            self.stop_pending = false;
            if !self.playing {
                self.begin(out);
            }
            return;
        }
        if let Some(i) = self.held[..self.held_n].iter().position(|n| *n == note) {
            self.held.copy_within(i + 1..self.held_n, i);
            self.held_n -= 1;
        }
        if self.held_n > 0 {
            self.root = self.held[self.held_n - 1];
        } else if self.playing && !self.latched && !self.phrase.hold {
            self.stop_pending = true;
        }
    }

    fn onset(&self, step: u64) -> f64 {
        let swing = if step % 2 == 1 { 0.5 * self.phrase.swing.clamp(0.0, 1.0) as f64 } else { 0.0 };
        step as f64 + swing
    }

    /// Steps until the next note starts or ends.
    pub fn until_next(&self) -> f64 {
        if !self.playing {
            return f64::INFINITY;
        }
        let mut t = self.onset(self.next) - self.phase;
        for (_, off) in &self.sounding[..self.sounding_n] {
            t = t.min(off - self.phase);
        }
        t.max(0.0)
    }

    /// Moves on by `steps`, starting and ending notes on the way.
    pub fn advance(&mut self, steps: f64, out: &mut impl FnMut(Command)) {
        if !self.playing {
            return;
        }
        let end = self.phase + steps;
        loop {
            let next_on = self.onset(self.next);
            let next_off = self.sounding[..self.sounding_n].iter().map(|s| s.1).fold(f64::INFINITY, f64::min);
            let at = next_on.min(next_off);
            if at > end + 1e-9 {
                break;
            }
            self.phase = at.max(self.phase);
            self.end_notes(out);
            if next_on <= self.phase + 1e-9 {
                self.fire(out);
            }
        }
        self.phase = end;
    }

    fn end_notes(&mut self, out: &mut impl FnMut(Command)) {
        let mut i = 0;
        while i < self.sounding_n {
            if self.sounding[i].1 <= self.phase + 1e-9 {
                out(Command::NoteOff { note: self.sounding[i].0 });
                self.sounding[i] = self.sounding[self.sounding_n - 1];
                self.sounding_n -= 1;
            } else {
                i += 1;
            }
        }
    }

    fn play(&mut self, note: u8, out: &mut impl FnMut(Command)) {
        if note == REST {
            return;
        }
        let n = note as i32 + self.root as i32 - ROOT as i32;
        if !(0..=127).contains(&n) {
            return;
        }
        let note = n as u8;
        if let Some(i) = self.sounding[..self.sounding_n].iter().position(|s| s.0 == note) {
            out(Command::NoteOff { note });
            self.sounding[i] = self.sounding[self.sounding_n - 1];
            self.sounding_n -= 1;
        }
        if self.sounding_n == MAX_SOUNDING {
            return;
        }
        out(Command::NoteOn { note, velocity: 1.0 });
        self.sounding[self.sounding_n] = (note, self.phase + GATE);
        self.sounding_n += 1;
    }

    fn fire(&mut self, out: &mut impl FnMut(Command)) {
        let step = self.next;
        self.next += 1;
        let len = self.len();
        if len == 0 {
            return;
        }
        let at = match self.phrase.kind {
            SeqKind::NoteLoop => {
                if !self.phrase.triggers(step) {
                    return;
                }
                let at = self.index.min(len - 1);
                self.play(self.phrase.notes[at], out);
                at
            }
            SeqKind::Steps => {
                let at = self.index.min(len - 1);
                for n in self.phrase.steps[at] {
                    self.play(n, out);
                }
                at
            }
        };
        if let Some(s) = &self.shared {
            s.at.store(at as i32, Ordering::Relaxed);
            s.playing.store(true, Ordering::Relaxed);
        }
        self.index = self.step_on(at, len);
    }

    fn step_on(&mut self, at: usize, len: usize) -> usize {
        match self.phrase.direction {
            Direction::Forward => (at + 1) % len,
            Direction::Reverse => (at + len - 1) % len,
            Direction::Random => {
                self.rng ^= self.rng << 13;
                self.rng ^= self.rng >> 17;
                self.rng ^= self.rng << 5;
                self.rng as usize % len
            }
            Direction::Cycle if len == 1 => 0,
            Direction::Cycle => {
                if self.backwards && at == 0 {
                    self.backwards = false;
                } else if !self.backwards && at + 1 == len {
                    self.backwards = true;
                }
                if self.backwards { at - 1 } else { at + 1 }
            }
        }
    }
}
