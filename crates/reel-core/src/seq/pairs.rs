//! Paired loops: a loop on every white key, two of them playing together. All of them count
//! their steps from the same start, so a loop that joins falls in time with the one playing.

use super::{CHORD, Command, REST, Sequencer};

/// Loops, one for each white key of two octaves; keys further out repeat them.
pub const LOOPS: usize = 14;
pub const LOOP_STEPS: usize = 32;

/// One loop: up to four notes on each step, and how many steps play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyLoop {
    pub steps: [[u8; CHORD]; LOOP_STEPS],
    pub length: u8,
}

/// What a second key does while a loop plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PairMode {
    /// Its loop plays along.
    #[default]
    Join,
    /// Its loop takes over when the first key is let go.
    Replace,
    /// Its loop plays instead for as long as the key is held.
    FillIn,
}

impl PairMode {
    pub const ALL: [PairMode; 3] = [PairMode::Join, PairMode::Replace, PairMode::FillIn];

    pub fn name(self) -> &'static str {
        match self {
            PairMode::Join => "join",
            PairMode::Replace => "replace",
            PairMode::FillIn => "fill in",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pairs {
    pub loops: [KeyLoop; LOOPS],
    /// 0 to 1: how late every second note comes, up to half a note.
    pub swing: f32,
    pub hold: bool,
    pub mode: PairMode,
}

/// The loops each key starts with, from C up: a letter or digit a note, counted in semitones
/// from C2, and a dot a silent step.
const TUNES: [&str; LOOPS] = [
    "o.r.v.r.o.r.v.y.",
    "v..r..o.v..r..m.",
    "o...m...j...m...",
    "tt.t.tr.oo.o.om.",
    "o.oo.r.oo.t.r.m.",
    "y.v.t.r.o.m.j.m.",
    "..o...r...v...t.",
    "v.y.v.y.t.v.t.v.",
    "y...........v...",
    "oooorrrrvvvvrrrr",
    "0..0..0.0..0..3.",
    "0...0...0...0...",
    "0.0c0.0c3.3f5.5h",
    "0.....0.7.....a.",
];

/// The same for drum mode: 0 is the low drum, c the middle one and l the high one.
const BEATS: [&str; LOOPS] = [
    "....c.......c...",
    "....c..c.c..c...",
    "l.l.l.l.l.l.l.l.",
    "llllllllllllllll",
    "..l...l...l...l.",
    "0..0c..0.0..c..l",
    "c.c.cccc........",
    "cccccccccccccccc",
    "0.c.0.c.00c.0cc.",
    "l..l..l.l..l..l.",
    "0...0...0...0...",
    "0..0..0.0..0..0.",
    "0.....0...0.....",
    "0...c...0...c...",
];

impl KeyLoop {
    pub fn empty() -> KeyLoop {
        KeyLoop { steps: [[REST; CHORD]; LOOP_STEPS], length: 16 }
    }

    fn read(text: &str) -> KeyLoop {
        let mut l = KeyLoop::empty();
        for (step, c) in l.steps.iter_mut().zip(text.chars()) {
            if let Some(d) = c.to_digit(36) {
                step[0] = 36 + d as u8;
            }
        }
        l.length = text.len().clamp(1, LOOP_STEPS) as u8;
        l
    }

    /// The step it plays `step` steps after the start.
    pub fn place(&self, step: usize) -> usize {
        step % self.length.clamp(1, LOOP_STEPS as u8) as usize
    }
}

impl Pairs {
    /// The starting loops, for drum mode or for synth mode.
    pub fn starting(drum: bool) -> Pairs {
        let texts = if drum { BEATS } else { TUNES };
        Pairs { loops: texts.map(KeyLoop::read), swing: 0.0, hold: false, mode: PairMode::Join }
    }
}

impl Default for Pairs {
    fn default() -> Pairs {
        Pairs::starting(false)
    }
}

/// The loop on key `note`, counted from C4 up; black keys have none.
pub fn loop_of(note: u8) -> Option<usize> {
    const WHITE: [Option<usize>; 12] =
        [Some(0), None, Some(1), None, Some(2), Some(3), None, Some(4), None, Some(5), None, Some(6)];
    let octave = note as usize / 12 + 1;
    WHITE[note as usize % 12].map(|w| octave % 2 * 7 + w)
}

impl Sequencer {
    /// A white key pressed or let go: which loops play from the next step on.
    pub(super) fn pairs_key(&mut self, note: u8, down: bool, out: &mut impl FnMut(Command)) {
        let p = &self.phrase.pairs;
        if p.hold && p.mode == PairMode::Join {
            if down && !self.join_held(note) {
                self.stop(out);
                return;
            }
        } else if self.held_n > 0 {
            self.layers_from_keys();
        } else if !p.hold && self.playing {
            self.stop_pending = true;
        }
        if down {
            self.stop_pending = false;
            if !self.playing {
                self.begin(out);
            }
        }
        self.publish_keys();
    }

    /// With hold on, a key adds its loop, taking the newer one's place when two play, or takes
    /// its own loop away. False when none is left.
    fn join_held(&mut self, note: u8) -> bool {
        match self.layers[..self.layers_n].iter().position(|k| loop_of(*k) == loop_of(note)) {
            Some(i) => {
                self.layers[0] = self.layers[1 - i];
                self.layers_n -= 1;
            }
            None => {
                let i = self.layers_n.min(1);
                self.layers[i] = note;
                self.layers_n = i + 1;
            }
        }
        self.layers_n > 0
    }

    /// The loops of the keys held: the first one's, and the newest one's where two may play.
    fn layers_from_keys(&mut self) {
        let (first, last) = (self.held[0], self.held[self.held_n - 1]);
        let p = &self.phrase.pairs;
        if !(p.mode == PairMode::FillIn && p.hold && self.layers_n > 0) {
            self.layers[0] = first;
        }
        self.layers_n = 1;
        if p.mode == PairMode::Join && loop_of(first) != loop_of(last) {
            self.layers[1] = last;
            self.layers_n = 2;
        }
    }

    /// The play mode or hold changed: one loop unless they join, and only the held keys' when
    /// hold went off.
    pub(super) fn relayer(&mut self) {
        let p = &self.phrase.pairs;
        if p.mode != PairMode::Join {
            self.layers_n = self.layers_n.min(1);
        }
        if !p.hold && self.held_n > 0 && self.playing {
            self.layers_from_keys();
        }
        self.publish_keys();
    }

    /// The keys whose loops play now.
    pub(super) fn layers_now(&self) -> ([u8; 2], usize) {
        if self.phrase.pairs.mode == PairMode::FillIn && self.held_n > 0 && self.layers_n > 0 {
            return ([self.held[self.held_n - 1]; 2], 1);
        }
        (self.layers, self.layers_n)
    }

    /// One step of every loop playing; a note in both sounds once.
    pub(super) fn fire_pairs(&mut self, step: u64, out: &mut impl FnMut(Command)) {
        let (keys, n) = self.layers_now();
        let mut notes = [REST; 2 * CHORD];
        let mut count = 0;
        for l in keys[..n].iter().filter_map(|k| loop_of(*k)) {
            let l = &self.phrase.pairs.loops[l];
            for note in l.steps[l.place(step as usize)] {
                if note <= 127 && !notes[..count].contains(&note) {
                    notes[count] = note;
                    count += 1;
                }
            }
        }
        for note in &notes[..count] {
            self.sound(*note, 1.0, out);
        }
        self.show((step % i32::MAX as u64) as i32);
    }
}
