//! Recording everything heard back onto a track.

mod common;
mod rig;

use common::{TempDir, noise, sine};
use reel_dsp::Frame;
use reel_tape::pass::PassFile;
use reel_tape::{Tape, TapeCmd, WriteModel, WriterNote};
use rig::{Rig, err_db};

fn tape(dir: &TempDir) -> Tape {
    let mut t = Tape::create(&dir.path().join("tape-1"), "a").unwrap();
    for (k, hz) in [(0, 220.0), (1, 330.0), (3, 500.0)] {
        t.record(k, 0.0, &sine(hz, 6.0, 0.2), |_| 1.0, WriteModel::Resampled);
    }
    t
}

fn solo(r: &mut Rig, track: usize) {
    let gains = std::array::from_fn(|t| [if t == track { 1.0 } else { 0.0 }; 2]);
    r.t.set_gains(gains);
}

fn resample(r: &mut Rig, track: usize, from: f64, keys: &[Frame]) -> (Vec<Frame>, Vec<WriterNote>) {
    r.seek(from);
    r.cmd(TapeCmd::Heard(true));
    r.cmd(TapeCmd::Track(track));
    r.cmd(TapeCmd::Arm { track, still: false });
    r.cmd(TapeCmd::Play { reverse: false });
    let heard = r.run(keys);
    r.cmd(TapeCmd::Stop);
    r.cmd(TapeCmd::Heard(false));
    let notes = r.settle();
    (heard, notes)
}

/// The tape, the keys and a master gain are heard; the track then plays the same within -60 dB,
/// though it was one of those heard.
#[test]
fn the_resampled_track_is_what_was_heard() {
    for rate in [44_100.0f32, 48_000.0] {
        for block in [64, 256, 1000] {
            let dir = TempDir::new("heard");
            let mut r = Rig::new(tape(&dir), rate);
            r.block = block;
            r.master = 0.7;
            let keys = sine(440.0, 3.0, 0.3);
            let (out, notes) = resample(&mut r, 3, 10_000.0, &keys);
            assert!(notes.iter().any(|n| matches!(n, WriterNote::Committed { track: 3, replaced: true, .. })));
            assert_eq!(r.tape.undo_steps().last().unwrap().name, "resample onto track 4");
            solo(&mut r, 3);
            r.silence(4_800);
            let back = r.listen(10_000.0, keys.len());
            let heard: Vec<Frame> = out.iter().map(|f| f.map(|x| x * 0.7)).collect();
            let n = keys.len() - 2_000;
            let err = err_db(&back[2_000..n], &heard[2_000..n]);
            assert!(err < -60.0, "{rate} Hz, blocks of {block}: {err:.1} dB");
        }
    }
}

#[test]
fn what_lies_outside_the_stretch_stays_and_undo_brings_back_the_rest() {
    let dir = TempDir::new("heard-undo");
    let mut r = Rig::new(tape(&dir), 48_000.0);
    let before = r.tape.tracks.clone();
    let was: Vec<Frame> = (0..50_000).step_by(97).map(|p| r.tape.frame_at(3, p)).collect();
    resample(&mut r, 3, 60_000.0, &noise(24_000, 3));
    let now: Vec<Frame> = (0..50_000).step_by(97).map(|p| r.tape.frame_at(3, p)).collect();
    assert_eq!(was, now);
    assert_ne!(r.tape.tracks, before);
    assert!(r.tape.undo());
    assert_eq!(r.tape.tracks, before);
}

/// Going round again would record the track's own copy a second time, so one turn of the loop
/// is all it takes, and nothing past the loop is touched.
#[test]
fn a_resample_in_a_loop_takes_one_turn_and_ends_on_the_loops_end() {
    let dir = TempDir::new("heard-loop");
    let mut r = Rig::new(tape(&dir), 48_000.0);
    let (a, b) = (20_000i64, 64_100i64);
    let after: Vec<Frame> = (b..b + 400).map(|p| r.tape.frame_at(3, p)).collect();
    r.cmd(TapeCmd::LoopSet { start: a, end: b });
    let (_, notes) = resample(&mut r, 3, a as f64, &vec![[0.0; 2]; 48_000 * 3]);
    let spans: Vec<(i64, i64)> = notes
        .iter()
        .filter_map(|n| match n {
            WriterNote::Committed { start, end, .. } => Some((*start, *end)),
            _ => None,
        })
        .collect();
    assert_eq!(spans, [(a, b)]);
    assert_eq!((b..b + 400).map(|p| r.tape.frame_at(3, p)).collect::<Vec<_>>(), after);
}

#[test]
fn the_end_of_the_tape_ends_a_resample_with_its_last_frames_kept() {
    let dir = TempDir::new("heard-end");
    let mut t = tape(&dir);
    t.capacity = 60_000;
    for tr in &mut t.tracks {
        tr.takes.retain(|k| k.start < 60_000);
        tr.takes.iter_mut().for_each(|k| k.len = k.len.min(60_000 - k.start));
    }
    let mut r = Rig::new(t, 44_100.0);
    let (_, notes) = resample(&mut r, 2, 40_000.0, &vec![[0.25; 2]; 44_100]);
    let end = notes.iter().find_map(|n| match n {
        WriterNote::Committed { end, .. } => Some(*end),
        _ => None,
    });
    assert_eq!(end, Some(60_000));
    assert!(r.tape.frame_at(2, 59_900)[0] > 0.2, "{:?}", r.tape.frame_at(2, 59_900));
}

/// Killed mid-way, the pass on disk says it stands in place of the track, so the next start does
/// not add the copy to what it was copied from.
#[test]
fn a_resample_cut_short_is_recovered_in_place_of_the_track() {
    for replace in [true, false] {
        let dir = TempDir::new("heard-crash");
        let mut t = tape(&dir);
        t.save().unwrap();
        let folder = t.folder().unwrap().to_path_buf();
        let old = t.frame_at(3, 30_500);
        let mut pass = PassFile::create(&folder, 3, replace).unwrap();
        pass.write(30_000, &vec![[0.5, 0.25]; 1000]).unwrap();
        drop(pass);
        drop(t);
        let (mut back, report) = Tape::open(&folder).unwrap();
        assert_eq!(report.passes.len(), 1);
        assert_eq!(back.recover(&report.passes[0]).unwrap(), Some((3, 30_000, 31_000)));
        let want = if replace { [0.5, 0.25] } else { [old[0] + 0.5, old[1] + 0.25] };
        assert_eq!(back.frame_at(3, 30_500), want);
        assert!(back.undo());
        assert_eq!(back.frame_at(3, 30_500), old);
    }
}
