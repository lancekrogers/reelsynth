use reel_dsp::analysis::{db, rms};
use reel_dsp::measure::demo_settings;
use reel_dsp::{Frame, Kind, Play, PlayMode, SR, Synth};
use reel_tape::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

mod common;
mod rig;
use common::{TempDir, noise, sine};

struct Counting;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

fn note() {
    if ON.with(Cell::get) {
        COUNT.with(|c| c.set(c.get() + 1));
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note();
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// Runs `f` and returns how many allocations, frees and reallocations it made on this thread.
fn counted<R>(f: impl FnOnce() -> R) -> (R, usize) {
    COUNT.with(|c| c.set(0));
    ON.with(|c| c.set(true));
    let r = f();
    ON.with(|c| c.set(false));
    (r, COUNT.with(Cell::get))
}

#[test]
fn playing_every_engine_allocates_nothing() {
    for kind in Kind::MODELLED {
        for setting in demo_settings(kind) {
            let mut synth = Synth::new(kind, setting.values(), setting.env, SR);
            let mut out = vec![0.0f32; 256];
            let (peak, n) = counted(|| {
                let mut peak = 0.0f32;
                for k in 0..40u8 {
                    synth.note_on(24 + 2 * k, 0.8);
                    synth.render(&mut out);
                    if k % 3 == 0 {
                        synth.note_off(24 + 2 * k);
                    }
                    synth.render(&mut out);
                    peak = out.iter().fold(peak, |m, x| m.max(x.abs()));
                }
                for k in 0..40u8 {
                    synth.note_off(24 + 2 * k);
                }
                synth.render(&mut out);
                peak
            });
            assert_eq!(n, 0, "{} {}: allocations while playing", kind.name(), setting.label);
            assert!(peak > 0.001, "{} {} made no sound", kind.name(), setting.label);
        }
    }
}

#[test]
fn a_sound_per_key_allocates_nothing_when_played_or_turned() {
    for (name, kit) in reel_dsp::two_tone::KITS {
        let env = reel_dsp::Env { attack: 0.0, decay: 0.1, sustain: 1.0, release: 0.5 };
        let tones = kit();
        let mut synth = Synth::new(Kind::TwoTone, tones[0].main, env, SR);
        tones.iter().enumerate().for_each(|(k, t)| synth.set_tone(k, *t));
        let mut out = vec![0.0f32; 256];
        let (peak, n) = counted(|| {
            let mut peak = 0.0f32;
            for k in 0..48u8 {
                synth.note_on(40 + k, 0.8);
                synth.render(&mut out);
                peak = out.iter().fold(peak, |m, x| m.max(x.abs()));
                synth.set_tone(k as usize % 24, tones[(k as usize + 5) % 24]);
                synth.move_tones(|main| main.map(|v| 0.9 * v));
                synth.render(&mut out);
                synth.note_off(40 + k);
            }
            peak
        });
        assert_eq!(n, 0, "{name}: allocations while playing");
        assert!(peak > 0.001 && peak < 1.0, "{name}: {peak}");
    }
}

#[test]
fn every_play_mode_with_glide_and_bend_allocates_nothing() {
    for kind in Kind::MODELLED {
        let s = &demo_settings(kind)[0];
        let mut synth = Synth::new(kind, s.values(), s.env, SR);
        let mut out = vec![0.0f32; 200];
        let (peak, n) = counted(|| {
            let mut peak = 0.0f32;
            for mode in PlayMode::ALL {
                synth.set_play(Play { mode, portamento: 0.05, bend_range: 12.0, ..Play::default() });
                for k in 0..30u8 {
                    synth.set_bend(((k as f32) * 0.37).sin());
                    synth.note_on(30 + 3 * (k % 20), 0.9);
                    synth.render(&mut out);
                    if k % 4 == 1 {
                        synth.note_off(30 + 3 * ((k - 1) % 20));
                    }
                    synth.render(&mut out);
                    peak = out.iter().fold(peak, |m, x| m.max(x.abs()));
                }
                synth.set_bend(-1.0);
                synth.render(&mut out);
                synth.all_notes_off();
                synth.render(&mut out);
            }
            peak
        });
        assert_eq!(n, 0, "{}: allocations in play modes", kind.name());
        assert!(peak > 0.001 && peak < 1.0, "{}: peak {peak}", kind.name());
    }
}

fn full_tape(dir: &TempDir) -> Tape {
    let mut t = Tape::create(&dir.path().join("tape-1"), "a").unwrap();
    for tr in 0..TRACKS {
        t.record(tr, 0.0, &noise(10 * RATE as usize, tr as u32), |_| 1.0, WriteModel::Resampled);
        t.split(tr, 100_000 + tr as i64 * 7);
    }
    t
}

#[test]
fn reading_the_tape_allocates_nothing() {
    let dir = TempDir::new("noalloc-read");
    let t = full_tape(&dir);
    let mut deck = t.deck(CacheConfig::default());
    let mut out = vec![[0.0; 2]; 512];
    let spare = t.snapshot();
    let mut total = 0;
    for speed in [0.5, 1.0, 2.0, 4.0, -0.5, -1.0, -4.0] {
        let mut h = if speed > 0.0 { 1000.25 } else { 400_000.75 };
        for _ in 0..80 {
            deck.prefetch(t.store(), h, speed);
            let (next, n) = counted(|| deck.read_block(h, |k| speed * (1.0 + k as f64 * 1e-4), &mut out));
            h = next;
            total += n;
        }
        assert_eq!(deck.cache().misses(), 0, "speed {speed}");
        assert!(out.iter().any(|f| f[0] != 0.0), "speed {speed} read silence");
    }
    let (old, n) = counted(|| deck.swap_tracks(spare));
    drop(old);
    assert_eq!(total + n, 0, "allocations in read_block or swap_tracks");
}

#[test]
fn recording_allocates_nothing() {
    let input = noise(RATE as usize, 9);
    let mut rec = Recorder::new(WriteModel::Resampled);
    let mut sum = 0.0f32;
    let mut written = 0usize;
    for speed in [0.05, 0.1, 0.5, 1.0, 1.5, 2.0, -0.3, -1.0] {
        let ((), n) = counted(|| {
            rec.start(100_000.5);
            for (i, block) in input.chunks(512).enumerate() {
                rec.write_block(
                    block,
                    |k| speed * (1.0 + (i * 512 + k) as f64 * 1e-6),
                    |_: i64, f: Frame| {
                        sum += f[0];
                        written += 1;
                    },
                );
            }
            rec.finish(|_: i64, f: Frame| {
                sum += f[0];
                written += 1;
            });
        });
        assert_eq!(n, 0, "allocations while recording at speed {speed}");
    }
    assert!(sum.is_finite());
    assert!(written > RATE as usize * 6, "{written} tape frames written");
}

/// Writing at 1/20 speed packs 20 seconds of input into one second of tape; a 5 kHz tone
/// would sit at 100 kHz there, above anything the tape can hold, so nothing may remain. A
/// 2 kHz tone lands at 40 kHz and would fold to 4.1 kHz if the writer's band limit stopped
/// at 1/8 speed.
#[test]
fn slow_writes_leave_no_fold() {
    for (speed, freq) in [(0.05, 5000.0), (0.05, 2000.0), (0.01, 5000.0), (0.01, 500.0)] {
        let mut t = Tape::new(60 * RATE as i64);
        let input = sine(freq, 4.0, 0.5);
        t.record(0, 0.0, &input, |_| speed, WriteModel::Resampled);
        let len = (input.len() as f64 * speed) as i64;
        let middle: Vec<f32> = (len / 4..3 * len / 4).map(|p| t.frame_at(0, p)[0]).collect();
        let fold = db(rms(&middle) / (0.5 / 2f64.sqrt()));
        assert!(fold < -60.0, "{freq} Hz at speed {speed}: fold {fold:.1} dB");
        let mut k = Tape::new(60 * RATE as i64);
        k.record(0, 0.0, &sine(5512.5 * speed, 4.0, 0.5), |_| speed, WriteModel::Resampled);
        let kept: Vec<f32> = (len / 4..3 * len / 4).map(|p| k.frame_at(0, p)[0]).collect();
        let level = db(rms(&kept) / (0.5 / 2f64.sqrt()));
        assert!(level.abs() < 1.0, "speed {speed}: a tone the tape can hold came back at {level:.1} dB");
    }
}

#[test]
fn a_write_below_the_slowest_band_limited_speed_still_works() {
    let mut t = Tape::new(60 * RATE as i64);
    let end = t.record(0, 0.0, &noise(RATE as usize, 3), |_| 0.001, WriteModel::Resampled);
    assert!((end - RATE as f64 * 0.001).abs() < 1e-6);
    let frames: Vec<Frame> = (0..44).map(|p| t.frame_at(0, p)).collect();
    assert!(frames.iter().all(|f| f[0].is_finite() && f[0].abs() < 1.0));
}

/// The callback side of the live tape: playing, recording across loop wraps, reversing,
/// scrubbing, and taking in loaded blocks and new take lists, counted one block at a time with
/// the workers run between blocks.
#[test]
fn the_live_transport_allocates_nothing() {
    let dir = TempDir::new("noalloc-live");
    let tape = Tape::create(&dir.path().join("tape-1"), "live").unwrap();
    let mut r = rig::Rig::new(tape, 48_000.0);
    r.record(0, 0.0, &noise(2 * RATE as usize, 3));
    let input = noise(RATE as usize, 4);
    let mut out = vec![[0.0f32; 2]; 512];
    let mut total = 0;
    let mut swaps = 0;
    let mut block = |r: &mut rig::Rig, cmd: Option<TapeCmd>, k: usize| {
        r.w.pump();
        let i = &input[(k * 512) % (input.len() - 512)..][..512];
        let ((), n) = counted(|| {
            if let Some(c) = cmd {
                r.t.apply(c);
            }
            r.t.process(i, &mut out);
            r.t.take_heard(&out);
        });
        total += n;
    };
    let script = [
        (0, TapeCmd::LoopSet { start: 20_000, end: 40_000 }),
        (1, TapeCmd::Arm { track: 1, still: false }),
        (2, TapeCmd::Play { reverse: false }),
        (60, TapeCmd::Reverse(true)),
        (80, TapeCmd::Speed(2.0)),
        (100, TapeCmd::Break(true)),
        (110, TapeCmd::Stop),
        (120, TapeCmd::LoopOn(false)),
        (121, TapeCmd::Scrub(30_000.0)),
        (160, TapeCmd::Wind(1)),
        (200, TapeCmd::Wind(0)),
        (240, TapeCmd::Speed(1.0)),
        (241, TapeCmd::Play { reverse: false }),
        (250, TapeCmd::Chop(true)),
        (300, TapeCmd::ChopNote(0.125)),
        (330, TapeCmd::Chop(false)),
        (331, TapeCmd::Heard(true)),
        (332, TapeCmd::Arm { track: 2, still: false }),
        (340, TapeCmd::Chop(true)),
        (360, TapeCmd::Scrub(30_000.0)),
        (380, TapeCmd::Stop),
    ];
    for k in 0..400 {
        let cmd = script.iter().find(|(at, _)| *at == k).map(|(_, c)| *c);
        if k == 130 {
            r.panel.set_tracks(r.tape.snapshot());
            swaps += 1;
        }
        block(&mut r, cmd, k);
    }
    assert_eq!(total, 0, "allocations in the live callback");
    assert!(r.panel.status.loads() > 0 && swaps > 0);
    assert_eq!(r.panel.status.leaked(), 0);
}
