#![allow(dead_code)]

use reel_dsp::Frame;
use reel_tape::live::{LiveConfig, LivePanel, Workers, link};
use reel_tape::{Tape, TapeCmd, Transport, WriterNote};

/// A transport over a link whose workers the test pumps before every block, so the result
/// does not depend on thread timing.
pub struct Rig {
    pub panel: LivePanel,
    pub t: Transport,
    pub w: Workers,
    pub tape: Tape,
    pub block: usize,
    /// Hands each block played, at this level, to a recording of everything heard.
    pub master: f32,
}

impl Rig {
    pub fn new(tape: Tape, rate: f32) -> Rig {
        Rig::with(tape, rate, LiveConfig::default())
    }

    pub fn with(tape: Tape, rate: f32, config: LiveConfig) -> Rig {
        let (panel, audio, w) = link(config);
        let t = Transport::new(rate, audio);
        panel.set_tape(tape.shared_store(), tape.snapshot(), tape.capacity, tape.folder().map(|p| p.to_path_buf()));
        let mut r = Rig { panel, t, w, tape, block: 256, master: 1.0 };
        r.t.apply(TapeCmd::CountIn { beats: 0, bpm: 120.0 });
        r.run(&[[0.0; 2]; 256]);
        r
    }

    /// Runs `input` through the transport block by block and returns what it played.
    pub fn run(&mut self, input: &[Frame]) -> Vec<Frame> {
        let mut out = vec![[0.0f32; 2]; input.len()];
        for (i, o) in input.chunks(self.block).zip(out.chunks_mut(self.block)) {
            self.w.pump();
            self.t.process(i, o);
            let heard: Vec<Frame> = o.iter().map(|f| f.map(|x| x * self.master)).collect();
            self.t.take_heard(&heard);
        }
        out
    }

    pub fn silence(&mut self, frames: usize) -> Vec<Frame> {
        self.run(&vec![[0.0; 2]; frames])
    }

    pub fn cmd(&mut self, c: TapeCmd) {
        self.t.apply(c);
    }

    /// Pumps until the writer has reported every pass, adopts them into the tape the way the
    /// panel does, and returns the notes.
    pub fn settle(&mut self) -> Vec<WriterNote> {
        let mut notes = Vec::new();
        for _ in 0..200 {
            self.silence(self.block);
            while self.w.pump() {}
            let got = self.panel.notes();
            let idle = got.is_empty() && !self.panel.status.flushing() && self.panel.status.recording().is_none();
            for n in got {
                if let WriterNote::Committed { track, start, end, chunk, ref pass, replaced, .. } = n {
                    let what = if replaced { "resample onto" } else { "record" };
                    assert!(self.tape.adopt_as(what, track, start, end, chunk));
                    let _ = std::fs::remove_file(pass);
                }
                notes.push(n);
            }
            if idle && !notes.is_empty() {
                break;
            }
        }
        self.panel.set_tracks(self.tape.snapshot());
        while self.w.pump() {}
        self.silence(self.block);
        notes
    }

    /// Moves the head and waits for the move to arrive.
    pub fn seek(&mut self, p: f64) {
        self.panel.seek(p);
        self.silence(self.block);
    }

    /// Plays `frames` from `from` forwards at speed 1 and stops.
    pub fn listen(&mut self, from: f64, frames: usize) -> Vec<Frame> {
        self.seek(from);
        self.cmd(TapeCmd::Play { reverse: false });
        let out = self.silence(frames);
        self.cmd(TapeCmd::Stop);
        out
    }

    /// Records `input` on `track` from `from` at the speed set, then stops and stores it.
    pub fn record(&mut self, track: usize, from: f64, input: &[Frame]) -> Vec<WriterNote> {
        self.seek(from);
        self.cmd(TapeCmd::Track(track));
        self.cmd(TapeCmd::Arm { track, still: false });
        self.cmd(TapeCmd::Play { reverse: false });
        self.run(input);
        self.cmd(TapeCmd::Stop);
        self.settle()
    }
}

pub fn err_db(a: &[Frame], b: &[Frame]) -> f64 {
    let (mut e, mut s) = (0.0f64, 0.0f64);
    for (x, y) in a.iter().zip(b) {
        for c in 0..2 {
            e += (x[c] as f64 - y[c] as f64).powi(2);
            s += (y[c] as f64).powi(2);
        }
    }
    10.0 * (e / s.max(1e-30)).log10()
}
