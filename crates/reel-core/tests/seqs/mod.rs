#![allow(dead_code)]

use reel_core::seq::{Phrase, SeqCmd};
use reel_core::{Command, Machine, Render, Sounds};
use reel_tape::live::{LiveConfig, link};
use rtrb::{Consumer, RingBuffer};

/// A note on or off: the frame it came on, the note and its MIDI velocity, 0 for off.
pub type Event = (usize, u8, u8);

/// A machine whose notes are read from its MIDI output.
pub struct Rig {
    pub m: Machine,
    rx: Consumer<[u8; 3]>,
    pub at: usize,
    pub heard: Vec<Event>,
}

impl Rig {
    pub fn new(rate: f32, bpm: f64) -> Rig {
        let (_panel, audio, _workers) = link(LiveConfig::default());
        let (tx, rx) = RingBuffer::new(1 << 16);
        let mut m = Machine::new(rate, audio).with_midi_out(tx);
        m.apply(Sounds::default().synth.slot(0).sound.command());
        let mut r = Rig { m, rx, at: 0, heard: Vec::new() };
        r.seq(SeqCmd::Tempo { bpm, follows_tape: false, midi_clock: false, metronome: 0.0 });
        r
    }

    pub fn seq(&mut self, c: SeqCmd) {
        self.m.apply(Command::Seq(c));
        self.take();
    }

    pub fn arm(&mut self, p: Phrase) {
        self.seq(SeqCmd::Phrase(p));
        self.seq(SeqCmd::Arm(true));
    }

    pub fn down(&mut self, note: u8) {
        self.m.apply(Command::NoteOn { note, velocity: 1.0 });
        self.take();
    }

    pub fn up(&mut self, note: u8) {
        self.m.apply(Command::NoteOff { note });
        self.take();
    }

    fn take(&mut self) {
        while let Ok([kind, note, v]) = self.rx.pop() {
            self.heard.push((self.at, note, if kind == 0x90 { v } else { 0 }));
        }
    }

    /// Renders in blocks of `block`; a note is read on the frame the block it came in ends.
    pub fn run(&mut self, frames: usize, block: usize) {
        let mut buf = vec![0.0f32; block * 2];
        let mut left = frames;
        while left > 0 {
            let n = left.min(block);
            self.m.render(&mut buf[..n * 2], 2);
            self.at += n;
            left -= n;
            self.take();
        }
    }

    /// The notes started since the last call.
    pub fn ons(&mut self) -> Vec<(usize, u8)> {
        std::mem::take(&mut self.heard).into_iter().filter(|e| e.2 > 0).map(|e| (e.0, e.1)).collect()
    }

    /// Notes on at the end of `heard`.
    pub fn left_on(heard: &[Event]) -> Vec<u8> {
        let mut on: Vec<u8> = Vec::new();
        for (_, note, v) in heard {
            on.retain(|n| n != note);
            if *v > 0 {
                on.push(*note);
            }
        }
        on
    }
}
