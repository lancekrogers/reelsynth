//! The sound input on its way into the engines: pitch and delay across rates and clocks, what
//! happens when it runs dry, and that the engines are heard only when they should be.

use reel_core::intake::{Hearing, IntakeLink, Live, intake_link, live};
use reel_core::{Command, Instrument, Render, Sound, default_params};
use reel_dsp::analysis::{cents, db, peak_freq, rms};
use reel_dsp::{Env, Frame, Kind};
use rtrb::Producer;

const HELD: Env = Env { attack: 0.002, decay: 0.1, sustain: 1.0, release: 0.05 };

fn sound(kind: Kind) -> Sound {
    Sound::new("input", kind, default_params(kind), HELD)
}

fn plain() -> Sound {
    Sound { params: [reel_dsp::input_proc::UNITY_VOLUME, 0.0, 0.5, 0.0], ..sound(Kind::InputProcessor) }
}

struct Rig {
    inst: Instrument,
    link: IntakeLink,
    tx: Producer<Frame>,
    rate: f64,
    input_rate: f64,
    sent: usize,
    out: Vec<Frame>,
}

impl Rig {
    fn new(sound: &Sound, input_rate: u32, rate: u32) -> Rig {
        let (mut link, feed) = intake_link();
        let inst = Instrument::with_sound(rate as f32, sound).with_intake(feed);
        let (tx, l) = live(input_rate, 2.0);
        assert!(link.send(Some(l)));
        Rig { inst, link, tx, rate: rate as f64, input_rate: input_rate as f64, sent: 0, out: Vec::new() }
    }

    fn arrive(&mut self, frames: usize, f: &impl Fn(f64) -> Frame) {
        for _ in 0..frames {
            let _ = self.tx.push(f(self.sent as f64 / self.input_rate));
            self.sent += 1;
        }
    }

    fn play(&mut self, frames: usize) {
        let mut x = vec![0.0; frames * 2];
        self.inst.render(&mut x, 2);
        self.out.extend(x.chunks(2).map(|f| [f[0], f[1]]));
    }

    /// `seconds` of input in blocks of `block`, its clock `clock` times as fast as it says, with
    /// the output pulling `pull` frames at a time.
    fn run(&mut self, seconds: f64, block: usize, pull: usize, clock: f64, f: impl Fn(f64) -> Frame) {
        let (mut due, mut t) = (0.0, 0.0);
        while t < seconds {
            due += pull as f64 / self.rate * self.input_rate * clock;
            while due >= block as f64 {
                self.arrive(block, &f);
                due -= block as f64;
            }
            self.play(pull);
            t += pull as f64 / self.rate;
        }
    }

    fn gaps(&self) -> u32 {
        self.link.shared().gaps()
    }
}

fn sine(hz: f64) -> impl Fn(f64) -> Frame {
    move |t| [0.25 * (std::f64::consts::TAU * hz * t).sin() as f32; 2]
}

fn left(x: &[Frame]) -> Vec<f32> {
    x.iter().map(|f| f[0]).collect()
}

fn key(on: bool) -> Command {
    if on { Command::NoteOn { note: 60, velocity: 0.3 } } else { Command::NoteOff { note: 60 } }
}

#[test]
fn the_input_keeps_its_pitch_and_level_between_any_two_rates() {
    for (input, output) in [(44_100, 48_000), (48_000, 44_100), (48_000, 48_000), (96_000, 48_000), (16_000, 48_000)] {
        for (block, pull) in [(512, 512), (480, 256), (128, 1024), (1024, 128)] {
            let mut r = Rig::new(&plain(), input, output);
            r.inst.apply(key(true));
            r.run(2.0, block, pull, 1.0, sine(440.0));
            let x = left(&r.out[output as usize..]);
            let off = cents(peak_freq(&x, 435.0, 445.0, output as f64), 440.0);
            let level = db(rms(&x) / (0.25 / 2f64.sqrt()));
            let what = format!("{input} to {output}, {block} in and {pull} out");
            assert!(off.abs() < 0.2, "{what}: {off:.3} cents");
            assert!(level.abs() < 0.05, "{what}: {level:.3} dB");
            let wrong = x.windows(3).fold(0.0f32, |m, w| m.max((w[0] - 2.0 * w[1] + w[2]).abs()));
            assert!(wrong < 0.0011, "{what}: no steps in a smooth tone: {wrong}");
        }
    }
}

#[test]
fn the_input_is_heard_soon_and_stays_as_far_behind() {
    for (block, pull) in [(512, 512), (128, 128), (480, 256)] {
        let mut r = Rig::new(&plain(), 44_100, 48_000);
        r.inst.apply(key(true));
        let click = |t: f64| if t.fract() < 0.01 { [0.5; 2] } else { [0.0; 2] };
        r.run(6.0, block, pull, 1.0, click);
        let late: Vec<f64> = (2..6)
            .map(|s| {
                let from = s * 48_000 - 100;
                let i = r.out[from..].iter().position(|f| f[0] > 0.25).unwrap();
                (i as f64 - 100.0) / 48.0
            })
            .collect();
        let most = 2_500.0 * block.max(pull) as f64 / 44_100.0 + 8.0;
        println!("{block} in, {pull} out: {late:.1?} ms behind");
        assert!(late.iter().all(|l| *l > 0.0 && *l < most), "{late:?} under {most:.1} ms");
        assert!((late[3] - late[0]).abs() < 1.0, "and it stays there: {late:?}");
    }
}

#[test]
fn an_input_that_waited_is_heard_from_now_not_from_when_it_opened() {
    let mut r = Rig::new(&plain(), 48_000, 48_000);
    r.arrive(80_000, &|_| [0.5; 2]);
    r.inst.apply(key(true));
    r.run(1.0, 256, 256, 1.0, |_| [0.0; 2]);
    let heard = r.out.iter().rposition(|f| f[0].abs() > 0.01).map_or(0, |i| i + 1);
    assert!(heard < 2_000, "what waited is skipped: {heard} frames of it are heard");
}

#[test]
fn a_clock_that_runs_fast_or_slow_is_followed_without_gaps_or_a_wrong_pitch() {
    for clock in [1.0002, 0.9998] {
        let mut r = Rig::new(&plain(), 48_000, 48_000);
        r.inst.apply(key(true));
        r.run(90.0, 256, 256, clock, sine(440.0));
        println!("clock x{clock}: {} gaps in 90 s", r.gaps());
        assert!(r.gaps() <= 1, "{clock}: once is enough to learn how the blocks fall: {}", r.gaps());
        let x = left(&r.out[80 * 48_000..82 * 48_000]);
        let off = cents(peak_freq(&x, 438.0, 442.0, 48_000.0), 440.0);
        println!("clock x{clock}: {off:.3} cents off");
        assert!(off.abs() < 1.0, "{clock}: {off:.3} cents");
        let wrong = x.windows(3).fold(0.0f32, |m, w| m.max((w[0] - 2.0 * w[1] + w[2]).abs()));
        assert!(wrong < 0.0011, "{clock}: no steps: {wrong}");
    }
}

#[test]
fn an_input_that_stops_fades_out_and_comes_back_when_it_does() {
    let mut r = Rig::new(&plain(), 48_000, 48_000);
    r.inst.apply(key(true));
    r.run(1.0, 256, 256, 1.0, sine(440.0));
    let stopped = r.out.len();
    r.play(9_600);
    r.run(1.0, 256, 256, 1.0, sine(440.0));
    assert!(r.gaps() >= 1);
    let x = left(&r.out);
    assert!(x[stopped + 4_800..stopped + 9_600].iter().all(|v| v.abs() < 1e-4), "silent while nothing comes");
    assert!(rms(&x[stopped + 9_600 + 12_000..]) > 0.1, "heard again");
    let step = x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(step < 0.03, "no click at either end: {step}");
}

#[test]
fn closing_the_input_fades_it_out_and_hands_it_back() {
    let mut r = Rig::new(&plain(), 48_000, 48_000);
    r.inst.apply(key(true));
    r.run(0.5, 256, 256, 1.0, sine(440.0));
    assert!(!r.tx.is_abandoned());
    r.link.send(None);
    let at = r.out.len();
    r.run(0.1, 256, 256, 1.0, sine(440.0));
    let x = left(&r.out);
    let step = x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(step < 0.03, "no click: {step}");
    assert!(x[at + 2_000..].iter().all(|v| v.abs() < 1e-4), "silent");
    assert!(!r.tx.is_abandoned(), "the callback did not free it");
    r.link.send(None);
    assert!(r.tx.is_abandoned(), "the panel did");
}

#[test]
fn the_processor_is_heard_only_while_a_key_is_held_unless_told_otherwise() {
    let mut r = Rig::new(&plain(), 48_000, 48_000);
    let level = |r: &mut Rig| {
        let from = r.out.len() + 4_800;
        r.run(0.3, 256, 256, 1.0, sine(440.0));
        rms(&left(&r.out[from..]))
    };
    assert!(level(&mut r) < 1e-6, "no key, no sound");
    r.inst.apply(key(true));
    assert!(level(&mut r) > 0.1);
    r.inst.apply(key(false));
    assert!(level(&mut r) < 1e-4);
    r.inst.apply(Command::Hearing(Hearing { always: true, ..Hearing::default() }));
    assert!(level(&mut r) > 0.1, "all the time");
    r.inst.apply(Command::Hearing(Hearing::default()));
    assert!(level(&mut r) < 1e-4);
    r.inst.apply(key(true));
    r.inst.apply(sound(Kind::Fm).command());
    assert!(level(&mut r) < 1e-4, "another engine plays none of the input");
    r.inst.apply(plain().command());
    assert!(level(&mut r) < 1e-4, "and coming back needs a new key");
}

#[test]
fn mono_puts_one_channel_on_both_sides_and_stereo_keeps_them_apart() {
    for (mono, want) in [(true, [0.5, 0.5]), (false, [1.0, 0.0])] {
        let mut r = Rig::new(&plain(), 48_000, 48_000);
        r.inst.apply(Command::Hearing(Hearing { mono, gain: 0.5, ..Hearing::default() }));
        r.inst.apply(key(true));
        r.run(0.5, 256, 256, 1.0, |t| [sine(440.0)(t)[0], 0.0]);
        let x = &r.out[12_000..];
        let full = 0.5 * 0.25 / 2f64.sqrt();
        let sides = [0, 1].map(|c| rms(&x.iter().map(|f| f[c]).collect::<Vec<_>>()) / full);
        assert!(sides.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.02), "mono {mono}: {sides:?}");
    }
}

#[test]
fn the_vocoder_speaks_only_with_both_a_key_and_an_input() {
    let mut r = Rig::new(&sound(Kind::Vocoder), 48_000, 48_000);
    let level = |r: &mut Rig, f: &dyn Fn(f64) -> Frame| {
        r.run(0.5, 256, 256, 1.0, f);
        let x = left(&r.out);
        rms(&x[x.len() - 4_800..])
    };
    assert_eq!(level(&mut r, &sine(700.0)), 0.0, "input, no key");
    r.inst.apply(key(true));
    assert!(level(&mut r, &sine(700.0)) > 0.02, "both");
    assert!(r.link.shared().bands(16).iter().any(|b| *b > 0.05), "its bands are reported");
    assert!(level(&mut r, &|_| [0.0; 2]) < 1e-6, "a key, silent input");
    r.inst.apply(Command::AllNotesOff);
    r.link.send(None);
    level(&mut r, &sine(700.0));
    r.inst.apply(key(true));
    assert_eq!(level(&mut r, &sine(700.0)), 0.0, "a key, the input closed");
}

#[test]
fn random_values_never_turn_a_live_input_up() {
    for seed in 0..50 {
        let s = plain().randomised(seed);
        assert_eq!(s.params[0], plain().params[0]);
        assert!(s.params[1] != plain().params[1] && s.params[3] != plain().params[3]);
    }
}

#[test]
fn a_silent_link_changes_nothing() {
    let (mut link, feed) = intake_link();
    let mut inst = Instrument::with_sound(48_000.0, &plain()).with_intake(feed);
    let (_tx, l): (_, Live) = live(48_000, 1.0);
    link.send(Some(l));
    inst.apply(key(true));
    let mut out = vec![0.3; 4_800];
    inst.render(&mut out, 2);
    assert!(out.iter().all(|x| *x == 0.0));
}
