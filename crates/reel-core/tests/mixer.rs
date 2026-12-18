//! The mixer and master in the callback: each track's level, pan and mute measured on a
//! four-track tape, the resting mix leaving the sound alone, and a recorded mixdown equal to
//! the offline one.

use reel_core::bounce;
use reel_core::mixdown::{MixNote, MixdownCmd, Order, mixdown_link, repair};
use reel_core::mixer::{Mix, MixShared};
use reel_core::{Command, Machine, Render};
use reel_dsp::Frame;
use reel_dsp::analysis::{db, error_db, tone};
use reel_tape::live::{LiveConfig, LivePanel, Workers, link};
use reel_tape::{MemStore, RATE, Tape, TapeCmd, WriteModel};
use std::sync::Arc;

const OUT: u32 = 48_000;
const HZ: [f64; 4] = [200.0, 300.0, 500.0, 700.0];

/// A tape whose track `t` holds two seconds of a sine at `HZ[t]`, amplitude 0.2.
fn four_tracks() -> Tape {
    let mut tape = Tape::with_store(Tape::default().capacity, Arc::new(MemStore::new()));
    for (t, hz) in HZ.iter().enumerate() {
        let x: Vec<Frame> = (0..2 * RATE as usize)
            .map(|i| {
                let v = 0.2 * (std::f64::consts::TAU * hz * i as f64 / RATE as f64).sin() as f32;
                [v, v]
            })
            .collect();
        tape.record(t, 0.0, &x, |_| 1.0, WriteModel::Resampled);
    }
    tape
}

struct Rig {
    m: Machine,
    _panel: LivePanel,
    workers: Workers,
}

fn rig(tape: &Tape) -> Rig {
    let (panel, audio, mut workers) = link(LiveConfig::default());
    let mut m = Machine::new(OUT as f32, audio);
    panel.set_tape(tape.shared_store(), tape.snapshot(), tape.capacity, None);
    while workers.pump() {}
    m.render(&mut [0.0; 2], 2);
    Rig { m, _panel: panel, workers }
}

impl Rig {
    fn play(&mut self, frames: usize) -> Vec<Frame> {
        let mut out = vec![0.0f32; frames * 2];
        for chunk in out.chunks_mut(256 * 2) {
            self.workers.pump();
            self.m.render(chunk, 2);
        }
        out.chunks(2).map(|f| [f[0], f[1]]).collect()
    }
}

fn levels(x: &[Frame], c: usize) -> [f64; 4] {
    let ch: Vec<f32> = x.iter().map(|f| f[c]).collect();
    HZ.map(|hz| db(tone(&ch, hz, OUT as f64)))
}

fn played(mix: Option<Mix>) -> Vec<Frame> {
    let tape = four_tracks();
    let mut r = rig(&tape);
    if let Some(mix) = mix {
        r.m.apply(Command::Mix(mix));
    }
    r.m.apply(Command::Tape(TapeCmd::Play { reverse: false }));
    r.play(OUT as usize)
}

#[test]
fn the_resting_mix_leaves_the_tape_exactly_as_it_was() {
    assert_eq!(played(Some(Mix::default())), played(None));
}

#[test]
fn level_pan_and_mute_act_on_their_own_track_only() {
    let base = played(None);
    let mut mix = Mix::default();
    mix.tracks[1].level = 40.0;
    mix.tracks[2].mute = true;
    mix.tracks[0].pan = -1.0;
    let got = played(Some(mix));
    let settle = 4_800;
    let (b, l, r) = (levels(&base[settle..], 0), levels(&got[settle..], 0), levels(&got[settle..], 1));
    assert!((l[1] - b[1] + 12.04).abs() < 0.2, "level 40 is -12 dB: {:.2}", l[1] - b[1]);
    assert!(l[2] - b[2] < -80.0, "a muted track is gone: {:.1}", l[2] - b[2]);
    assert!((l[0] - b[0] - 3.01).abs() < 0.2, "panned hard left: +3 dB on the left, {:.2}", l[0] - b[0]);
    assert!(r[0] - b[0] < -80.0, "and nothing on the right: {:.1}", r[0] - b[0]);
    assert!((l[3] - b[3]).abs() < 0.05 && (r[3] - b[3]).abs() < 0.05, "track 4 is untouched");
}

#[test]
fn each_tracks_level_is_reported_after_its_gain() {
    let tape = four_tracks();
    let mut r = rig(&tape);
    let shared = r.m.mix_shared();
    let mut mix = Mix::default();
    mix.tracks[3].mute = true;
    mix.tracks[1].level = 40.0;
    r.m.apply(Command::Mix(mix));
    r.m.apply(Command::Tape(TapeCmd::Play { reverse: false }));
    r.play(9_600);
    let _ = shared.take_levels();
    r.play(4_800);
    let (tracks, out, reduction) = shared.take_levels();
    assert!((tracks[0] - 0.2).abs() < 0.01, "{tracks:?}");
    assert!((tracks[1] - 0.05).abs() < 0.005, "level 40 is a quarter: {tracks:?}");
    assert_eq!(tracks[3], 0.0, "muted");
    assert!(out[0] > 0.3 && out[1] > 0.3, "{out:?}");
    assert_eq!(reduction, 0.0);
    assert_eq!(shared.take_levels().0, [0.0; 4], "taking them starts again");
}

#[test]
fn the_master_drive_and_eq_reach_the_output() {
    let base = played(None);
    let mut mix = Mix::default();
    mix.eq.values = [0.5, 0.5, 0.0];
    mix.out.drive = 0.6;
    let got = played(Some(mix));
    let (b, g) = (levels(&base[9_600..], 0), levels(&got[9_600..], 0));
    assert!(g[0] - b[0] > 3.0, "the drive lifts the quiet sum: {:.2}", g[0] - b[0]);
    assert!(got.iter().all(|f| f[0].abs() <= reel_dsp::mix::CEILING + 1e-4), "and holds its ceiling");
    let mut mix = Mix::default();
    mix.out.left = 0.0;
    let silent_left = played(Some(mix));
    assert!(silent_left[9_600..].iter().all(|f| f[0].abs() < 1e-4), "master left at 0 silences the left");
}

fn temp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("reelsynth-mixer-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_recorded_mixdown_equals_the_offline_one() {
    let dir = temp("rec");
    let tape = four_tracks();
    let shared = MixShared::new();
    let (panel, audio, mut worker) = mixdown_link(OUT, shared.clone());
    let (tpanel, taudio, mut workers) = link(LiveConfig::default());
    let mut m = Machine::new(OUT as f32, taudio).with_mixdown(audio, shared.clone());
    tpanel.set_tape(tape.shared_store(), tape.snapshot(), tape.capacity, None);
    while workers.pump() {}
    m.render(&mut [0.0; 2], 2);
    let mut mix = Mix::default();
    mix.tracks[0].level = 60.0;
    mix.tracks[2].pan = 0.7;
    mix.eq.values = [0.8, 0.4, 0.6];
    mix.fx.on = true;
    mix.out.drive = 0.4;
    m.apply(Command::Mix(mix));
    let mut settle = vec![0.0f32; OUT as usize * 2];
    m.render(&mut settle, 2);
    let dest = dir.join("mixdown-1.wav");
    panel.record(dir.join("mixdown-1.new.wav"), dest.clone(), OUT);
    worker.step();
    m.apply(Command::Mixdown(MixdownCmd::Record(true)));
    m.apply(Command::Tape(TapeCmd::Play { reverse: false }));
    let offline = bounce::mixdown(&tape, &mix, 120.0, OUT);
    let mut buf = vec![0.0f32; 256 * 2];
    for _ in 0..offline.len().div_ceil(256) {
        workers.pump();
        worker.step();
        m.render(&mut buf, 2);
    }
    m.apply(Command::Mixdown(MixdownCmd::Record(false)));
    m.render(&mut buf, 2);
    panel.send(Order::Finish);
    while worker.step() {}
    let notes = panel.notes();
    assert!(matches!(notes.as_slice(), [MixNote::Stored { .. }]), "{notes:?}");
    let got = reel_dsp::wav::read(&std::fs::read(&dest).unwrap()).unwrap();
    assert_eq!(got.rate, OUT);
    assert!(got.frames.len() >= offline.len(), "{} {}", got.frames.len(), offline.len());
    let l = |x: &[Frame]| x.iter().map(|f| f[0]).collect::<Vec<f32>>();
    let err = error_db(&l(&got.frames[..offline.len()]), &l(&offline));
    assert!(err < -90.0, "recorded against offline: {err:.1} dB");
    assert!(!dir.join("mixdown-1.new.wav").exists(), "the unfinished file is moved into place");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unfinished_mixdown_is_repaired_from_what_it_holds() {
    let dir = temp("repair");
    let shared = MixShared::new();
    let (panel, mut audio, mut worker) = mixdown_link(OUT, shared.clone());
    let dest = dir.join("mixdown-2.wav");
    let tmp = dir.join("mixdown-2.new.wav");
    panel.record(tmp.clone(), dest.clone(), OUT);
    worker.step();
    audio.apply(MixdownCmd::Record(true));
    let ramp: Vec<Frame> = (0..70_000).map(|i| [i as f32 / 70_000.0, -(i as f32) / 70_000.0]).collect();
    for c in ramp.chunks(1_000) {
        audio.record(c);
        worker.step();
    }
    std::mem::forget(worker);
    std::mem::forget(panel);
    assert!(!dest.exists(), "nothing replaces the slot until the mixdown is stored");
    let frames = repair(&tmp, &dest).unwrap();
    assert_eq!(frames, 70_000);
    let back = reel_dsp::wav::read(&std::fs::read(&dest).unwrap()).unwrap();
    assert_eq!(back.frames, ramp, "every frame written comes back");
    assert!(repair(&dir.join("missing.wav"), &dest).is_err());
    let empty = dir.join("empty.new.wav");
    std::fs::write(&empty, reel_dsp::wav::header(true, 32, OUT, 0)).unwrap();
    assert_eq!(repair(&empty, &dest).unwrap(), 0);
    assert!(!empty.exists(), "a mixdown cut short before any audio is removed");
    assert_eq!(reel_dsp::wav::read(&std::fs::read(&dest).unwrap()).unwrap().frames, ramp, "and the kept one stays");
    let short = dir.join("short.new.wav");
    std::fs::write(&short, b"RIFF").unwrap();
    assert_eq!(repair(&short, &dest).unwrap(), 0);
    assert!(!short.exists());
    let junk = dir.join("junk.new.wav");
    std::fs::write(&junk, vec![7u8; 400]).unwrap();
    assert!(repair(&junk, &dest).is_err());
    assert!(!junk.exists() && dir.join("junk.new.wav.bad").exists(), "a file that is not a mixdown is set aside once");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_mixdown_stops_at_its_longest_and_plays_back() {
    let dir = temp("play");
    let shared = MixShared::new();
    let (panel, mut audio, mut worker) = mixdown_link(1_000, shared.clone());
    let dest = dir.join("mixdown-1.wav");
    panel.record(dir.join("t.wav"), dest.clone(), 1_000);
    worker.step();
    audio.apply(MixdownCmd::Record(true));
    let limit = reel_core::mixdown::MIXDOWN_SECONDS as usize * 1_000;
    let tone = [[0.25f32, -0.25]; 1_000];
    for _ in 0..limit / 1_000 + 5 {
        audio.record(&tone);
        worker.step();
    }
    assert!(shared.full.load(std::sync::atomic::Ordering::Relaxed), "it stops by itself");
    assert_eq!(shared.recorded.load(std::sync::atomic::Ordering::Relaxed), limit as u64);
    panel.send(Order::Finish);
    while worker.step() {}
    assert_eq!(panel.notes(), vec![MixNote::Stored { path: dest.clone(), frames: limit as u64 }]);
    panel.play(dest.clone());
    audio.apply(MixdownCmd::Play(true));
    let mut heard = 0;
    for _ in 0..limit / 512 + 10 {
        worker.step();
        let mut out = [[0.0f32; 2]; 512];
        audio.play(&mut out, None);
        heard += out.iter().filter(|f| f[0] == 0.25).count();
    }
    assert_eq!(heard, limit, "every frame is played back once");
    assert!(!shared.playing.load(std::sync::atomic::Ordering::Relaxed), "and it stops at the end");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_take_begun_before_the_worker_reads_its_order_is_kept_whole() {
    let dir = temp("early");
    let shared = MixShared::new();
    let (panel, mut audio, mut worker) = mixdown_link(1_000, shared.clone());
    let dest = dir.join("m.wav");
    panel.record(dir.join("m.new.wav"), dest.clone(), 1_000);
    audio.apply(MixdownCmd::Record(true));
    let ramp: Vec<Frame> = (0..3_000).map(|i| [i as f32 / 3_000.0, 0.0]).collect();
    audio.record(&ramp[..1_500]);
    worker.step();
    audio.record(&ramp[1_500..]);
    audio.apply(MixdownCmd::Record(false));
    panel.send(Order::Finish);
    while worker.step() {}
    assert_eq!(panel.notes(), vec![MixNote::Stored { path: dest.clone(), frames: 3_000 }]);
    assert_eq!(reel_dsp::wav::read(&std::fs::read(&dest).unwrap()).unwrap().frames, ramp);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_output_closed_before_a_second_take_begins_still_lets_the_worker_finish() {
    let dir = temp("close");
    let shared = MixShared::new();
    let (panel, mut audio, mut worker) = mixdown_link(1_000, shared.clone());
    let dest = dir.join("m.wav");
    panel.record(dir.join("m.new.wav"), dest.clone(), 1_000);
    worker.step();
    audio.apply(MixdownCmd::Record(true));
    audio.record(&[[0.5, 0.5]; 2_000]);
    audio.apply(MixdownCmd::Record(false));
    panel.send(Order::Finish);
    while worker.step() {}
    assert_eq!(panel.notes(), vec![MixNote::Stored { path: dest.clone(), frames: 2_000 }]);
    panel.record(dir.join("m.new.wav"), dest.clone(), 1_000);
    worker.step();
    drop(audio);
    for _ in 0..10 {
        worker.step();
    }
    assert!(worker.done(), "the worker ends once the output is gone");
    assert_eq!(panel.notes(), vec![MixNote::Empty]);
    let kept = reel_dsp::wav::read(&std::fs::read(&dest).unwrap()).unwrap();
    assert_eq!(kept.frames.len(), 2_000, "an empty take leaves the kept mixdown alone");
    assert!(!dir.join("m.new.wav").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_second_playback_is_heard_from_its_start() {
    let dir = temp("replay");
    let shared = MixShared::new();
    let (panel, mut audio, mut worker) = mixdown_link(1_000, shared.clone());
    let dest = dir.join("m.wav");
    panel.record(dir.join("m.new.wav"), dest.clone(), 1_000);
    worker.step();
    audio.apply(MixdownCmd::Record(true));
    audio.record(&[[0.25, 0.25]; 800]);
    audio.apply(MixdownCmd::Record(false));
    panel.send(Order::Finish);
    while worker.step() {}
    let mut play = |audio: &mut reel_core::mixdown::MixdownAudio| {
        panel.play(dest.clone());
        audio.apply(MixdownCmd::Play(true));
        let mut heard = 0;
        for _ in 0..10 {
            let mut out = [[0.0f32; 2]; 256];
            audio.play(&mut out, None);
            heard += out.iter().filter(|f| f[0] == 0.25).count();
            worker.step();
        }
        heard
    };
    assert_eq!(play(&mut audio), 800);
    assert!(!shared.playing.load(std::sync::atomic::Ordering::Relaxed));
    assert_eq!(play(&mut audio), 800, "the second playback is not cut off by the first one's end");
    let _ = std::fs::remove_dir_all(&dir);
}
