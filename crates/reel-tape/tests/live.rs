mod common;
mod rig;

use common::{TempDir, noise, sine};
use reel_dsp::Frame;
use reel_tape::{RATE, Tape, TapeCmd, WriteModel, WriterNote};
use rig::{Rig, err_db};

fn disk_tape(dir: &TempDir) -> Tape {
    Tape::create(&dir.path().join("tape-1"), "live").unwrap()
}

fn phrase(seed: u32, secs: f64) -> Vec<Frame> {
    let mut v = sine(220.0 * (1.0 + seed as f64), secs, 0.3);
    let hiss = noise(v.len(), seed);
    for (x, n) in v.iter_mut().zip(hiss) {
        x[0] += 0.05 * n[0];
        x[1] += 0.05 * n[1];
    }
    v
}

#[test]
fn record_overdub_and_a_second_track_match_the_offline_tape() {
    let dir = TempDir::new("live-record");
    let mut r = Rig::new(disk_tape(&dir), RATE as f32);
    let (a, b, c) = (phrase(1, 1.0), phrase(2, 0.7), phrase(3, 1.3));
    let n1 = r.record(0, 4410.0, &a);
    assert!(
        matches!(n1[..], [WriterNote::Committed { track: 0, start: 4410, .. }, WriterNote::Ended { track: 0 }]),
        "{n1:?}"
    );
    r.record(0, 8820.0, &b);
    r.record(1, 0.0, &c);

    let mut offline = Tape::new(Tape::default().capacity);
    offline.record(0, 4410.0, &a, |_| 1.0, WriteModel::Resampled);
    offline.record(0, 8820.0, &b, |_| 1.0, WriteModel::Resampled);
    offline.record(1, 0.0, &c, |_| 1.0, WriteModel::Resampled);
    let frames = 2 * RATE as usize;
    let want = offline.play(0.0, frames, |_| 1.0);
    let got = r.listen(0.0, frames);
    let e = err_db(&got, &want);
    assert!(e < -90.0, "real-time render differs from the offline tape by {e:.1} dB");
    assert_eq!(
        r.tape.undo_steps().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["record track 1", "record track 1", "record track 2"]
    );
    assert_eq!(r.panel.status.misses(), 0, "every block was loaded before it played");
    assert_eq!(r.panel.status.lost(), 0);
    assert!(reel_tape::pass::pass_files(dir.path().join("tape-1").as_path()).unwrap().is_empty());
}

fn recorded(dir: &TempDir) -> (Rig, Vec<Frame>) {
    let mut r = Rig::new(disk_tape(dir), RATE as f32);
    let a = phrase(4, 2.0);
    r.record(0, 44_100.0, &a);
    (r, a)
}

fn max_diff(a: &[Frame], b: &[Frame]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x[0] - y[0]).abs().max((x[1] - y[1]).abs())).fold(0.0, f32::max)
}

#[test]
fn reverse_plays_the_same_frames_backwards() {
    let dir = TempDir::new("live-reverse");
    let (mut r, _) = recorded(&dir);
    let end = 44_100 + 88_200;
    r.seek(end as f64);
    r.cmd(TapeCmd::Play { reverse: true });
    let got = r.silence(44_100);
    r.cmd(TapeCmd::Stop);
    let want: Vec<Frame> = (0..44_100).map(|k| r.tape.frame_at(0, end - k as i64)).collect();
    assert!(max_diff(&got, &want) < 1e-6, "reverse differs by {}", max_diff(&got, &want));
    assert_eq!(r.panel.status.misses(), 0);
}

#[test]
fn loops_wrap_on_the_frame_both_ways_with_no_misses() {
    let dir = TempDir::new("live-loop");
    let (mut r, _) = recorded(&dir);
    let (a, b) = (50_000i64, 70_000i64);
    r.cmd(TapeCmd::LoopSet { start: a, end: b });
    r.seek(a as f64);
    r.cmd(TapeCmd::Play { reverse: false });
    let got = r.silence(3 * (b - a) as usize);
    let want: Vec<Frame> = (0..got.len()).map(|k| r.tape.frame_at(0, a + k as i64 % (b - a))).collect();
    assert!(max_diff(&got, &want) < 1e-6, "forward loop differs by {}", max_diff(&got, &want));
    r.cmd(TapeCmd::Stop);
    r.seek(b as f64 - 1.0);
    r.cmd(TapeCmd::Play { reverse: true });
    let got = r.silence(3 * (b - a) as usize);
    let want: Vec<Frame> = (0..got.len()).map(|k| r.tape.frame_at(0, b - 1 - k as i64 % (b - a))).collect();
    assert!(max_diff(&got, &want) < 1e-6, "reverse loop differs by {}", max_diff(&got, &want));
    assert_eq!(r.panel.status.misses(), 0, "blocks at the loop start were loaded before each wrap");
}

#[test]
fn the_tape_stops_at_either_end_even_when_started_there() {
    let dir = TempDir::new("live-edges");
    let mut r = Rig::new(disk_tape(&dir), RATE as f32);
    let cap = r.tape.capacity as f64;
    for (from, reverse, edge) in [
        (cap, false, reel_tape::live::EDGE_END),
        (cap - 100.0, false, reel_tape::live::EDGE_END),
        (0.0, true, reel_tape::live::EDGE_START),
    ] {
        r.seek(from);
        r.cmd(TapeCmd::Play { reverse });
        r.silence(2048);
        let h = r.panel.status.head();
        assert!((0.0..=cap).contains(&h), "head {h} left the tape");
        assert_eq!(r.panel.status.state(), reel_tape::live::STOPPED);
        assert_eq!(r.panel.status.take_edge(), Some(edge));
    }
    r.seek(cap);
    r.cmd(TapeCmd::Wind(1));
    r.silence(512);
    assert!(r.panel.status.head() <= cap);
}

#[test]
fn stop_arm_and_play_in_one_block_records_again() {
    let dir = TempDir::new("live-rearm");
    let mut r = Rig::new(disk_tape(&dir), RATE as f32);
    r.seek(0.0);
    r.cmd(TapeCmd::Arm { track: 0, still: false });
    r.cmd(TapeCmd::Play { reverse: false });
    r.run(&phrase(5, 0.5));
    r.cmd(TapeCmd::Stop);
    r.cmd(TapeCmd::Arm { track: 1, still: false });
    r.cmd(TapeCmd::Play { reverse: false });
    r.run(&phrase(6, 0.5));
    r.cmd(TapeCmd::Stop);
    let notes = r.settle();
    let tracks: Vec<usize> = notes
        .iter()
        .filter_map(|n| match n {
            WriterNote::Committed { track, .. } => Some(*track),
            _ => None,
        })
        .collect();
    assert_eq!(tracks, [0, 1], "{notes:?}");
}

#[test]
fn a_stalled_writer_still_gets_the_start_and_end_of_a_pass() {
    let dir = TempDir::new("live-stall");
    let config = reel_tape::live::LiveConfig { ring: 1024, ..Default::default() };
    let mut r = Rig::with(disk_tape(&dir), RATE as f32, config);
    r.seek(0.0);
    r.cmd(TapeCmd::Arm { track: 2, still: false });
    r.cmd(TapeCmd::Play { reverse: false });
    let input = phrase(7, 0.5);
    let mut out = vec![[0.0f32; 2]; 256];
    for block in input.chunks(256) {
        r.t.process(block, &mut out[..block.len()]);
    }
    r.cmd(TapeCmd::Stop);
    for _ in 0..40 {
        r.t.process(&[[0.0; 2]; 256], &mut out);
    }
    let notes = r.settle();
    assert!(matches!(notes[..], [WriterNote::Committed { track: 2, .. }, WriterNote::Ended { track: 2 }]), "{notes:?}");
    assert!(r.panel.status.lost() > 0, "the overrun is counted, so the panel can say why");
}

#[test]
fn a_pass_left_by_a_crash_is_recovered_once() {
    let dir = TempDir::new("live-crash");
    let folder = dir.path().join("tape-1");
    let input = phrase(8, 1.5);
    {
        let mut r = Rig::new(disk_tape(&dir), RATE as f32);
        r.seek(1000.0);
        r.cmd(TapeCmd::Arm { track: 3, still: false });
        r.cmd(TapeCmd::Play { reverse: false });
        r.run(&input);
        while r.w.pump() {}
    }
    let (mut tape, report) = Tape::open(&folder).unwrap();
    assert_eq!(report.passes.len(), 1);
    let (track, start, end) = tape.recover(&report.passes[0]).unwrap().unwrap();
    assert_eq!((track, start), (3, 1000));
    assert!(end - start > input.len() as i64 - 20_000, "kept {} of {} frames", end - start, input.len());
    let k = 5000;
    assert!(max_diff(&[tape.frame_at(3, 1000 + k)], &[input[k as usize]]) < 1e-6);
    assert!(reel_tape::pass::pass_files(&folder).unwrap().is_empty());
    let (again, report) = Tape::open(&folder).unwrap();
    assert!(report.passes.is_empty());
    assert_eq!(again.undo_steps().last().map(|s| s.name.as_str()), Some("recover track 4"));
}

#[test]
fn a_stored_pass_is_not_added_twice() {
    let dir = TempDir::new("live-twice");
    let folder = dir.path().join("tape-1");
    let input = phrase(9, 0.5);
    let kept = {
        let mut r = Rig::new(disk_tape(&dir), RATE as f32);
        r.seek(0.0);
        r.cmd(TapeCmd::Arm { track: 0, still: false });
        r.cmd(TapeCmd::Play { reverse: false });
        r.run(&input);
        r.cmd(TapeCmd::Stop);
        r.silence(8192);
        while r.w.pump() {}
        let notes = r.panel.notes();
        let Some(WriterNote::Committed { start, end, chunk, pass, .. }) = notes.into_iter().next() else {
            panic!("no commit")
        };
        (start, end, chunk, pass)
    };
    let (start, end, chunk, pass) = kept;
    let (mut tape, report) = Tape::open(&folder).unwrap();
    assert_eq!(report.passes, std::slice::from_ref(&pass));
    let copy = folder.join("copy.pass");
    std::fs::copy(&pass, &copy).unwrap();
    assert_eq!(tape.recover(&pass).unwrap(), Some((0, start, end)), "stored but not yet named: adopt the chunk");
    assert_eq!(tape.tracks[0].takes[0].chunk, chunk);
    let before = tape.frame_at(0, 4000);
    assert_eq!(tape.recover(&copy).unwrap(), None, "named already: just delete the pass");
    assert_eq!(tape.frame_at(0, 4000), before);
    assert!(!copy.exists());
}

#[test]
fn half_speed_and_a_speed_change_match_the_offline_tape() {
    let dir = TempDir::new("live-speed");
    let mut r = Rig::new(disk_tape(&dir), RATE as f32);
    let a = phrase(10, 1.0);
    r.cmd(TapeCmd::Speed(0.5));
    r.record(0, 0.0, &a);
    let mut offline = Tape::new(Tape::default().capacity);
    offline.record(0, 0.0, &a, |_| 0.5, WriteModel::Resampled);
    r.cmd(TapeCmd::Speed(1.0));
    let want = offline.play(0.0, 22_050, |_| 1.0);
    let got = r.listen(0.0, 22_050);
    let e = err_db(&got, &want);
    assert!(e < -90.0, "half-speed recording differs by {e:.1} dB");

    r.seek(0.0);
    r.cmd(TapeCmd::Play { reverse: false });
    r.silence(4096);
    r.cmd(TapeCmd::Speed(2.0));
    let got = r.silence(4096);
    r.cmd(TapeCmd::Stop);
    let coef = reel_tape::glide_coef(RATE as f64);
    let mut v = 1.0;
    let speeds: Vec<f64> = (0..8192)
        .map(|k| {
            if k >= 4096 {
                v = reel_tape::glide(v, 2.0, coef);
            }
            v
        })
        .collect();
    let want = offline.play(0.0, 8192, |k| speeds[k]);
    let e = err_db(&got, &want[4096..]);
    assert!(e < -90.0, "the speed glide differs from the shared glide by {e:.1} dB");
}

#[test]
fn at_48k_a_second_of_input_is_a_second_of_tape_at_the_same_pitch() {
    let dir = TempDir::new("live-48k");
    let mut r = Rig::new(disk_tape(&dir), 48_000.0);
    let n = 48_000;
    let tone: Vec<Frame> = (0..n)
        .map(|i| {
            let v = 0.4 * (std::f64::consts::TAU * 440.0 * i as f64 / 48_000.0).sin() as f32;
            [v, v]
        })
        .collect();
    let notes = r.record(1, 0.0, &tone);
    let Some(WriterNote::Committed { start, end, .. }) = notes.first() else { panic!("{notes:?}") };
    assert!(((end - start) - RATE as i64).abs() < 64, "{} tape frames for one second", end - start);
    let played = r.tape.play(2000.0, 40_000, |_| 1.0);
    let ups = played.windows(2).filter(|w| w[0][0] <= 0.0 && w[1][0] > 0.0).count() as f64;
    let hz = ups * RATE as f64 / 40_000.0;
    assert!((hz - 440.0).abs() < 2.0, "tape holds {hz:.1} Hz");
}

#[test]
fn each_time_round_a_recording_loop_is_its_own_undo_step() {
    let dir = TempDir::new("live-loop-rec");
    let mut r = Rig::new(disk_tape(&dir), RATE as f32);
    let (a, b) = (10_000i64, 30_000i64);
    r.cmd(TapeCmd::LoopSet { start: a, end: b });
    let input = phrase(11, 1.2);
    let notes = r.record(0, a as f64, &input);
    let commits = notes.iter().filter(|n| matches!(n, WriterNote::Committed { .. })).count();
    assert!(commits >= 3, "{notes:?}");
    assert!(r.tape.undo_steps().iter().all(|s| s.name == "record track 1"));
    assert_eq!(r.tape.undo_steps().len(), commits);
    let t = &r.tape.tracks[0];
    assert!(t.takes.iter().all(|k| k.start >= a - 64 && k.end() <= b + 64), "{:?}", t.takes);
    assert_eq!(r.panel.status.misses(), 0);
}

#[test]
fn break_mutes_the_tape_within_five_milliseconds_and_keeps_it_moving() {
    let dir = TempDir::new("live-break");
    let (mut r, _) = recorded(&dir);
    r.seek(50_000.0);
    r.cmd(TapeCmd::Play { reverse: false });
    r.silence(1024);
    r.cmd(TapeCmd::Break(true));
    let out = r.silence(4096);
    let fade = (0.005 * RATE as f64) as usize + 1;
    assert!(out[fade..].iter().all(|f| f[0] == 0.0 && f[1] == 0.0), "tape still heard after the fade");
    assert!(out[..8].iter().any(|f| f[0] != 0.0), "the fade starts from sound");
    let h = r.panel.status.head();
    assert!((h - (50_000.0 + 1024.0 + 4096.0)).abs() < 1.0, "head at {h}");
    r.cmd(TapeCmd::Break(false));
    let back = r.silence(1024);
    assert!(back[fade..].iter().any(|f| f[0] != 0.0));
    r.cmd(TapeCmd::Stop);
}

#[test]
fn scrubbing_moves_the_head_by_the_turn_and_records_only_what_it_crosses() {
    let dir = TempDir::new("live-scrub");
    let mut r = Rig::new(disk_tape(&dir), RATE as f32);
    r.seek(20_000.0);
    r.cmd(TapeCmd::Scrub(3000.0));
    r.silence(8192);
    assert!((r.panel.status.head() - 23_000.0).abs() < 0.5, "head {}", r.panel.status.head());
    r.cmd(TapeCmd::Arm { track: 0, still: true });
    r.cmd(TapeCmd::Scrub(-2000.0));
    r.run(&vec![[0.2, 0.2]; 8192]);
    r.cmd(TapeCmd::Stop);
    let notes = r.settle();
    let Some(WriterNote::Committed { start, end, .. }) = notes.first() else { panic!("{notes:?}") };
    assert!(*start >= 21_000 - 64 && *end <= 23_000 + 64, "wrote {start}..{end} for a turn over 21000..23000");
    assert_eq!(r.tape.frame_at(0, 19_000), [0.0, 0.0]);
    assert_eq!(r.tape.frame_at(0, 25_000), [0.0, 0.0]);
    assert_ne!(r.tape.frame_at(0, 22_000), [0.0, 0.0]);
}

#[test]
fn threads_record_and_commit_without_pumping() {
    let dir = TempDir::new("live-threads");
    let tape = disk_tape(&dir);
    let (panel, audio, w) = reel_tape::live::link(Default::default());
    let mut t = reel_tape::Transport::new(RATE as f32, audio);
    panel.set_tape(tape.shared_store(), tape.snapshot(), tape.capacity, tape.folder().map(|p| p.to_path_buf()));
    let threads = w.spawn().unwrap();
    let mut out = vec![[0.0f32; 2]; 512];
    let wait = |t: &mut reel_tape::Transport, out: &mut Vec<Frame>| {
        t.process(&[[0.0; 2]; 512], out);
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    for _ in 0..20 {
        wait(&mut t, &mut out);
    }
    t.apply(TapeCmd::CountIn { beats: 0, bpm: 120.0 });
    t.apply(TapeCmd::Arm { track: 0, still: false });
    t.apply(TapeCmd::Play { reverse: false });
    for block in phrase(12, 1.0).chunks(512) {
        t.process(block, &mut out[..block.len()]);
    }
    t.apply(TapeCmd::Stop);
    let mut notes = Vec::new();
    for _ in 0..2000 {
        wait(&mut t, &mut out);
        notes.extend(panel.notes());
        if !notes.is_empty() {
            break;
        }
    }
    assert!(matches!(notes[..], [WriterNote::Committed { track: 0, .. }, WriterNote::Ended { track: 0 }]), "{notes:?}");
    assert!(threads.alive());
    drop(panel);
    drop(threads);
}

#[test]
fn moving_the_head_while_recording_starts_a_new_pass_where_it_lands() {
    let dir = TempDir::new("live-jump");
    let mut r = Rig::new(disk_tape(&dir), RATE as f32);
    r.seek(100_000.0);
    r.cmd(TapeCmd::Arm { track: 0, still: false });
    r.cmd(TapeCmd::Play { reverse: false });
    r.run(&vec![[0.25, 0.25]; 8192]);
    r.cmd(TapeCmd::LoopSet { start: 10_000, end: 30_000 });
    r.run(&vec![[0.25, 0.25]; 8192]);
    r.cmd(TapeCmd::Locate(60_000.0));
    r.run(&vec![[0.25, 0.25]; 4096]);
    r.cmd(TapeCmd::Stop);
    let notes = r.settle();
    let ranges: Vec<(i64, i64)> = notes
        .iter()
        .filter_map(|n| match n {
            WriterNote::Committed { start, end, .. } => Some((*start, *end)),
            _ => None,
        })
        .collect();
    assert_eq!(ranges.len(), 3, "{notes:?}");
    assert!(ranges[0].0 >= 100_000 - 64 && ranges[0].1 <= 100_000 + 8192 + 64, "{ranges:?}");
    assert!(ranges[1].0 >= 10_000 - 64 && ranges[1].1 <= 18_192 + 64, "{ranges:?}");
    assert!(ranges[2].0 >= 60_000 - 64 && ranges[2].1 <= 64_096 + 64, "{ranges:?}");
    assert_eq!(r.tape.frame_at(0, 100_000 + 9000), [0.0, 0.0], "nothing landed past the old head");
    assert!(r.tape.frame_at(0, 12_000)[0] > 0.2);
}

#[test]
fn record_level_sets_what_is_heard_only_while_recording() {
    let dir = TempDir::new("live-level");
    let mut r = Rig::new(disk_tape(&dir), RATE as f32);
    r.cmd(TapeCmd::Level(0.0));
    let heard = r.run(&vec![[0.5, 0.5]; 512]);
    assert_eq!(heard[300], [0.5, 0.5], "the keys are heard at full level when nothing is armed");
    r.cmd(TapeCmd::Arm { track: 0, still: false });
    let armed = r.run(&vec![[0.5, 0.5]; 512]);
    assert_eq!(armed[300], [0.0, 0.0], "armed: heard at the record level");
}

/// Runs the threads at the pace of a 48 kHz device with 256-frame buffers: three tracks play
/// while a fourth records, then measures the callback's time per block, the ring's high-water
/// mark and how long the writer takes from STOP to the stored chunk.
#[test]
fn measured_at_device_pace_with_threads() {
    use std::time::{Duration, Instant};
    let dir = TempDir::new("live-measure");
    let mut tape = disk_tape(&dir);
    for t in 0..3 {
        tape.record(t, 0.0, &phrase(20 + t as u32, 2.0), |_| 1.0, WriteModel::Resampled);
    }
    let (panel, audio, w) = reel_tape::live::link(Default::default());
    let mut tr = reel_tape::Transport::new(48_000.0, audio);
    panel.set_tape(tape.shared_store(), tape.snapshot(), tape.capacity, tape.folder().map(|p| p.to_path_buf()));
    let threads = w.spawn().unwrap();
    let block = 256;
    let period = Duration::from_secs_f64(block as f64 / 48_000.0);
    let input = phrase(30, 2.0);
    let mut out = vec![[0.0f32; 2]; block];
    let mut times = Vec::new();
    let mut run = |tr: &mut reel_tape::Transport, blocks: usize, input: Option<&[Frame]>, times: &mut Vec<f64>| {
        for k in 0..blocks {
            let due = Instant::now() + period;
            let i = match input {
                Some(v) => &v[(k * block) % (v.len() - block)..][..block],
                None => &[[0.0f32; 2]; 256][..],
            };
            let t0 = Instant::now();
            tr.process(i, &mut out);
            times.push(t0.elapsed().as_secs_f64());
            while Instant::now() < due {
                std::thread::yield_now();
            }
        }
    };
    tr.apply(TapeCmd::CountIn { beats: 0, bpm: 120.0 });
    run(&mut tr, 40, None, &mut times);
    tr.apply(TapeCmd::Arm { track: 3, still: false });
    tr.apply(TapeCmd::Play { reverse: false });
    run(&mut tr, 280, Some(&input), &mut times);
    tr.apply(TapeCmd::Stop);
    let stopped = Instant::now();
    let mut commit = None;
    for _ in 0..400 {
        run(&mut tr, 1, None, &mut times);
        if panel.notes().iter().any(|n| matches!(n, WriterNote::Committed { .. })) {
            commit = Some(stopped.elapsed());
            break;
        }
    }
    let commit = commit.expect("the pass was stored");
    let st = &panel.status;
    times.sort_by(f64::total_cmp);
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    let p99 = times[times.len() * 99 / 100];
    let max = times[times.len() - 1];
    let budget = period.as_secs_f64();
    println!(
        "callback per 256-frame block: mean {:.1} us ({:.2}% of a core), p99 {:.1} us, max {:.1} us; \
         ring high-water {} of {} frames; STOP to stored chunk {:.0} ms; misses {}; lost {}",
        mean * 1e6,
        100.0 * mean / budget,
        p99 * 1e6,
        max * 1e6,
        st.ring_high(),
        2 * 4 * RATE,
        commit.as_secs_f64() * 1e3,
        st.misses(),
        st.lost()
    );
    assert_eq!(st.lost(), 0);
    assert_eq!(st.misses(), 0);
    assert!(commit < Duration::from_secs(2));
    drop(panel);
    drop(threads);
}
