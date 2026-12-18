//! The chop's timing in frames, against the same tape played without it.

mod common;
mod rig;

use common::noise;
use reel_dsp::Frame;
use reel_tape::{RATE, Tape, TapeCmd, WriteModel};
use rig::Rig;

const JOIN: f64 = 0.002;

fn rig(rate: f32, block: usize, bpm: f64) -> Rig {
    let mut tape = Tape::new(40 * RATE as i64);
    tape.record(0, 0.0, &noise(30 * RATE as usize, 5), |_| 1.0, WriteModel::Resampled);
    let mut r = Rig::new(tape, rate);
    r.block = block;
    r.t.set_beat(60.0 / bpm * RATE as f64, true);
    r
}

fn play(r: &mut Rig, speed: f64, reverse: bool) {
    r.cmd(TapeCmd::Speed(speed));
    r.cmd(TapeCmd::Play { reverse });
}

/// Every frame of `got` from repeat `k` on is the stretch of `live` that began at `start`, but
/// for the join at the front of each repeat.
fn assert_repeats(got: &[Frame], live: &[Frame], start: f64, every: f64, what: &str) -> usize {
    let join = (JOIN * 48_000.0) as usize + 2;
    let mut repeats = 0;
    for k in 1.. {
        let from = (start + k as f64 * every).round() as usize;
        let to = (start + (k + 1) as f64 * every).round() as usize;
        if to > got.len() {
            return repeats;
        }
        for n in join..to - from {
            assert_eq!(got[from + n], live[start as usize + n], "{what}: repeat {k}, frame {n}");
        }
        repeats += 1;
    }
    repeats
}

#[test]
fn a_chop_repeats_on_the_frame_the_tempo_gives() {
    for rate in [44_100.0f32, 48_000.0] {
        for (block, bpm, note) in [(64, 120.0, 0.25), (256, 97.3, 0.25), (1000, 133.7, 0.125), (441, 60.0, 1.0)] {
            let what = format!("{rate} Hz, blocks of {block}, {bpm} BPM, {note} beats");
            let total = 10 * rate as usize;
            let mut plain = rig(rate, block, bpm);
            play(&mut plain, 1.0, false);
            let live = plain.silence(total);
            let mut r = rig(rate, block, bpm);
            r.cmd(TapeCmd::ChopNote(note));
            play(&mut r, 1.0, false);
            let before = 37 * block + 11 * 1000 / block * block;
            let mut got = r.silence(before);
            r.cmd(TapeCmd::Chop(true));
            got.extend(r.silence(total - before));
            let every = 60.0 / bpm * rate as f64 * note;
            let line = (before as f64 / every).floor() * every;
            let start = line.round();
            assert!((start - line).abs() <= 0.5);
            assert_eq!(got[..before], live[..before], "{what}: before the press");
            let repeats = assert_repeats(&got, &live, start, every, &what);
            assert!(repeats as f64 >= (total - before) as f64 / every - 2.0, "{what}: {repeats} repeats");
        }
    }
}

#[test]
fn the_tape_comes_back_in_time_when_the_chop_is_let_go() {
    let (rate, total) = (48_000.0, 200_000);
    let mut plain = rig(rate, 256, 120.0);
    play(&mut plain, 1.0, false);
    let live = plain.silence(total);
    let mut r = rig(rate, 256, 120.0);
    play(&mut r, 1.0, false);
    r.silence(25_600);
    r.cmd(TapeCmd::Chop(true));
    r.silence(51_200);
    assert!(r.panel.status.chopping());
    r.cmd(TapeCmd::Chop(false));
    let got = r.silence(40_960);
    let from = 25_600 + 51_200;
    assert_eq!(got[128..], live[from + 128..from + 40_960], "the tape ran on underneath");
    assert_ne!(got[..48], live[from..from + 48], "the first milliseconds cross over");
    assert!(!r.panel.status.chopping());
}

#[test]
fn a_chop_follows_the_tapes_speed_and_direction() {
    for (speed, reverse) in [(1.5, false), (0.5, false), (1.0, true), (2.0, true)] {
        let from = 14.0 * RATE as f64 + 1234.0;
        let total = 240_000;
        let mut plain = rig(48_000.0, 256, 110.0);
        plain.seek(from);
        play(&mut plain, speed, reverse);
        let live = plain.silence(total);
        let mut r = rig(48_000.0, 256, 110.0);
        r.seek(from);
        play(&mut r, speed, reverse);
        let before = 30_208;
        let mut got = r.silence(before);
        r.cmd(TapeCmd::Chop(true));
        got.extend(r.silence(total - before));
        let step = 60.0 / 110.0 * RATE as f64 * 0.25;
        let per_frame = speed * RATE as f64 / 48_000.0;
        let every = step / per_frame;
        let head = from + before as f64 * if reverse { -per_frame } else { per_frame };
        let past = if reverse { (head / step).ceil() * step - head } else { head - (head / step).floor() * step };
        let start = (before as f64 - (past / per_frame).round()).round();
        let n = assert_repeats(&got, &live, start, every, &format!("speed {speed}, reverse {reverse}"));
        assert!(n >= 5, "{n}");
    }
}

#[test]
fn a_chop_never_repeats_what_played_before_a_jump() {
    let mut r = rig(48_000.0, 256, 120.0);
    play(&mut r, 1.0, false);
    r.silence(20_480);
    let to = 10.0 * RATE as f64 + 3000.0;
    r.seek(to);
    let mut plain = rig(48_000.0, 256, 120.0);
    plain.seek(to);
    play(&mut plain, 1.0, false);
    let live = plain.silence(96_000);
    r.cmd(TapeCmd::Chop(true));
    let got = r.silence(72_192);
    let every = 6000.0;
    let next = (1.0 - (to / (0.125 * RATE as f64)).fract()) * every;
    let join = 100;
    let first = next.round() as usize;
    let shift = 256;
    let begins = first - shift;
    assert_eq!(got[..begins + 6000], live[shift..first + 6000], "the tape until the first whole stretch has passed");
    assert_eq!(got[begins + 6000 + join..begins + 12_000], live[first + join..first + 6000]);
}

#[test]
fn a_stopped_tape_ends_the_repeats_and_a_tempo_change_moves_the_next_one() {
    let mut r = rig(48_000.0, 256, 120.0);
    play(&mut r, 1.0, false);
    r.cmd(TapeCmd::Chop(true));
    r.silence(25_600);
    r.cmd(TapeCmd::Stop);
    r.silence(512);
    assert!(r.silence(48_000).iter().all(|f| *f == [0.0; 2]), "nothing sounds once the tape stands");
    let mut r = rig(48_000.0, 240, 120.0);
    play(&mut r, 1.0, false);
    let mut got = r.silence(240);
    r.cmd(TapeCmd::Chop(true));
    got.extend(r.silence(11_760));
    r.t.set_beat(60.0 / 90.0 * RATE as f64, true);
    got.extend(r.silence(48_000));
    let stretch = got[..6000].to_vec();
    let same = |at: usize, n: usize| got[at + 100..at + n] == stretch[100..n];
    assert!(same(6000, 6000) && same(12_000, 6000) && !same(18_000, 6000), "8000 frames a repeat at 90 BPM");
    assert!(same(20_000, 6000) && same(28_000, 6000), "from the first repeat after the change");
}

#[test]
fn a_stretch_too_long_to_keep_is_halved_until_it_fits() {
    let mut r = rig(48_000.0, 256, 20.0);
    r.cmd(TapeCmd::ChopNote(1.0));
    play(&mut r, 0.5, false);
    r.cmd(TapeCmd::Chop(true));
    let got = r.silence(48_000 * 12);
    let three = 48_000 * 3;
    assert_eq!(got[three + 100..2 * three], got[100..three], "six seconds become three");
}

/// A 100 Hz tone moves at most 0.0066 a frame; a hard cut to another phase would step by up
/// to 1.
#[test]
fn the_joins_of_a_chop_do_not_click() {
    let mut tape = Tape::new(20 * RATE as i64);
    tape.record(0, 0.0, &common::sine(100.0, 10.0, 0.5), |_| 1.0, WriteModel::Resampled);
    let mut r = Rig::new(tape, 48_000.0);
    r.t.set_beat(60.0 / 97.3 * RATE as f64, true);
    play(&mut r, 1.0, false);
    r.silence(9_984);
    r.cmd(TapeCmd::Chop(true));
    let mut got = r.silence(96_000);
    r.cmd(TapeCmd::Chop(false));
    got.extend(r.silence(9_600));
    let step = got.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0f32, f32::max);
    assert!(step < 0.03, "a step of {step}");
}
