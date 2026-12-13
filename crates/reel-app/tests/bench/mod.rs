#![allow(dead_code)]

use super::common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Cmd, Control, Mode, Model, Source, run_cmd};

pub const SR: f64 = 44_100.0;

pub struct Bench {
    pub m: Model,
    pub host: FakeHost,
    pub tmp: TempDir,
    pub now: f64,
}

impl Bench {
    pub fn new(tag: &str) -> Bench {
        let host = FakeHost::with(lists());
        host.0.borrow_mut().rate = SR as u32;
        let tmp = TempDir::new(tag);
        let m = open(&tmp, &host).model;
        let mut b = Bench { m, host, tmp, now: 0.0 };
        b.pull(0.05);
        b
    }

    /// Plays `secs` of audio through the fake output, ticking the panel as the window would.
    pub fn pull(&mut self, secs: f64) -> Vec<[f32; 2]> {
        let mut out = Vec::new();
        let mut left = (secs * SR) as usize;
        while left > 0 {
            let n = left.min(2048);
            let pcm = self.host.render(n);
            out.extend(pcm.as_chunks::<2>().0.iter().copied());
            left -= n;
            self.now += n as f64 / SR;
            self.m.act(Action::Tick(self.now));
        }
        out
    }

    pub fn press(&mut self, c: Control) {
        press(&mut self.m, c);
    }

    pub fn shifted(&mut self, c: Control) {
        self.m.act(Action::Press(Control::Shift));
        press(&mut self.m, c);
        self.m.act(Action::Release(Control::Shift));
    }

    /// Lets the recorder and the writer finish and the panel take what they made.
    pub fn settle(&mut self) {
        for _ in 0..20 {
            self.pull(0.05);
            self.host.settle();
            self.m.act(Action::Tick(self.now));
        }
    }

    pub fn note(&mut self, on: bool) {
        if on {
            self.m.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
        } else {
            self.m.act(Action::KeyUp { source: Source::Mouse });
        }
    }

    /// Records `secs` of a held note on track `t` (0-based) from the head, count-in off.
    pub fn record(&mut self, t: usize, secs: f64) {
        self.press(Control::T(t));
        self.press(Control::Rec);
        self.pull(0.02);
        self.press(Control::Play);
        self.note(true);
        self.pull(secs);
        self.note(false);
        self.press(Control::Stop);
        self.settle();
    }

    pub fn takes(&self, t: usize) -> Vec<(i64, i64)> {
        self.m.tape.tape.tracks[t].takes.iter().map(|k| (k.start, k.end())).collect()
    }

    pub fn head(&self) -> f64 {
        self.m.tape.live.head
    }
}

pub fn tape_bench(tag: &str) -> Bench {
    let mut b = Bench::new(tag);
    b.press(Control::Mode(Mode::Tape));
    run_cmd(&mut b.m, Cmd::CountIn);
    assert!(!b.m.tape.count_in);
    b
}

pub fn peak(v: &[[f32; 2]]) -> f32 {
    v.iter().fold(0.0, |m, f| m.max(f[0].abs()).max(f[1].abs()))
}
