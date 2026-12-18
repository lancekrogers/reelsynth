//! What each channel of the output carries, sample by sample, through the null backend: each
//! track on its own pair, the keys, clicks and pulses where they belong, and nothing elsewhere.

use reel_audio::{NullBackend, Senders, channels_to_open};
use reel_core::click_sync::{ClickRate, PULSE_LEVEL};
use reel_core::mixer::Mix;
use reel_core::outs::{Layout, Outs};
use reel_core::seq::SeqCmd;
use reel_core::{Command, EffectKind, Machine, Module, Sounds};
use reel_tape::live::{LiveConfig, LivePanel, Workers, link};
use reel_tape::{RATE, Style, TRACKS, Tape, TapeCmd, WriteModel};

/// Frames a change of layout takes, and a few over.
const SETTLE: usize = 600;

struct Rig {
    tx: Senders<Command>,
    out: NullBackend<Machine>,
    workers: Workers,
    _panel: LivePanel,
    channels: usize,
}

/// A tape with a different noise on each side of each of the first `tracks` tracks.
fn tape(tracks: usize) -> Tape {
    let mut seed = 1u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.4
    };
    let mut tape = Tape::new(600 * RATE as i64);
    for t in 0..tracks {
        let x: Vec<[f32; 2]> = (0..4 * RATE as usize).map(|_| [noise(), noise()]).collect();
        tape.record(t, 0.0, &x, |_| 1.0, WriteModel::Resampled);
    }
    tape
}

impl Rig {
    fn new(tape: &Tape, rate: u32, channels: usize) -> Rig {
        let (panel, audio, workers) = link(LiveConfig::default());
        panel.set_tape(tape.shared_store(), tape.snapshot(), tape.capacity, None);
        let (tx, out) = NullBackend::new(Machine::new(rate as f32, audio), channels, rate);
        let mut r = Rig { tx, out, workers, _panel: panel, channels };
        r.pull(1, 1);
        r
    }

    fn send(&mut self, c: Command) {
        assert!(self.tx.ui.send(c));
    }

    fn tape(&mut self, c: TapeCmd) {
        self.send(Command::Tape(c));
    }

    fn outs(&mut self, layout: Layout, track: usize) {
        self.send(Command::Outs(Outs { layout, track }));
    }

    fn pull(&mut self, frames: usize, block: usize) -> Vec<f32> {
        let mut out = Vec::new();
        while out.len() < frames * self.channels {
            while self.workers.pump() {}
            let n = block.min(frames - out.len() / self.channels);
            out.extend(self.out.pull(n, n));
        }
        out
    }
}

fn channel(out: &[f32], channels: usize, c: usize) -> Vec<f32> {
    out.iter().skip(c).step_by(channels).copied().collect()
}

fn silent(v: &[f32]) -> bool {
    v.iter().all(|x| *x == 0.0)
}

/// The tape's tricks and a mixer that changes every track: what is sent between the stretches
/// of `performed`.
fn tricks() -> Vec<Vec<TapeCmd>> {
    vec![
        vec![TapeCmd::Play { reverse: false }],
        vec![TapeCmd::LoopSet { start: 20_000, end: 27_777 }],
        vec![TapeCmd::Speed(1.31)],
        vec![TapeCmd::Reverse(true)],
        vec![TapeCmd::Reverse(false), TapeCmd::LoopOn(false), TapeCmd::Chop(true)],
        vec![TapeCmd::Chop(false), TapeCmd::Break(true)],
        vec![TapeCmd::Break(false), TapeCmd::Locate(150.0), TapeCmd::Reverse(true)],
        vec![TapeCmd::Reverse(false), TapeCmd::Play { reverse: false }],
    ]
}

fn performed(r: &mut Rig, style: Style, block: usize) -> Vec<f32> {
    r.tape(TapeCmd::Style(style));
    r.pull(SETTLE, block);
    let mut out = Vec::new();
    for cs in tricks() {
        for c in cs {
            r.tape(c);
        }
        out.extend(r.pull(9_000, block));
    }
    out
}

/// What each track alone sounds like on an ordinary output with the mixer at rest.
fn alone(t: usize, rate: u32, style: Style, block: usize) -> Vec<f32> {
    let full = tape(TRACKS);
    let mut one = Tape::new(full.capacity);
    let x: Vec<[f32; 2]> = (0..4 * RATE as i64).map(|p| full.frame_at(t, p)).collect();
    one.record(t, 0.0, &x, |_| 1.0, WriteModel::Resampled);
    performed(&mut Rig::new(&one, rate, 2), style, block)
}

fn shaped() -> Mix {
    let mut mix = Mix::default();
    mix.tracks[0].level = 20.0;
    mix.tracks[1].mute = true;
    mix.tracks[2].pan = -1.0;
    mix.tracks[3].level = 0.0;
    mix.eq.values = [0.9, 0.1, 0.7];
    mix.fx = Module { on: true, ..Module::off(EffectKind::Reverb) };
    mix.out.drive = 0.8;
    mix.volume = 13.0;
    mix
}

#[test]
fn each_track_is_alone_on_its_pair_to_the_sample_at_any_rate_block_and_number_of_channels() {
    let full = tape(TRACKS);
    for rate in [44_100, 48_000] {
        for (layout, channels, block) in [
            (Layout::Tracks, 8, 256),
            (Layout::Tracks, 9, 61),
            (Layout::Tracks, 10, 1_024),
            (Layout::Tracks, 12, 3_000),
            (Layout::MainAndTracks, 10, 333),
            (Layout::MainAndTracks, 11, 256),
            (Layout::MainAndTracks, 16, 1_025),
        ] {
            let want: Vec<Vec<f32>> = (0..TRACKS).map(|t| alone(t, rate, Style::CLEAN, block)).collect();
            assert!(want.iter().all(|w| !silent(w)));
            let what = format!("{layout:?} on {channels} at {rate} Hz in {block}");
            let mut main = Rig::new(&full, rate, 2);
            main.send(Command::Mix(shaped()));
            let main = performed(&mut main, Style::CLEAN, block);
            let mut r = Rig::new(&full, rate, channels);
            r.send(Command::Mix(shaped()));
            r.outs(layout, 0);
            let out = performed(&mut r, Style::CLEAN, block);
            let mut carried = vec![false; channels];
            for (t, want) in want.iter().enumerate() {
                let first = layout.first_channel(t).unwrap();
                for side in 0..2 {
                    carried[first + side] = true;
                    assert!(channel(&out, channels, first + side) == channel(want, 2, side), "{what}: track {}", t + 1);
                }
            }
            if layout == Layout::MainAndTracks {
                carried[..2].fill(true);
                for side in 0..2 {
                    assert!(channel(&out, channels, side) == channel(&main, 2, side), "{what}: the main out");
                }
            }
            for c in (0..channels).filter(|c| !carried[*c]) {
                assert!(silent(&channel(&out, channels, c)), "{what}: channel {}", c + 1);
            }
        }
    }
}

#[test]
fn an_empty_track_leaves_its_pair_silent_and_a_still_tape_all_of_them() {
    let mut r = Rig::new(&tape(2), 48_000, 10);
    r.outs(Layout::MainAndTracks, 3);
    r.pull(SETTLE, 256);
    r.tape(TapeCmd::Play { reverse: false });
    let out = r.pull(20_000, 256);
    for c in 0..10 {
        assert_eq!(silent(&channel(&out, 10, c)), c >= 6, "channel {}", c + 1);
    }
    r.tape(TapeCmd::Stop);
    r.pull(2_048, 256);
    assert!(silent(&r.pull(20_000, 256)), "nothing played before is heard again");
}

/// The style's treble, saturation and hiss are on each track; only the hiss differs from the
/// track played alone.
#[test]
fn the_tapes_style_is_heard_on_every_track() {
    let quiet = Style { hiss: 0.0, ..Style::WORN };
    let mut r = Rig::new(&tape(TRACKS), 48_000, 8);
    r.outs(Layout::Tracks, 0);
    let out = performed(&mut r, quiet, 256);
    for t in 0..TRACKS {
        let want = alone(t, 48_000, quiet, 256);
        for side in 0..2 {
            assert!(channel(&out, 8, 2 * t + side) == channel(&want, 2, side), "track {}", t + 1);
        }
    }
    let mut r = Rig::new(&Tape::new(600 * RATE as i64), 48_000, 8);
    r.outs(Layout::Tracks, 0);
    let out = performed(&mut r, Style::LOFI, 256);
    let hiss: Vec<Vec<f32>> = (0..8).map(|c| channel(&out, 8, c)).collect();
    for (c, h) in hiss.iter().enumerate() {
        let peak = h.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.5 * Style::LOFI.hiss && peak <= Style::LOFI.hiss, "channel {}: {peak}", c + 1);
        assert!(hiss[..c].iter().all(|o| o != h), "every side has a hiss of its own");
    }
}

#[test]
fn an_output_with_too_few_channels_plays_exactly_as_it_would_without_the_setting() {
    let full = tape(TRACKS);
    for channels in [1, 2, 3, 4, 6, 7, 8, 9] {
        for layout in [Layout::Tracks, Layout::MainAndTracks].into_iter().filter(|l| !l.fits(channels)) {
            let play = |set: bool| {
                let mut r = Rig::new(&full, 48_000, channels);
                r.send(Command::Mix(shaped()));
                r.send(Sounds::default().synth.slot(0).sound.command());
                if set {
                    r.outs(layout, 2);
                }
                r.send(Command::NoteOn { note: 60, velocity: 1.0 });
                performed(&mut r, Style::FINE, 256)
            };
            let (with, without) = (play(true), play(false));
            assert!(with == without && !silent(&with), "{layout:?} on {channels}");
        }
    }
}

/// Keys, metronome and count-in on an empty tape: where they are heard, and how loud.
#[test]
fn keys_and_clicks_go_to_the_main_out_or_with_the_chosen_track_when_there_is_none() {
    let play = |layout: Layout, channels: usize, track: usize, volume: f32| {
        let mut r = Rig::new(&Tape::new(600 * RATE as i64), 48_000, channels);
        r.send(Command::Mix(Mix { volume, ..Mix::default() }));
        r.send(Sounds::default().synth.slot(0).sound.command());
        r.outs(layout, track);
        r.pull(SETTLE, 256);
        r.send(Command::Seq(SeqCmd::Tempo { bpm: 120.0, follows_tape: true, midi_clock: false, metronome: 0.6 }));
        r.tape(TapeCmd::CountIn { beats: 2, bpm: 240.0 });
        r.tape(TapeCmd::Level(0.5));
        r.tape(TapeCmd::Arm { track, still: false });
        r.tape(TapeCmd::Play { reverse: false });
        r.send(Command::NoteOn { note: 60, velocity: 1.0 });
        r.pull(60_000, 256)
    };
    let plain = play(Layout::Main, 2, 2, 80.0);
    assert!(!silent(&plain));
    for (layout, channels, first, volume) in
        [(Layout::Tracks, 8, 4, 80.0), (Layout::Tracks, 9, 4, 0.0), (Layout::MainAndTracks, 10, 0, 80.0)]
    {
        let out = play(layout, channels, 2, volume);
        for c in 0..channels {
            let got = channel(&out, channels, c);
            if c == first || c == first + 1 {
                assert!(got == channel(&plain, 2, c - first), "{layout:?}: channel {}", c + 1);
            } else {
                assert!(silent(&got), "{layout:?}: channel {}", c + 1);
            }
        }
    }
    let (low, plain) = (play(Layout::MainAndTracks, 10, 2, 0.0), play(Layout::Main, 2, 2, 0.0));
    for side in 0..2 {
        assert!(channel(&low, 10, side) == channel(&plain, 2, side), "with a main out the volume does as ever");
    }
}

/// A tone held while the chosen track changes, and while the layout does: no sample steps
/// further than the tone itself does by more than the fade allows.
#[test]
fn changing_the_track_or_the_layout_while_a_note_sounds_does_not_click() {
    let mut r = Rig::new(&Tape::new(600 * RATE as i64), 48_000, 10);
    r.send(Sounds::default().synth.slot(0).sound.command());
    r.send(Command::NoteOn { note: 48, velocity: 1.0 });
    let steady = r.pull(48_000, 256);
    let step = |out: &[f32]| {
        (0..10)
            .flat_map(|c| channel(out, 10, c).windows(2).map(|w| (w[1] - w[0]).abs()).collect::<Vec<_>>())
            .fold(0.0f32, f32::max)
    };
    let peak = steady.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let allowed = step(&steady[24_000 * 10..]) + 2.5 * peak / 480.0;
    let mut out = Vec::new();
    for (layout, track) in [
        (Layout::Tracks, 0),
        (Layout::Tracks, 3),
        (Layout::MainAndTracks, 1),
        (Layout::Tracks, 1),
        (Layout::Main, 1),
        (Layout::MainAndTracks, 1),
    ] {
        r.outs(layout, track);
        out.extend(r.pull(100, 100));
        r.outs(Layout::Tracks, 2);
        out.extend(r.pull(100, 100));
        r.outs(layout, track);
        out.extend(r.pull(4_000, 256));
    }
    assert!(step(&out) <= allowed, "{} of {allowed}", step(&out));
    assert!(channel(&out[out.len() - 1_000 * 10..], 10, 0).iter().any(|x| *x != 0.0));
}

fn pulses(v: &[f32]) -> usize {
    (0..v.len()).filter(|i| v[*i] == PULSE_LEVEL && (*i == 0 || v[i - 1] != PULSE_LEVEL)).count()
}

/// With click sync on only the main out's pair is split, whichever was turned on first; with the
/// tracks alone there is nowhere for a pulse to go and none is sent.
#[test]
fn the_pulse_goes_to_the_main_pair_only_and_never_to_a_track() {
    let full = tape(TRACKS);
    let play = |layout: Layout, channels: usize, click: bool, click_first: bool, at_once: bool| {
        let mut r = Rig::new(&full, 48_000, channels);
        r.send(Command::Seq(SeqCmd::Tempo { bpm: 120.0, follows_tape: true, midi_clock: false, metronome: 0.0 }));
        let click = Command::Seq(SeqCmd::Click(if click { ClickRate::Eighths } else { ClickRate::Off }));
        let outs = Command::Outs(Outs { layout, track: 0 });
        for (k, c) in if click_first { [click, outs] } else { [outs, click] }.into_iter().enumerate() {
            r.send(c);
            if k == 0 && !at_once {
                r.pull(100, 64);
            }
        }
        r.pull(2 * SETTLE, 64);
        r.tape(TapeCmd::Play { reverse: false });
        r.pull(96_000, 256)
    };
    for click_first in [false, true] {
        for at_once in [false, true] {
            let what = format!("click first {click_first}, at once {at_once}");
            for (layout, channels) in [(Layout::MainAndTracks, 10), (Layout::MainAndTracks, 13), (Layout::Tracks, 8)] {
                let split = play(layout, channels, true, click_first, at_once);
                let whole = play(layout, channels, false, click_first, at_once);
                let first = if layout == Layout::Tracks { 0 } else { 2 };
                for c in first..channels {
                    let (a, b) = (channel(&split, channels, c), channel(&whole, channels, c));
                    assert!(a == b, "{what}: channel {} of {channels}", c + 1);
                }
                if first == 2 {
                    assert_eq!(pulses(&channel(&split, channels, 0)), 8, "{what}");
                    let mono: Vec<f32> = whole.chunks(channels).map(|f| 0.5 * (f[0] + f[1])).collect();
                    assert!(channel(&split, channels, 1) == mono, "{what}: the sound is whole beside the pulse");
                }
            }
            let short = play(Layout::Tracks, 4, true, click_first, at_once);
            let plain = play(Layout::Main, 4, true, click_first, at_once);
            assert!(short == plain && pulses(&channel(&short, 4, 2)) == 8, "too few channels: split as ever");
        }
    }
}

#[test]
fn the_pulse_is_not_disturbed_as_the_tracks_come_and_go() {
    let mut r = Rig::new(&tape(TRACKS), 48_000, 10);
    r.send(Command::Seq(SeqCmd::Tempo { bpm: 120.0, follows_tape: true, midi_clock: false, metronome: 0.0 }));
    r.send(Command::Seq(SeqCmd::Click(ClickRate::Eighths)));
    r.tape(TapeCmd::Play { reverse: false });
    let mut out = Vec::new();
    for k in 0..40 {
        r.outs(if k % 2 == 0 { Layout::MainAndTracks } else { Layout::Main }, 0);
        out.extend(r.pull(1_210, 121));
    }
    for (i, x) in channel(&out, 10, 0).iter().enumerate().skip(480) {
        assert_eq!(*x, if i % 12_000 < 240 { PULSE_LEVEL } else { 0.0 }, "frame {i}");
    }
}

/// Turned on in the middle of a chop, the tracks play on as the tape has them and join the next
/// chop; nothing older is heard.
#[test]
fn tracks_asked_for_during_a_chop_never_play_what_was_not_kept() {
    let full = tape(TRACKS);
    let mut plain = Rig::new(&full, 48_000, 8);
    plain.outs(Layout::Tracks, 0);
    plain.pull(SETTLE, 256);
    let mut r = Rig::new(&full, 48_000, 8);
    r.pull(SETTLE, 256);
    for x in [&mut plain, &mut r] {
        x.tape(TapeCmd::Play { reverse: false });
        x.pull(30_000, 250);
    }
    r.tape(TapeCmd::Chop(true));
    for x in [&mut plain, &mut r] {
        x.pull(9_000, 250);
    }
    r.outs(Layout::Tracks, 0);
    for x in [&mut plain, &mut r] {
        x.pull(1_000, 250);
    }
    assert!(r.pull(20_000, 250) == plain.pull(20_000, 250), "the tape itself, not an empty repeat");
    r.tape(TapeCmd::Chop(false));
    for x in [&mut plain, &mut r] {
        x.pull(2_000, 250);
    }
    for x in [&mut plain, &mut r] {
        x.tape(TapeCmd::Chop(true));
    }
    let out = r.pull(20_000, 250);
    assert!(out == plain.pull(20_000, 250));
    let first = channel(&out, 8, 0);
    assert!((12_200..14_000).all(|i| first[i] == first[i - 6_000]), "and the next chop repeats");
}

#[test]
fn an_output_opens_with_its_own_channels_unless_more_are_asked_for_and_offered() {
    for (own, asked, offered, want) in [
        (2, None, &[1, 2, 8, 16][..], 2),
        (10, None, &[10], 10),
        (2, Some(8), &[1, 2, 4, 8, 10, 16], 8),
        (2, Some(10), &[2, 8, 12, 16], 12),
        (2, Some(8), &[1, 2, 4, 6], 2),
        (2, Some(8), &[], 2),
        (18, Some(8), &[2, 8, 18], 18),
    ] {
        assert_eq!(channels_to_open(own, asked, offered), want, "{own} {asked:?} {offered:?}");
    }
}
