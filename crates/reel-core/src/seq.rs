//! The sequencers, run in the audio callback: a note loop that repeats the notes entered, a
//! sixteen-step grid, an arpeggiator of the keys held, a note latch, loops on the white keys
//! played in pairs, a drawn line and notes bouncing in a container. The loop, the grid and the
//! line are transposed by the key that plays them; every note lands on its frame of the tempo.

use crate::click_sync::ClickRate;
use crate::instrument::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU64, Ordering};

mod keys;
mod line;
mod pairs;
mod phrase;
mod tumble;

pub use line::*;
pub use pairs::*;
pub use phrase::*;
pub use tumble::{BALL, BALLS, FASTEST, SHAPES, Tumble};

/// Steps per beat: sixteenth notes.
pub const STEPS_PER_BEAT: f64 = 4.0;
/// MIDI clock pulses per step (24 per beat).
pub const PULSES_PER_STEP: f64 = 6.0;
/// How long a note of the note loop and the grid sounds, in steps.
const GATE: f64 = 0.5;

/// What the panel reads back from the callback.
#[derive(Debug, Default)]
pub struct SeqShared {
    /// The note or step playing (the note itself for the arpeggiator and the bouncing notes,
    /// the steps since the start for the paired loops), or -1.
    pub at: AtomicI32,
    /// Which note of its pass the arpeggiator is playing, counted from 0, or -1.
    pub place: AtomicI32,
    pub playing: AtomicBool,
    /// The tempo in use, as `f64` bits (it follows MIDI clock and the tape when asked to).
    pub bpm: AtomicU64,
    /// Beats counted since the clock started, for the metronome light.
    pub beats: AtomicU64,
    /// The keys the arpeggiator plays from, the notes latched, the keys of the loops playing
    /// or the notes of the balls, in the order they came.
    pub keys: [AtomicU8; ARP_KEYS],
    pub keys_n: AtomicU8,
    /// Where each ball is, two `f32`, the container's corners at 1 from the middle.
    pub balls: [AtomicU64; BALLS],
    /// How far the container has turned, anticlockwise in radians, as `f64` bits.
    pub turned: AtomicU64,
}

impl SeqShared {
    pub fn new() -> Arc<SeqShared> {
        let s = SeqShared::default();
        s.at.store(-1, Ordering::Relaxed);
        s.place.store(-1, Ordering::Relaxed);
        s.bpm.store(120f64.to_bits(), Ordering::Relaxed);
        Arc::new(s)
    }

    pub fn bpm(&self) -> f64 {
        f64::from_bits(self.bpm.load(Ordering::Relaxed))
    }

    pub fn at(&self) -> Option<usize> {
        usize::try_from(self.at.load(Ordering::Relaxed)).ok()
    }

    pub fn place(&self) -> Option<usize> {
        usize::try_from(self.place.load(Ordering::Relaxed)).ok()
    }

    /// Each ball's note and where it is.
    pub fn balls(&self) -> Vec<(u8, [f32; 2])> {
        let place = |at: &AtomicU64| {
            let v = at.load(Ordering::Relaxed);
            [f32::from_bits((v >> 32) as u32), f32::from_bits(v as u32)]
        };
        self.keys().into_iter().zip(self.balls.iter().map(place)).collect()
    }

    pub fn turned(&self) -> f64 {
        f64::from_bits(self.turned.load(Ordering::Relaxed))
    }

    /// The keys the arpeggiator, the latch or the paired loops hold, or the balls' notes.
    pub fn keys(&self) -> Vec<u8> {
        let n = (self.keys_n.load(Ordering::Relaxed) as usize).min(ARP_KEYS);
        self.keys[..n].iter().map(|k| k.load(Ordering::Relaxed)).collect()
    }
}

const MAX_SOUNDING: usize = 16;

/// A command to the sequencer or the clock. The phrase goes by value: a box would be freed in
/// the audio callback.
#[allow(clippy::large_enum_variant)]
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
    /// Lets go of every latched note.
    Clear,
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
    /// Moves the beat this many MIDI clocks, with the tempo as it was: the sequencers, the click
    /// sync pulses and the rolling tape.
    Nudge(i8),
    /// As `Nudge`, in quarters of a clock.
    NudgeFine(i8),
    /// The pulse on the left of the device's output, with the sound as mono on the right.
    Click(ClickRate),
    /// The tape's speed follows the MIDI clock: 1 at the tempo set.
    TapeFollows(bool),
    /// Turns the bouncing notes' container by hand, in encoder steps.
    Spin(i8),
}

/// The sequencer the callback runs.
pub struct Sequencer {
    phrase: Phrase,
    armed: bool,
    entry: bool,
    playing: bool,
    latched: bool,
    held: [u8; ARP_KEYS],
    held_n: usize,
    root: u8,
    velocity: f32,
    /// Steps since it started, with the fraction of the one under way.
    phase: f64,
    /// The next step to start, counted from 0.
    next: u64,
    /// Where step `base_step` falls, unswung: steps are timed from here so a new note value
    /// takes over from the next step.
    base_phase: f64,
    base_step: u64,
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
    /// The arpeggiator's keys, in the order they went down.
    keys: [u8; ARP_KEYS],
    keys_n: usize,
    /// Notes the arpeggiator has played so far, and whether a single pass is over.
    pos: usize,
    once_done: bool,
    /// The latch's keys and the notes they sound.
    pinned: [(u8, u8); LATCHED],
    pinned_n: usize,
    /// The keys whose paired loops play.
    layers: [u8; 2],
    layers_n: usize,
    tumbler: tumble::Tumbler,
    /// The tick of the next hit, or how far ahead was looked for one.
    next_hit: u64,
}

#[derive(Clone, Copy, Debug)]
struct Paused {
    latched: bool,
    root: u8,
    phase: f64,
    next: u64,
    base_phase: f64,
    base_step: u64,
    index: usize,
    backwards: bool,
    pos: usize,
    layers: ([u8; 2], usize),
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
            held: [0; ARP_KEYS],
            held_n: 0,
            root: ROOT,
            velocity: 1.0,
            phase: 0.0,
            next: 0,
            base_phase: 0.0,
            base_step: 0,
            index: 0,
            backwards: false,
            sounding: [(0, 0.0); MAX_SOUNDING],
            sounding_n: 0,
            rng: 0x2545_f491,
            shared: None,
            clocked: false,
            stop_pending: false,
            paused: None,
            keys: [0; ARP_KEYS],
            keys_n: 0,
            pos: 0,
            once_done: false,
            pinned: [(0, 0); LATCHED],
            pinned_n: 0,
            layers: [0; 2],
            layers_n: 0,
            tumbler: tumble::Tumbler::new(),
            next_hit: 0,
        }
    }

    pub fn share(&mut self, shared: Arc<SeqShared>) {
        self.shared = Some(shared);
    }

    /// Started on MIDI clock and waiting for the clock that plays its first note.
    pub fn waiting(&self) -> bool {
        self.playing && self.clocked && self.next == 0 && !self.untimed()
    }

    pub fn set_clocked(&mut self, on: bool) {
        self.clocked = on;
    }

    /// At the start of a block: ends a stop left pending by the last key let go, and plays the
    /// arpeggiator's first note, from every key pressed since the last block.
    pub fn settle(&mut self, out: &mut impl FnMut(Command)) {
        if std::mem::take(&mut self.stop_pending) {
            self.stop(out);
        }
        if self.playing && self.phrase.kind == SeqKind::Arp && self.next == 0 && !self.clocked && !self.untimed() {
            self.advance(0.0, out);
        }
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn phrase(&self) -> &Phrase {
        &self.phrase
    }

    /// Whether key `note` goes to the sequencer rather than straight to the sound.
    pub fn takes(&self, note: u8) -> bool {
        self.armed
            && !self.entry
            && self.phrase.ready()
            && match self.phrase.kind {
                SeqKind::Latch => note >= self.phrase.latch.split,
                SeqKind::Pairs => loop_of(note).is_some(),
                _ => true,
            }
    }

    pub fn set_phrase(&mut self, p: Phrase, out: &mut impl FnMut(Command)) {
        let old = self.phrase;
        if p.kind != old.kind || !p.ready() || p.manual != old.manual {
            self.phrase = p;
            self.stop(out);
            return;
        }
        if self.playing && p.step_len() != old.step_len() {
            self.base_phase += (self.next - self.base_step) as f64 * old.step_len();
            self.base_step = self.next;
        }
        self.phrase = p;
        match p.kind {
            SeqKind::Latch => self.relatch(old.latch, out),
            SeqKind::Arp => {
                self.once_done &= p.arp.trigger == old.arp.trigger;
                if old.arp.hold && !p.arp.hold {
                    self.drop_keys_let_go();
                }
            }
            SeqKind::Pairs => self.relayer(),
            SeqKind::Bounce => self.look_ahead(),
            _ => {}
        }
        let by_hand = p.kind == SeqKind::NoteLoop && p.manual;
        if !p.holds() && !self.latched && self.held_n == 0 && self.playing && !by_hand {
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
        if !self.phrase.has_notes() || self.phrase.manual {
            return;
        }
        self.root = root;
        self.latched = true;
        self.begin(out);
    }

    fn begin(&mut self, out: &mut impl FnMut(Command)) {
        self.reset(out);
        if !self.clocked {
            self.fire(out);
        }
    }

    /// Playing from the first step, nothing sounding yet.
    fn reset(&mut self, out: &mut impl FnMut(Command)) {
        self.paused = None;
        self.release_all(out);
        self.playing = true;
        self.phase = 0.0;
        self.next = 0;
        self.base_phase = 0.0;
        self.base_step = 0;
        self.backwards = false;
        self.index = self.first_index();
        self.pos = 0;
        self.once_done = false;
        self.stop_pending = false;
    }

    fn first_index(&self) -> usize {
        let n = self.len().max(1);
        let rot = if self.phrase.kind == SeqKind::NoteLoop { self.phrase.rotate as usize % n } else { 0 };
        match self.phrase.direction {
            Direction::Reverse => (n - 1 + n - rot) % n,
            _ => rot % n,
        }
    }

    fn len(&self) -> usize {
        match self.phrase.kind {
            SeqKind::NoteLoop => self.phrase.count as usize,
            SeqKind::Steps => self.phrase.length.clamp(1, STEPS as u8) as usize,
            SeqKind::Arp | SeqKind::Latch | SeqKind::Pairs | SeqKind::Line | SeqKind::Bounce => 0,
        }
    }

    /// Nothing moves with the tempo: keys play each note.
    fn untimed(&self) -> bool {
        match self.phrase.kind {
            SeqKind::NoteLoop => self.phrase.manual,
            SeqKind::Arp => self.phrase.arp.trigger == ArpTrigger::KeySteps || self.once_done,
            SeqKind::Latch | SeqKind::Bounce => true,
            SeqKind::Steps | SeqKind::Pairs | SeqKind::Line => false,
        }
    }

    pub fn stop(&mut self, out: &mut impl FnMut(Command)) {
        self.paused = None;
        self.playing = false;
        self.stop_pending = false;
        self.latched = false;
        self.release_all(out);
        self.unpin_all(out);
        self.keys_n = 0;
        self.layers_n = 0;
        self.empty_container();
        self.publish_keys();
        if let Some(s) = &self.shared {
            s.at.store(-1, Ordering::Relaxed);
            s.place.store(-1, Ordering::Relaxed);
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
        if self.phrase.kind == SeqKind::Bounce {
            self.release_all(out);
            return;
        }
        if !self.playing || self.phrase.kind == SeqKind::Latch {
            return;
        }
        let at = Paused {
            latched: self.latched,
            root: self.root,
            phase: self.phase,
            next: self.next,
            base_phase: self.base_phase,
            base_step: self.base_step,
            index: self.index,
            backwards: self.backwards,
            pos: self.pos,
            layers: (self.layers, self.layers_n),
        };
        let keys = (self.keys, self.keys_n);
        self.stop(out);
        (self.keys, self.keys_n) = keys;
        self.publish_keys();
        self.paused = Some(at);
    }

    /// Goes on from where `pause` left it; false when nothing was paused.
    pub fn resume(&mut self) -> bool {
        let Some(p) = self.paused.take() else { return false };
        if !self.phrase.ready() || self.phrase.kind == SeqKind::Arp && self.keys_n == 0 {
            return false;
        }
        self.latched = p.latched;
        self.root = p.root;
        self.phase = p.phase;
        self.next = p.next;
        self.base_phase = p.base_phase;
        self.base_step = p.base_step;
        self.index = p.index.min(self.len().saturating_sub(1));
        self.backwards = p.backwards;
        self.pos = p.pos;
        (self.layers, self.layers_n) = p.layers;
        self.playing = true;
        self.stop_pending = false;
        self.publish_keys();
        true
    }

    /// Plays again from the first note if playing.
    pub fn restart(&mut self, out: &mut impl FnMut(Command)) {
        if self.playing && !self.untimed() {
            self.begin(out);
        }
    }

    /// When step `step` starts, in steps since the start; never for a sequencer the keys step.
    fn onset(&self, step: u64) -> f64 {
        if self.untimed() {
            return f64::INFINITY;
        }
        let swing = if step % 2 == 1 { 0.5 * self.phrase.swing_now().clamp(0.0, 1.0) as f64 } else { 0.0 };
        self.base_phase + ((step - self.base_step) as f64 + swing) * self.phrase.step_len()
    }

    /// How long a note sounds, in steps.
    fn gate(&self) -> f64 {
        match self.phrase.kind {
            SeqKind::Arp => self.phrase.arp.gate.clamp(1, MAX_GATE) as f64 / PULSES_PER_STEP,
            SeqKind::NoteLoop if self.phrase.manual => f64::INFINITY,
            SeqKind::Line => f64::INFINITY,
            SeqKind::Bounce => 1.0,
            _ => GATE * self.phrase.step_len(),
        }
    }

    /// Steps until the next note starts or ends.
    pub fn until_next(&self) -> f64 {
        if !self.playing {
            return f64::INFINITY;
        }
        let next = if self.phrase.kind == SeqKind::Bounce { self.hit_at() } else { self.onset(self.next) };
        let mut t = next - self.phase;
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
        if self.phrase.kind == SeqKind::Bounce {
            self.advance_balls(steps, out);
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

    /// Plays a stored note, transposed by the key that plays the sequence.
    fn play(&mut self, note: u8, out: &mut impl FnMut(Command)) {
        if note == REST {
            return;
        }
        let n = note as i32 + self.root as i32 - ROOT as i32;
        if (0..=127).contains(&n) {
            self.sound(n as u8, 1.0, out);
        }
    }

    /// Starts `note`, ending it first if it is sounding, for the sequencer's gate.
    fn sound(&mut self, note: u8, velocity: f32, out: &mut impl FnMut(Command)) {
        if let Some(i) = self.sounding[..self.sounding_n].iter().position(|s| s.0 == note) {
            out(Command::NoteOff { note });
            self.sounding[i] = self.sounding[self.sounding_n - 1];
            self.sounding_n -= 1;
        }
        if self.sounding_n == MAX_SOUNDING {
            return;
        }
        out(Command::NoteOn { note, velocity });
        self.sounding[self.sounding_n] = (note, self.phase + self.gate());
        self.sounding_n += 1;
    }

    fn fire(&mut self, out: &mut impl FnMut(Command)) {
        let step = self.next;
        self.next += 1;
        match self.phrase.kind {
            SeqKind::Arp => return self.fire_arp(step, out),
            SeqKind::Pairs => return self.fire_pairs(step, out),
            SeqKind::Line => return self.fire_line(step, out),
            _ => {}
        }
        let len = self.len();
        if len == 0 {
            return;
        }
        let at = match self.phrase.kind {
            SeqKind::NoteLoop => {
                if !self.phrase.manual && !self.phrase.triggers(step) {
                    return;
                }
                let at = self.index.min(len - 1);
                self.play(self.phrase.notes[at], out);
                at
            }
            _ => {
                let at = self.index.min(len - 1);
                for n in self.phrase.step(at) {
                    self.play(n, out);
                }
                (self.phrase.start as usize + at) % STEPS
            }
        };
        self.show(at as i32);
        self.index = self.step_on(self.index.min(len - 1), len);
    }

    fn show(&self, at: i32) {
        if let Some(s) = &self.shared {
            s.at.store(at, Ordering::Relaxed);
            s.playing.store(true, Ordering::Relaxed);
        }
    }

    fn random(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }

    fn step_on(&mut self, at: usize, len: usize) -> usize {
        match self.phrase.direction {
            Direction::Forward => (at + 1) % len,
            Direction::Reverse => (at + len - 1) % len,
            Direction::Random => self.random() as usize % len,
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
