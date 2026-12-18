use reel_audio::{NullBackend, write_converted};
use reel_core::click_sync::ClickRate;
use reel_core::{Command, EffectKind, Instrument, Machine, ModKind, Module, Sounds, Voice};
use reel_dsp::{Kind, Play, PlayMode};
use reel_tape::live::{LiveConfig, link};
use reel_tape::{Tape, TapeCmd, WriterNote};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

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

fn counted<R>(f: impl FnOnce() -> R) -> (R, usize) {
    COUNT.with(|c| c.set(0));
    ON.with(|c| c.set(true));
    let r = f();
    ON.with(|c| c.set(false));
    (r, COUNT.with(Cell::get))
}

fn sound_cmd(s: &reel_core::Sound) -> Command {
    s.command()
}

#[test]
fn the_callback_allocates_nothing_across_notes_params_sound_and_engine_changes() {
    let sounds = Sounds::default();
    let mut all: Vec<_> = sounds.synth.slots().iter().chain(sounds.drum.slots()).map(|s| s.sound.clone()).collect();
    all.extend(Kind::MODELLED.map(|k| all[0].with_engine(k)));
    for rate in [44_100u32, 48_000] {
        let (mut tx, mut backend) = NullBackend::new(Instrument::new(rate as f32), 2, rate);
        let mut out = vec![0.0f32; 512 * 2];
        let mut big = vec![0.0f32; 3000 * 2];
        let (peak, n) = counted(|| {
            let mut peak = 0.0f32;
            for (k, s) in all.iter().enumerate() {
                let mut s = s.clone_params();
                tx.ui.send(sound_cmd_of(&s));
                for j in 0..6u8 {
                    tx.ui.send(Command::NoteOn { note: 40 + 5 * j + k as u8, velocity: 0.2 + 0.1 * j as f32 });
                    tx.aux.send(Command::Bend(j as f32 / 6.0 - 0.5));
                    backend.pull_into(&mut out);
                    s.params[0] = (s.params[0] + 0.13) % 1.0;
                    s.engine_shifted = s.engine_shifted.map(|v| (v + 0.17) % 1.0);
                    s.env.attack = 0.01 * j as f32;
                    s.play = Play { mode: PlayMode::ALL[(k + j as usize) % 4], ..s.play };
                    tx.ui.send(sound_cmd_of(&s));
                    backend.pull_into(&mut big);
                    tx.ui.send(Command::NoteOff { note: 40 + 5 * j + k as u8 });
                    peak = out.iter().chain(&big).fold(peak, |m, x| m.max(x.abs()));
                }
                tx.ui.send(Command::AllNotesOff);
                backend.pull_into(&mut out);
            }
            peak
        });
        assert_eq!(n, 0, "allocations in the callback at {rate} Hz");
        assert!(peak > 0.01);
    }
}

#[test]
fn effects_and_modulators_allocate_nothing_when_switched_turned_or_played() {
    let base = Sounds::default().synth.slot(0).sound.clone_params();
    for rate in [44_100u32, 48_000] {
        let (mut tx, mut backend) = NullBackend::new(Instrument::new(rate as f32), 2, rate);
        let mut out = vec![0.0f32; 700 * 2];
        let (peak, n) = counted(|| {
            let mut peak = 0.0f32;
            for (e, effect) in EffectKind::ALL.into_iter().enumerate() {
                for (m, modulator) in ModKind::ALL.into_iter().enumerate() {
                    let mut v = base;
                    v.effect = Module { on: true, ..Module::off(effect) };
                    v.modulator = Module { on: true, ..Module::off(modulator) };
                    tx.ui.send(Command::Tempo(90.0 + 10.0 * m as f64));
                    for j in 0..8u8 {
                        let f = j as f32 / 7.0;
                        v.effect.params[j as usize % 4] = f;
                        v.effect.shifted[0] = (j % 2) as f32;
                        v.modulator.params[(j as usize + e) % 4] = 1.0 - f;
                        v.modulator.shifted = [f, (j % 2) as f32, ((j / 2) % 2) as f32, 0.0];
                        v.effect.on = j != 5;
                        v.modulator.on = j != 6;
                        tx.ui.send(sound_cmd_of(&v));
                        tx.ui.send(Command::NoteOn { note: 48 + 3 * j, velocity: f });
                        backend.pull_into(&mut out);
                        tx.ui.send(Command::NoteOff { note: 48 + 3 * j });
                        peak = out.iter().fold(peak, |p, x| p.max(x.abs()));
                    }
                }
            }
            peak
        });
        assert_eq!(n, 0, "allocations in the callback at {rate} Hz");
        assert!(peak > 0.01 && peak.is_finite(), "{peak}");
    }
}

#[test]
fn converting_to_a_device_format_allocates_nothing() {
    let s = Sounds::default().synth.slot(1).sound.clone();
    let (mut tx, engine) = reel_audio::engine_pair(Instrument::new(48_000.0));
    let mut engine = engine;
    let mut scratch = vec![0.0f32; reel_core::MAX_BLOCK * 2];
    let mut data = vec![0i16; 4096 * 2];
    tx.ui.send(sound_cmd(&s));
    tx.ui.send(Command::NoteOn { note: 64, velocity: 1.0 });
    let (loudest, n) = counted(|| {
        let mut loudest = 0;
        for _ in 0..20 {
            write_converted(&mut engine, &mut scratch, &mut data, 2);
            loudest = data.iter().fold(loudest, |m, x| m.max(x.unsigned_abs()));
        }
        loudest
    });
    assert_eq!(n, 0);
    assert!(loudest > 30, "{loudest}");
}

trait Plain {
    fn clone_params(&self) -> Voice;
}

impl Plain for reel_core::Sound {
    fn clone_params(&self) -> Voice {
        match self.command() {
            Command::Sound(v) => v,
            _ => unreachable!(),
        }
    }
}

fn sound_cmd_of(v: &Voice) -> Command {
    Command::Sound(*v)
}

#[test]
fn followers_of_the_input_and_the_sum_and_controllers_allocate_nothing() {
    use reel_core::intake::{Hearing, intake_link, live};
    let (_panel, audio, _workers) = link(LiveConfig::default());
    let (mut intake, feed) = intake_link();
    let (mut tx, mut backend) = NullBackend::new(Machine::new(48_000.0, audio).with_intake(feed), 2, 48_000);
    let (mut from_input, frames) = live(48_000, 1.0);
    intake.send(Some(frames));
    tx.ui.send(Command::Hearing(Hearing::default()));
    let base = Sounds::default().synth.slot(0).sound.clone_params();
    let mut out = vec![0.0f32; 700 * 2];
    let (peak, n) = counted(|| {
        let mut peak = 0.0f32;
        for kind in [ModKind::Follower, ModKind::MidiControllers, ModKind::Randomiser] {
            for j in 0..24u8 {
                let f = (j % 4) as f32 / 3.0;
                let params = [(j % 3) as f32 / 2.0, 0.9, (j / 6) as f32 / 3.0, f];
                let mut v = base;
                v.modulator = Module { kind, params, shifted: [f, 1.0, 0.6, 0.3], on: true };
                tx.ui.send(sound_cmd_of(&v));
                tx.ui.send(Command::NoteOn { note: 48 + j, velocity: 0.8 });
                tx.aux.send(Command::Controller { number: 1 + j % 4, value: j * 5 });
                for i in 0..700 {
                    let _ = from_input.push([(i as f32 * 0.05).sin() * 0.5; 2]);
                }
                backend.pull_into(&mut out);
                tx.ui.send(Command::NoteOff { note: 48 + j });
                peak = out.iter().fold(peak, |p, x| p.max(x.abs()));
            }
        }
        peak
    });
    assert_eq!(n, 0, "allocations in the callback");
    assert!(peak > 0.01 && peak.is_finite(), "{peak}");
}

/// Keys played into the tape through the whole callback: a note recorded on track 1 comes back
/// on playback, and nothing in the callback allocates, counted around each pull only.
#[test]
fn recording_the_keys_into_the_tape_allocates_nothing_in_the_callback() {
    let dir = std::env::temp_dir().join(format!("reelsynth-test-machine-{}", std::process::id()));
    let mut tape = Tape::create(&dir.join("tape-1"), "machine").unwrap();
    let (panel, audio, mut workers) = link(LiveConfig::default());
    panel.set_tape(tape.shared_store(), tape.snapshot(), tape.capacity, tape.folder().map(|p| p.to_path_buf()));
    let (mut tx, mut backend) = NullBackend::new(Machine::new(48_000.0, audio), 2, 48_000);
    tx.ui.send(sound_cmd(&Sounds::default().synth.slot(1).sound));
    let mut out = vec![0.0f32; 256 * 2];
    let mut total = 0;
    let mut pull = |backend: &mut NullBackend<Machine>, out: &mut Vec<f32>, workers: &mut reel_tape::live::Workers| {
        workers.pump();
        let ((), n) = counted(|| backend.pull_into(out));
        total += n;
        out.iter().fold(0.0f32, |m, x| m.max(x.abs()))
    };
    for _ in 0..4 {
        pull(&mut backend, &mut out, &mut workers);
    }
    tx.ui.send(Command::Tape(TapeCmd::CountIn { beats: 0, bpm: 120.0 }));
    tx.ui.send(Command::Tape(TapeCmd::Arm { track: 0, still: false }));
    tx.ui.send(Command::Tape(TapeCmd::Play { reverse: false }));
    tx.ui.send(Command::NoteOn { note: 60, velocity: 1.0 });
    for _ in 0..100 {
        pull(&mut backend, &mut out, &mut workers);
    }
    tx.ui.send(Command::NoteOff { note: 60 });
    tx.ui.send(Command::Tape(TapeCmd::Stop));
    for _ in 0..200 {
        pull(&mut backend, &mut out, &mut workers);
    }
    while workers.pump() {}
    let notes = panel.notes();
    let Some(WriterNote::Committed { track, start, end, chunk, .. }) = notes.first().cloned() else {
        panic!("{notes:?}")
    };
    assert!(tape.adopt(track, start, end, chunk));
    panel.set_tracks(tape.snapshot());
    assert!(end - start > 20_000, "{start}..{end}");
    tx.ui.send(Command::Tape(TapeCmd::Locate(0.0)));
    tx.ui.send(Command::Tape(TapeCmd::Play { reverse: false }));
    let mut heard = 0.0f32;
    for _ in 0..40 {
        heard = heard.max(pull(&mut backend, &mut out, &mut workers));
    }
    assert_eq!(total, 0, "allocations in the callback while recording into the tape");
    drop(backend);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(heard > 0.01, "the recorded note was not played back ({heard})");
}

#[test]
fn samplers_allocate_nothing_when_played_sliced_swapped_or_tapped() {
    use reel_dsp::sample::Sample;
    use reel_dsp::sampler::{DrumSlice, SliceMode};
    use std::sync::Arc;
    let take = |freq: f32, frames: usize| {
        let f = (0..frames).map(|i| [(i as f32 * freq).sin() * 0.5; 2]).collect();
        Some(Arc::new(Sample::new(f, 48_000.0)))
    };
    let (_panel, audio, _workers) = link(LiveConfig::default());
    let (mut samples, feed) = reel_core::samples::sample_link(48_000);
    let machine = Machine::new(48_000.0, audio).with_samples(feed);
    let (mut tx, mut backend) = NullBackend::new(machine, 2, 48_000);
    let mut out = vec![0.0f32; 600 * 2];
    let mut sampler = Sounds::default().synth.slot(0).sound.clone_params();
    sampler.engine = Kind::Sampler;
    sampler.params = [0.0, 0.2, 0.8, 1.0];
    sampler.engine_shifted = [0.0, 0.5, 0.5, 0.5];
    let mut drums = sampler;
    drums.engine = Kind::Drums;
    drums.params = [0.5; 4];
    let next = [take(0.03, 48_000), take(0.05, 20_000), take(0.02, 30_000), take(0.04, 48_000)];
    samples.set_tapping(true);
    for s in &next[..2] {
        assert!(samples.send(s.clone()));
    }
    let (peak, n) = counted(|| {
        let mut peak = 0.0f32;
        for (k, voice) in [sampler, drums].into_iter().enumerate() {
            tx.ui.send(sound_cmd_of(&voice));
            for j in 0..6u8 {
                let slice = DrumSlice {
                    start: 0.1 * j as f32,
                    end: 0.1 * j as f32 + 0.2,
                    mode: SliceMode::ALL[j as usize % 3],
                    reverse: j % 2 == 1,
                    pan: 0.3 * j as f32 - 0.8,
                    fade: 0.2 * j as f32,
                    stacked: j % 3 == 0,
                    ..DrumSlice::default()
                };
                tx.ui.send(Command::Slice(j, slice));
                tx.ui.send(Command::NoteOn { note: 60 + j, velocity: 1.0 });
                tx.ui.send(Command::Preview(j == 3 && k == 1));
                backend.pull_into(&mut out);
                tx.ui.send(Command::NoteOff { note: 60 + j });
                backend.pull_into(&mut out);
                peak = out.iter().fold(peak, |p, x| p.max(x.abs()));
            }
        }
        peak
    });
    assert_eq!(n, 0, "allocations in the callback");
    assert!(peak > 0.01 && peak.is_finite(), "{peak}");
    for s in &next[2..] {
        assert!(samples.send(s.clone()));
    }
    tx.ui.send(Command::NoteOn { note: 62, velocity: 1.0 });
    let (_, n) = counted(|| {
        for _ in 0..8 {
            backend.pull_into(&mut out);
        }
    });
    assert_eq!(n, 0, "a new recording swapped in while notes sound allocates and frees nothing in the callback");
    let mut tapped = Vec::new();
    samples.read_tap(&mut tapped);
    assert!(!tapped.is_empty(), "the output reaches the resampling tap");
}

#[test]
fn a_kit_of_sounds_allocates_nothing_when_played_turned_moved_or_swapped() {
    use reel_dsp::two_tone::KITS;
    let (mut tx, mut backend) = NullBackend::new(Instrument::new(48_000.0), 2, 48_000);
    let mut out = vec![0.0f32; 700 * 2];
    let mut voice = Sounds::default().synth.slot(0).sound.clone_params();
    voice.engine = Kind::TwoTone;
    let kits = KITS.map(|(_, kit)| kit());
    let (peak, n) = counted(|| {
        let mut peak = 0.0f32;
        for (k, kind) in ModKind::ALL.into_iter().enumerate() {
            voice.modulator = Module { on: true, ..Module::off(kind) };
            tx.ui.send(sound_cmd_of(&voice));
            for key in 0..24u8 {
                let mut t = kits[k % kits.len()][key as usize];
                tx.ui.send(Command::Tone(key, t));
                tx.ui.send(Command::NoteOn { note: 60 + key, velocity: 0.9 });
                tx.aux.send(Command::Controller { number: 1 + key % 4, value: key * 5 });
                backend.pull_into(&mut out);
                t.main[key as usize % 4] = 0.7;
                tx.ui.send(Command::Tone(key, t));
                tx.aux.send(Command::Bend(0.5));
                backend.pull_into(&mut out);
                tx.ui.send(Command::NoteOff { note: 60 + key });
                peak = out.iter().fold(peak, |p, x| p.max(x.abs()));
            }
        }
        peak
    });
    assert_eq!(n, 0, "allocations in the callback");
    assert!(peak > 0.01 && peak < 1.0, "{peak}");
}

#[test]
fn sequencers_clock_and_click_allocate_nothing() {
    const KEYS: [u8; 3] = [62, 65, 69];
    use reel_core::seq::{Arp, ArpOrder, ArpTrigger, Gaps, Latch, Phrase, SeqCmd, SeqKind, Tumble};
    let (_panel, audio, _workers) = link(LiveConfig::default());
    let (to_midi, mut from) = rtrb::RingBuffer::new(64);
    let machine = Machine::new(48_000.0, audio).with_midi_out(to_midi);
    let (mut tx, mut backend) = NullBackend::new(machine, 2, 48_000);
    tx.ui.send(sound_cmd(&Sounds::default().synth.slot(1).sound));
    let mut out = vec![0.0f32; 300 * 2];
    let mut notes = Phrase { kind: SeqKind::NoteLoop, count: 5, swing: 0.4, trigger: 2, ..Phrase::default() };
    notes.notes[..5].copy_from_slice(&[60, 62, 255, 67, 72]);
    let mut steps = Phrase { kind: SeqKind::Steps, length: 7, rotate: 2, ..Phrase::default() };
    steps.steps[0] = [60, 64, 67, 71];
    steps.steps[3][0] = 48;
    let manual = Phrase { manual: true, ..notes };
    let arp = |trigger, order| {
        let mut p = Phrase { kind: SeqKind::Arp, ..Phrase::default() };
        p.arp = Arp { trigger, order, octaves: 4, gate: 40, gaps: Gaps::Skip(3), swing: 0.5, ..Arp::default() };
        p
    };
    let latch = Phrase { kind: SeqKind::Latch, latch: Latch { transpose: 7, hold: true, ..Latch::default() }, ..steps };
    let mut line = Phrase { kind: SeqKind::Line, ..Phrase::default() };
    for (i, c) in line.line.columns.iter_mut().enumerate() {
        *c = 0b1_0010_0001 << (i % 16);
    }
    let bounce = |by_hand| {
        let tumble = Tumble { speed: 16, shape: 4, by_hand, ..Tumble::default() };
        Phrase { kind: SeqKind::Bounce, tumble, ..Phrase::default() }
    };
    let kinds = [
        notes,
        steps,
        manual,
        arp(ArpTrigger::Free, ArpOrder::UpDown),
        arp(ArpTrigger::KeySteps, ArpOrder::Chord),
        latch,
        Phrase { kind: SeqKind::Pairs, ..Phrase::default() },
        line,
        bounce(false),
        bounce(true),
    ];
    let seq = |c| Command::Seq(c);
    let (peak, n) = counted(|| {
        let mut peak = 0.0f32;
        for (k, p) in kinds.into_iter().enumerate() {
            let tempo = SeqCmd::Tempo { bpm: 150.0, follows_tape: k == 1, midi_clock: false, metronome: 0.7 };
            tx.ui.send(seq(tempo));
            tx.ui.send(seq(SeqCmd::Phrase(p)));
            tx.ui.send(seq(SeqCmd::Arm(true)));
            for note in KEYS {
                tx.ui.send(Command::NoteOn { note, velocity: 1.0 });
            }
            for i in 0..200 {
                if i == 30 {
                    tx.ui.send(seq(SeqCmd::Phrase(Phrase { latch: Latch { transpose: -5, ..p.latch }, ..p })));
                }
                if i == 50 {
                    tx.ui.send(Command::Tape(reel_tape::TapeCmd::Speed(0.7)));
                    tx.ui.send(seq(SeqCmd::Nudge(-2)));
                    tx.ui.send(seq(SeqCmd::Click(ClickRate::Eighths)));
                    tx.ui.send(seq(SeqCmd::Spin(6)));
                }
                backend.pull_into(&mut out);
                peak = out.iter().fold(peak, |m, x| m.max(x.abs()));
            }
            for note in KEYS {
                tx.ui.send(Command::NoteOff { note });
            }
            tx.ui.send(seq(SeqCmd::Clear));
            tx.ui.send(seq(SeqCmd::Tempo { bpm: 150.0, follows_tape: false, midi_clock: true, metronome: 0.7 }));
            tx.ui.send(seq(SeqCmd::Start(60)));
            tx.ui.send(seq(SeqCmd::TapeFollows(true)));
            tx.ui.send(Command::Tape(reel_tape::TapeCmd::Play { reverse: false }));
            for i in 0..100 {
                if i == 40 {
                    tx.ui.send(seq(SeqCmd::Click(ClickRate::Sixteenths)));
                    tx.ui.send(seq(SeqCmd::NudgeFine(1)));
                }
                tx.aux.send(seq(SeqCmd::Pulse));
                backend.pull_into(&mut out);
            }
            tx.ui.send(seq(SeqCmd::Stop));
            tx.ui.send(seq(SeqCmd::Arm(false)));
            tx.ui.send(seq(SeqCmd::TapeFollows(false)));
            tx.ui.send(seq(SeqCmd::Click(ClickRate::Off)));
        }
        peak
    });
    assert!(peak > 0.01, "the sequences sound");
    assert!(from.pop().is_ok(), "notes went to the MIDI ring, which was left to fill");
    assert_eq!(n, 0, "allocations in the callback");
}

#[test]
fn the_mixer_master_and_mixdown_allocate_nothing() {
    use reel_core::mixdown::{MixNote, MixdownCmd, Order, mixdown_link};
    use reel_core::mixer::{Mix, MixShared};
    let dir = std::env::temp_dir().join(format!("reelsynth-test-mixalloc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut tape = Tape::create(&dir.join("tape-1"), "mix").unwrap();
    let x: Vec<[f32; 2]> = (0..48_000).map(|i| [(i as f32 * 0.03).sin() * 0.3; 2]).collect();
    for t in 0..4 {
        tape.record(t, 0.0, &x, |_| 1.0, reel_tape::WriteModel::Resampled);
    }
    let (panel, audio, mut workers) = link(LiveConfig::default());
    panel.set_tape(tape.shared_store(), tape.snapshot(), tape.capacity, None);
    let shared = MixShared::new();
    let (mpanel, maudio, mut mworker) = mixdown_link(48_000, shared.clone());
    let machine = Machine::new(48_000.0, audio).with_mixdown(maudio, shared.clone());
    let (mut tx, mut backend) = NullBackend::new(machine, 2, 48_000);
    let mut out = vec![0.0f32; 256 * 2];
    let mut total = 0;
    let mut pull = |backend: &mut NullBackend<Machine>, workers: &mut reel_tape::live::Workers| {
        workers.pump();
        mworker.step();
        let ((), n) = counted(|| backend.pull_into(&mut out));
        total += n;
    };
    for _ in 0..8 {
        pull(&mut backend, &mut workers);
    }
    mpanel.record(dir.join("m.new.wav"), dir.join("m.wav"), 48_000);
    tx.ui.send(Command::Mixdown(MixdownCmd::Record(true)));
    tx.ui.send(Command::Tape(TapeCmd::Play { reverse: false }));
    let mut mix = Mix::default();
    for step in 0..60 {
        mix.tracks[step % 4].level = (step * 7 % 99) as f32;
        mix.tracks[(step + 1) % 4].pan = (step as f32 / 30.0) - 1.0;
        mix.tracks[(step + 2) % 4].mute = step % 3 == 0;
        mix.eq.values = [step as f32 / 60.0, 0.3, 0.7];
        mix.eq.on[step % 3] = step % 2 == 0;
        mix.fx.on = step % 5 != 0;
        mix.fx.kind = EffectKind::ALL[step % EffectKind::ALL.len()];
        mix.out.drive = (step % 4) as f32 / 3.0;
        mix.out.left = 60.0 + step as f32 / 3.0;
        mix.out.link = step % 2 == 0;
        tx.ui.send(Command::Mix(mix));
        pull(&mut backend, &mut workers);
        pull(&mut backend, &mut workers);
        let _ = shared.take_levels();
    }
    tx.ui.send(Command::Mixdown(MixdownCmd::Record(false)));
    pull(&mut backend, &mut workers);
    mpanel.send(Order::Finish);
    let mut stored = false;
    for _ in 0..200 {
        pull(&mut backend, &mut workers);
        if mpanel.notes().iter().any(|n| matches!(n, MixNote::Stored { .. })) {
            stored = true;
            break;
        }
    }
    assert!(stored, "the mixdown is stored before it is played");
    mpanel.play(dir.join("m.wav"));
    tx.ui.send(Command::Mixdown(MixdownCmd::Play(true)));
    for _ in 0..40 {
        pull(&mut backend, &mut workers);
    }
    assert!(shared.played.load(std::sync::atomic::Ordering::Relaxed) > 0, "the playback went through the callback");
    assert_eq!(total, 0, "allocations in the callback while mixing, recording and playing a mixdown");
    drop(backend);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The tape chopped at every length over a running click, speed and mix changed as a held memory
/// does, and the sum recorded back onto a track.
#[test]
fn chop_memories_and_recording_the_sum_allocate_nothing() {
    use reel_core::mixer::Mix;
    use reel_core::seq::SeqCmd;
    let dir = std::env::temp_dir().join(format!("reelsynth-test-chopalloc-{}", std::process::id()));
    let mut tape = Tape::create(&dir.join("tape-1"), "chop").unwrap();
    let x: Vec<[f32; 2]> = (0..200_000).map(|i| [(i as f32 * 0.03).sin() * 0.3; 2]).collect();
    tape.record(0, 0.0, &x, |_| 1.0, reel_tape::WriteModel::Resampled);
    let (panel, audio, mut workers) = link(LiveConfig::default());
    panel.set_tape(tape.shared_store(), tape.snapshot(), tape.capacity, tape.folder().map(|p| p.to_path_buf()));
    let (mut tx, mut backend) = NullBackend::new(Machine::new(48_000.0, audio), 2, 48_000);
    let mut out = vec![0.0f32; 333 * 2];
    let mut total = 0;
    let mut heard = 0.0f32;
    let mut pull = |backend: &mut NullBackend<Machine>, n: usize| {
        for _ in 0..n {
            workers.pump();
            let ((), a) = counted(|| backend.pull_into(&mut out));
            total += a;
            heard = out.iter().fold(heard, |m, x| m.max(x.abs()));
        }
        while workers.pump() {}
    };
    let tempo = SeqCmd::Tempo { bpm: 133.0, follows_tape: false, midi_clock: false, metronome: 0.5 };
    tx.ui.send(Command::Seq(tempo));
    pull(&mut backend, 4);
    tx.ui.send(Command::Tape(TapeCmd::Play { reverse: false }));
    for beats in [1.0, 0.5, 0.25, 0.125] {
        tx.ui.send(Command::Tape(TapeCmd::ChopNote(beats)));
        tx.ui.send(Command::Tape(TapeCmd::Chop(true)));
        pull(&mut backend, 60);
        tx.ui.send(Command::Tape(TapeCmd::Speed(0.5 + beats)));
        tx.ui.send(Command::Mix(Mix::default()));
        pull(&mut backend, 10);
        tx.ui.send(Command::Tape(TapeCmd::Chop(false)));
        tx.ui.send(Command::Tape(TapeCmd::Speed(1.0)));
    }
    tx.ui.send(Command::Tape(TapeCmd::Stop));
    pull(&mut backend, 60);
    tx.ui.send(Command::Tape(TapeCmd::Locate(0.0)));
    tx.ui.send(Command::Tape(TapeCmd::CountIn { beats: 0, bpm: 120.0 }));
    tx.ui.send(Command::Tape(TapeCmd::Heard(true)));
    tx.ui.send(Command::Tape(TapeCmd::Arm { track: 2, still: false }));
    tx.ui.send(Command::Tape(TapeCmd::Play { reverse: false }));
    pull(&mut backend, 100);
    tx.ui.send(Command::Tape(TapeCmd::Stop));
    pull(&mut backend, 200);
    let notes = panel.notes();
    let took = notes.iter().any(|n| matches!(n, WriterNote::Committed { track: 2, start: 0, replaced: true, .. }));
    assert!(took, "{notes:?}");
    assert!(heard > 0.01, "{heard}");
    assert_eq!(total, 0, "allocations in the callback while chopping and recording the sum");
    drop(backend);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The input engines with a live input that arrives, runs dry, and is taken away and handed
/// back, at rates that differ from the output's.
#[test]
fn the_input_engines_allocate_nothing_as_the_input_comes_stops_and_is_swapped() {
    use reel_core::intake::{Hearing, intake_link, live};
    let base = Sounds::default().synth.slot(0).sound.clone();
    for rate in [44_100u32, 48_000] {
        let (mut link, feed) = intake_link();
        let (mut tx, mut backend) = NullBackend::new(Instrument::new(rate as f32).with_intake(feed), 2, rate);
        let mut out = vec![0.0f32; 700 * 2];
        for input_rate in [48_000u32, 44_100, 16_000] {
            let (mut mic, frames) = live(input_rate, 1.0);
            assert!(link.send(Some(frames)));
            for kind in Kind::INPUT {
                let mut v = base.with_engine(kind).clone_params();
                let mut peak = 0.0f32;
                for j in 0..60usize {
                    for i in 0..if j % 20 == 19 { 0 } else { 700 * input_rate as usize / rate as usize + 1 } {
                        let x = 0.4 * ((j * 700 + i) as f32 * 0.07).sin();
                        let _ = mic.push([x, 0.3 * x]);
                    }
                    v.params[j % 4] = (v.params[j % 4] + 0.29) % 1.0;
                    if j % 30 == 0 {
                        v.params = reel_core::default_params(kind);
                    }
                    let hearing = Hearing { gain: 0.5 + 0.1 * (j % 7) as f32, mono: j % 2 == 0, always: j % 5 == 0 };
                    let (p, n) = counted(|| {
                        tx.ui.send(sound_cmd_of(&v));
                        tx.ui.send(Command::Hearing(hearing));
                        tx.ui.send(Command::NoteOn { note: 40 + j as u8, velocity: 0.8 });
                        backend.pull_into(&mut out);
                        tx.ui.send(Command::NoteOff { note: 40 + j as u8 });
                        out.iter().fold(0.0f32, |m, x| m.max(x.abs()))
                    });
                    assert_eq!(n, 0, "{kind:?} from {input_rate} to {rate} Hz, block {j}");
                    peak = peak.max(p);
                }
                assert!(peak > 0.01 && peak < 1.0, "{kind:?} is heard: {peak}");
            }
            assert!(link.send(None));
            let ((), n) = counted(|| {
                backend.pull_into(&mut out);
                backend.pull_into(&mut out);
            });
            assert_eq!(n, 0, "the closed input is handed back, not freed");
            assert!(!mic.is_abandoned());
            link.send(None);
            assert!(mic.is_abandoned(), "and the panel frees it");
        }
    }
}

#[test]
fn midi_out_with_its_clock_filters_detune_and_controller_allocates_nothing() {
    use reel_core::click_sync::ClickRate;
    use reel_core::midi_out::{MidiCmd, MidiSend, Origin};
    use reel_core::seq::SeqCmd;
    use reel_tape::TapeCmd;
    for room in [8usize, 4_096] {
        let (to, mut from) = rtrb::RingBuffer::new(room);
        let (_p, spare, _w) = link(LiveConfig::default());
        let machine = Machine::new(48_000.0, spare).with_midi_out(to);
        let (mut tx, mut backend) = NullBackend::new(machine, 2, 48_000);
        tx.ui.send(sound_cmd(&Sounds::default().synth.slot(0).sound));
        let mut out = vec![0.0f32; 300 * 2];
        let (sent, n) = counted(|| {
            let mut sent = [0usize; 256];
            tx.ui.send(Command::Midi(MidiCmd::Port(true)));
            tx.ui.send(Command::Seq(SeqCmd::Tempo {
                bpm: 133.0,
                follows_tape: true,
                midi_clock: false,
                metronome: 0.5,
            }));
            tx.ui.send(Command::Seq(SeqCmd::Click(ClickRate::Eighths)));
            for i in 0..600usize {
                let note = 40 + (i / 2 % 48) as u8;
                tx.ui.send(match i % 2 {
                    0 => Command::NoteOn { note, velocity: 0.9 },
                    _ => Command::NoteOff { note },
                });
                tx.ui.send(Command::Midi(MidiCmd::Set(MidiSend {
                    channel: (i / 7 % 16) as u8,
                    notes: i % 31 != 0,
                    clock: i % 97 != 0,
                    other: i % 11 != 0,
                    remote: i / 50 % 2 == 1,
                    origin: if i / 100 % 2 == 0 { Origin::TapeStart } else { Origin::LoopIn },
                })));
                tx.ui.send(Command::Midi(MidiCmd::Controller { number: 1, value: (i % 128) as u8 }));
                tx.ui.send(Command::Detune((i % 24) as f32 - 12.0));
                tx.ui.send(Command::Midi(MidiCmd::Port(i % 211 != 210)));
                tx.ui.send(Command::Tape(if i / 150 % 2 == 0 {
                    TapeCmd::Play { reverse: false }
                } else {
                    TapeCmd::Stop
                }));
                tx.ui.send(Command::Seq(SeqCmd::Nudge((i % 3) as i8 - 1)));
                backend.pull_into(&mut out);
                while let Some(m) = from.pop().ok().filter(|_| room > 8 || i % 5 == 0) {
                    sent[m[0] as usize] += 1;
                }
            }
            sent
        });
        assert_eq!(n, 0, "allocations in the callback with room for {room}");
        assert!(sent[0xF8] > 0 && sent[0xFC] > 0 && sent[0x90..0xA0].iter().sum::<usize>() > 10, "{room}");
        assert!(sent[0xB0..0xC0].iter().sum::<usize>() > 10);
    }
}

/// Every layout on outputs wide enough and not, changed with the tape chopped, looped, styled,
/// recorded on and split for click sync, and a mixdown played back.
#[test]
fn the_tracks_on_their_own_channels_allocate_nothing_in_any_layout() {
    use reel_core::outs::{Layout, Outs};
    use reel_core::seq::SeqCmd;
    let mut tape = Tape::new(600 * reel_tape::RATE as i64);
    let x: Vec<[f32; 2]> = (0..200_000).map(|i| [(i as f32 * 0.03).sin() * 0.3; 2]).collect();
    for t in 0..4 {
        tape.record(t, 0.0, &x, |_| 1.0, reel_tape::WriteModel::Resampled);
    }
    for (rate, channels) in [(44_100u32, 2usize), (48_000, 8), (44_100, 9), (48_000, 10), (48_000, 18)] {
        let (panel, audio, mut workers) = link(LiveConfig::default());
        panel.set_tape(tape.shared_store(), tape.snapshot(), tape.capacity, None);
        let (mut tx, mut backend) = NullBackend::new(Machine::new(rate as f32, audio), channels, rate);
        let mut out = vec![0.0f32; 1_500 * channels];
        let (mut total, mut heard) = (0, 0.0f32);
        tx.ui.send(Command::Tape(TapeCmd::CountIn { beats: 0, bpm: 120.0 }));
        tx.ui.send(Command::Tape(TapeCmd::Play { reverse: false }));
        for step in 0..120usize {
            let cmds = [
                Command::Outs(Outs { layout: Layout::ALL[step % 3], track: step % 5 }),
                Command::Tape(TapeCmd::Chop(step % 7 < 3)),
                Command::Tape(TapeCmd::Style(reel_tape::Style::ALL[step % 4])),
                Command::Tape(TapeCmd::LoopSet { start: 1_000, end: 9_000 + step as i64 }),
                Command::Tape(TapeCmd::Break(step % 11 == 0)),
                Command::Seq(SeqCmd::Click(if step % 9 < 4 { ClickRate::Eighths } else { ClickRate::Off })),
                Command::NoteOn { note: 40 + step as u8 % 40, velocity: 0.8 },
                Command::NoteOff { note: 39 + step as u8 % 40 },
            ];
            while workers.pump() {}
            let ((), n) = counted(|| {
                for c in cmds {
                    tx.ui.send(c);
                }
                if step % 30 == 20 {
                    tx.ui.send(Command::Tape(TapeCmd::Arm { track: step % 4, still: false }));
                }
                backend.pull_into(&mut out);
            });
            total += n;
            heard = out.iter().fold(heard, |m, x| m.max(x.abs()));
        }
        assert_eq!(total, 0, "allocations in the callback with {channels} channels");
        assert!(heard > 0.1 && heard.is_finite(), "{heard}");
    }
}
