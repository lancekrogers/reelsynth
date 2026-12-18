//! Offline renders of the tape's chop, its memories and a merged drop, pressed on the panel as
//! a hand would over a tape of made-up tracks, through an output that opens no device.

use crate::host::{DeviceLists, FakeHost};
use crate::listen::{Listen, RATE};
use crate::panel::{Action, Control, Mode, Model, settings_page, tape};
use reel_audio::DeviceEntry;
use reel_dsp::Frame;
use reel_tape::{MemStore, RATE as TAPE_RATE, Tape, WriteModel};
use std::sync::Arc;

const BEAT: f64 = 0.5;
const CHOP: Control = Control::Sound(5);
const MEMORIES: [Control; 2] = [Control::Sound(6), Control::Sound(7)];

/// A note on the made-up tracks: where it starts in beats, its pitch and how fast it fades.
type Hit = (f64, f64, f64);

fn track(beats: usize, hits: impl Iterator<Item = Hit>, voice: fn(f64, f64) -> f64, pan: f32) -> Vec<Frame> {
    let mut out = vec![[0.0; 2]; (beats as f64 * BEAT * TAPE_RATE as f64) as usize];
    for (at, hz, fade) in hits {
        let from = (at * BEAT * TAPE_RATE as f64) as usize;
        for (k, f) in out.iter_mut().skip(from).enumerate() {
            let t = k as f64 / TAPE_RATE as f64;
            let env = (-t * fade).exp() * (t * 400.0).min(1.0);
            if t > 0.01 && env < 1e-4 {
                break;
            }
            let x = (voice(hz, t) * env) as f32;
            *f = [f[0] + x * (1.0 - pan), f[1] + x * (1.0 + pan)];
        }
    }
    out
}

fn turns(hz: f64, t: f64) -> f64 {
    (std::f64::consts::TAU * hz * t).sin()
}

/// Four tracks of `beats` beats at 120 BPM: a kick, a hat, a bass line and a climbing melody
/// that never repeats inside two bars, so what a repeat brings back can be told by ear.
pub(crate) fn tracks(beats: usize) -> [Vec<Frame>; 4] {
    let scale = [0, 3, 5, 7, 10, 12, 15, 17, 19, 22, 24, 22, 19, 15, 12, 7];
    let note = |n: i32| 220.0 * 2f64.powf(n as f64 / 12.0);
    let halves = move |k: usize| k as f64 * 0.5;
    [
        track(beats, (0..beats).map(|k| (k as f64, 50.0, 9.0)), |hz, t| 0.4 * turns(hz + 1.5 / (t + 0.02), t), 0.0),
        track(
            beats,
            (0..beats).map(|k| (k as f64 + 0.5, 6_300.0, 45.0)),
            |hz, t| 0.08 * turns(hz, t) * turns(hz * 1.47, t),
            0.4,
        ),
        track(
            beats,
            (0..beats).map(move |k| (k as f64, note([-24, -24, -21, -17][k / 2 % 4]), 3.0)),
            |hz, t| 0.18 * (turns(hz, t) + 0.4 * turns(2.0 * hz, t)),
            -0.2,
        ),
        track(
            beats,
            (0..2 * beats).map(move |k| (halves(k), note(scale[k % 16]), 5.0)),
            |hz, t| 0.12 * (turns(hz, t) + 0.3 * turns(3.0 * hz, t)),
            0.2,
        ),
    ]
}

struct Hand {
    m: Model,
    host: FakeHost,
    now: f64,
    out: Vec<Frame>,
}

impl Hand {
    fn new(beats: usize) -> Hand {
        let mut t = Tape::with_store(Tape::default().capacity, Arc::new(MemStore::new()));
        for (k, x) in tracks(beats).iter().enumerate() {
            t.record(k, 0.0, x, |_| 1.0, WriteModel::Resampled);
        }
        let output = DeviceEntry { id: "none".into(), label: "none".into(), detail: String::new(), channels: 2 };
        let host = FakeHost::with(DeviceLists { outputs: vec![output], ..DeviceLists::default() });
        host.0.borrow_mut().rate = RATE;
        let mut m = Model::new(Box::new(host.clone()));
        m.learn.offer = false;
        m.tape.tape = t;
        settings_page::apply_output(&mut m);
        m.mode = Mode::Tape;
        let mut h = Hand { m, host, now: 0.0, out: Vec::new() };
        h.beats(0.5);
        h.out.clear();
        h
    }

    fn beats(&mut self, beats: f64) {
        let mut left = (beats * BEAT * RATE as f64).round() as usize;
        while left > 0 {
            let n = left.min(240);
            self.host.settle();
            self.out.extend(self.host.render(n).as_chunks::<2>().0);
            left -= n;
            self.now += n as f64 / RATE as f64;
            self.m.act(Action::Tick(self.now));
        }
    }

    fn down(&mut self, c: Control) {
        self.m.act(Action::Press(c));
    }

    fn up(&mut self, c: Control) {
        self.m.act(Action::Release(c));
    }

    fn press(&mut self, c: Control) {
        self.down(c);
        self.up(c);
    }

    fn shifted(&mut self, c: Control) {
        self.down(Control::Shift);
        self.press(c);
        self.up(Control::Shift);
    }

    fn turn(&mut self, encoder: usize, steps: i32) {
        self.m.act(Action::Turn { encoder, steps });
    }

    fn seek(&mut self, beats: f64) {
        self.m.tape.live.head = beats * BEAT * TAPE_RATE as f64;
        if let Some(l) = crate::host::Host::tape(&self.host) {
            l.seek(self.m.tape.live.head);
        }
        self.beats(0.1);
    }
}

/// Eight bars; the last beat or two of every second bar chopped, finer each time.
fn chopped() -> Vec<Frame> {
    let mut h = Hand::new(32);
    h.press(Control::Play);
    for _ in 0..3 {
        h.shifted(CHOP);
    }
    for held in [2.0, 2.0, 2.0, 2.0] {
        h.beats(8.0 - held);
        h.down(CHOP);
        h.beats(held);
        h.up(CHOP);
        h.shifted(CHOP);
    }
    h.out
}

/// Memory 1 is half speed with the melody down, memory 2 is brighter drums alone, a little fast.
/// Two bars of the tape, then each memory, then both, then let go.
fn memories() -> Vec<Frame> {
    let mut h = Hand::new(40);
    h.down(MEMORIES[0]);
    h.beats(1.0);
    h.turn(2, -48);
    h.press(Control::Mode(Mode::Mixer));
    h.turn(3, -50);
    h.up(MEMORIES[0]);
    h.down(MEMORIES[1]);
    h.beats(1.0);
    h.turn(2, -80);
    h.turn(1, 15);
    h.press(Control::Mode(Mode::Tape));
    h.turn(2, 12);
    h.up(MEMORIES[1]);
    h.out.clear();
    h.press(Control::Play);
    h.beats(8.0);
    h.down(MEMORIES[0]);
    h.beats(4.0);
    h.up(MEMORIES[0]);
    h.beats(4.0);
    h.down(MEMORIES[1]);
    h.beats(4.0);
    h.down(MEMORIES[0]);
    h.beats(4.0);
    h.up(MEMORIES[0]);
    h.up(MEMORIES[1]);
    h.beats(4.0);
    h.out
}

/// Two bars on four tracks, half a second of silence, then the same two bars lifted from all
/// four and dropped merged onto the first track alone.
fn merged() -> Vec<Frame> {
    let mut h = Hand::new(8);
    h.press(Control::Play);
    h.beats(9.0);
    h.press(Control::Stop);
    h.seek(0.0);
    h.shifted(Control::Lift);
    h.shifted(Control::Drop);
    h.seek(0.0);
    let from = h.out.len();
    h.press(Control::Play);
    h.beats(9.0);
    debug_assert!(tape::picture(&h.m).lanes[1].is_empty() && from > 0);
    h.out
}

pub fn render() -> Vec<Listen> {
    [
        (
            "tape_chop.wav",
            "eight bars; the last two beats of every second bar repeat in time, in eighths, sixteenths, thirty-seconds, then quarters",
            chopped(),
        ),
        (
            "tape_memories_blended.wav",
            "the tape, memory 1 (half speed, no melody), the tape, memory 2 (a little fast, less bass), both at once, and back",
            memories(),
        ),
        (
            "tape_merge_drop.wav",
            "two bars on four tracks, then the same bars merged onto one: the two must sound alike",
            merged(),
        ),
    ]
    .map(|(file, what, frames)| Listen { file: file.into(), what: what.into(), frames })
    .into()
}
