//! Click sync at the device: where each pulse falls, what each side carries, and what starts,
//! stops and shifts the pulses. Places are compared with a count in whole numbers.

use reel_audio::{NullBackend, Senders};
use reel_core::click_sync::{ClickRate, ClickSync, PULSE_LEVEL, PULSE_SECONDS};
use reel_core::mixer::Mix;
use reel_core::seq::{Phrase, SeqCmd, SeqKind};
use reel_core::{Command, Machine, Sounds};
use reel_tape::TapeCmd;
use reel_tape::live::{LiveConfig, LivePanel, Workers, link};

struct Rig {
    tx: Senders<Command>,
    out: NullBackend<Machine>,
    workers: Workers,
    _panel: LivePanel,
    midi: rtrb::Consumer<[u8; 3]>,
}

impl Rig {
    fn new(rate: u32, channels: usize) -> Rig {
        let (panel, audio, workers) = link(LiveConfig::default());
        let tracks = std::sync::Arc::new(vec![reel_tape::Track::default(); reel_tape::TRACKS]);
        panel.set_tape(std::sync::Arc::new(reel_tape::MemStore::new()), tracks, 3_600 * reel_tape::RATE as i64, None);
        let (to, midi) = rtrb::RingBuffer::new(4096);
        let machine = Machine::new(rate as f32, audio).with_midi_out(to);
        let (tx, out) = NullBackend::new(machine, channels, rate);
        let mut r = Rig { tx, out, workers, _panel: panel, midi };
        r.send(Sounds::default().synth.slot(0).sound.command());
        while r.workers.pump() {}
        r.pull(1, 1);
        r
    }

    fn send(&mut self, c: Command) {
        assert!(self.tx.ui.send(c));
    }

    fn seq(&mut self, c: SeqCmd) {
        self.send(Command::Seq(c));
    }

    fn tempo(&mut self, bpm: f64) {
        self.seq(SeqCmd::Tempo { bpm, follows_tape: true, midi_clock: false, metronome: 0.0 });
    }

    fn pull(&mut self, frames: usize, block: usize) -> Vec<f32> {
        while self.workers.pump() {}
        self.out.pull(frames, block)
    }
}

/// The first frame of each pulse on the left of interleaved `out`.
fn starts(out: &[f32], channels: usize) -> Vec<usize> {
    let left: Vec<f32> = out.iter().step_by(channels).copied().collect();
    (0..left.len()).filter(|i| left[*i] == PULSE_LEVEL && (*i == 0 || left[i - 1] != PULSE_LEVEL)).collect()
}

/// Something done to the clock, at a frame.
#[derive(Clone, Copy)]
enum Do {
    /// Tenths of a BPM.
    Bpm(u64),
    /// Quarters of a MIDI clock.
    Nudge(i8),
    Rate(ClickRate),
}

/// Where the pulses belong, counting the beat in whole numbers: a step is 600 parts a frame, so
/// each frame moves four times the tempo in tenths.
fn expected(rate: u64, frames: usize, events: &[(usize, Do)]) -> Vec<usize> {
    let step = 600 * rate as i128;
    let (mut place, mut next, mut every, mut tenths, mut on) = (0i128, 0i128, 2i128, 1_200i128, true);
    let (mut rest, mut out) = (0usize, Vec::new());
    for f in 0..frames {
        for (_, e) in events.iter().filter(|e| e.0 == f) {
            match e {
                Do::Bpm(b) => tenths = *b as i128,
                Do::Nudge(q) => place += *q as i128 * step / 24,
                Do::Rate(r) => {
                    on = *r != ClickRate::Off;
                    let was = every;
                    every = if *r == ClickRate::Sixteenths { 1 } else { 2 };
                    if every > was {
                        next += next % 2;
                    } else if every < was && next >= 1 && (next - 1) * step > place {
                        next -= 1;
                    }
                }
            }
        }
        if place >= next * step && rest == 0 {
            if on {
                out.push(f);
            }
            next += every;
            rest = 2 * (PULSE_SECONDS * rate as f64).round() as usize;
        }
        rest = rest.saturating_sub(1);
        place += 4 * tenths;
    }
    out
}

fn run(rate: u32, block: usize, frames: usize, events: &[(usize, Do)]) -> Vec<f32> {
    let mut r = Rig::new(rate, 2);
    r.tempo(120.0);
    r.seq(SeqCmd::Click(ClickRate::Eighths));
    r.send(Command::Tape(TapeCmd::Play { reverse: false }));
    let mut out = Vec::new();
    let mut at = 0;
    for k in 0..=events.len() {
        let until = events.get(k).map_or(frames, |e| e.0);
        out.extend(r.pull(until - at, block));
        at = until;
        match events.get(k).map(|e| e.1) {
            Some(Do::Bpm(b)) => r.tempo(b as f64 / 10.0),
            Some(Do::Nudge(q)) if q % 4 == 0 => r.seq(SeqCmd::Nudge(q / 4)),
            Some(Do::Nudge(q)) => r.seq(SeqCmd::NudgeFine(q)),
            Some(Do::Rate(c)) => r.seq(SeqCmd::Click(c)),
            None => {}
        }
    }
    out
}

#[test]
fn a_pulse_lands_on_its_exact_frame_at_any_tempo_rate_and_block() {
    for (rate, tenths, pulse) in [
        (48_000, 1_333, ClickRate::Eighths),
        (48_000, 977, ClickRate::Sixteenths),
        (44_100, 1_200, ClickRate::Sixteenths),
        (44_100, 1_741, ClickRate::Eighths),
        (44_100, 619, ClickRate::Sixteenths),
    ] {
        let events = [(0, Do::Bpm(tenths)), (0, Do::Rate(pulse))];
        let frames = 8 * rate as usize;
        let want = expected(rate as u64, frames, &events);
        assert!(want.len() > 15 && want[0] == 0);
        for block in [61, 256, 1_000, 4_096] {
            let got = starts(&run(rate, block, frames, &events), 2);
            assert_eq!(got, want, "{rate} Hz, {} BPM, blocks of {block}", tenths as f64 / 10.0);
        }
    }
}

#[test]
fn an_hour_of_pulses_does_not_drift_by_a_frame() {
    for (rate, tenths, pulse) in [(48_000u64, 1_333u64, ClickRate::Sixteenths), (44_100, 977, ClickRate::Eighths)] {
        let every = if pulse == ClickRate::Sixteenths { 1 } else { 2 };
        let per_frame = tenths as f64 / 10.0 / 60.0 * 4.0 / rate as f64;
        let mut c = ClickSync::new(rate as f32, 1024);
        c.set(pulse);
        c.run(true);
        let mut buf = vec![0.0f32; 1024 * 2];
        let (mut at, mut k, mut high) = (0u64, 0u64, false);
        while at < 3_600 * rate {
            buf.fill(0.0);
            c.process(1024, per_frame);
            c.split(&mut buf, 2);
            for (i, f) in buf.as_chunks::<2>().0.iter().enumerate() {
                if f[0] > 0.0 && !high {
                    let want = (k * every * rate * 150).div_ceil(tenths);
                    assert_eq!(at + i as u64, want, "pulse {k} at {rate} Hz");
                    k += 1;
                }
                high = f[0] > 0.0;
            }
            at += 1024;
        }
        assert!(k as f64 > 3_600.0 * tenths as f64 / 600.0 * 4.0 / every as f64 - 1.0, "{k}");
    }
}

#[test]
fn tempo_changes_nudges_and_a_new_pulse_value_miss_and_double_nothing() {
    for rate in [44_100u32, 48_000] {
        let s = rate as usize;
        let mut events = vec![
            (s / 3, Do::Bpm(1_337)),
            (s / 2, Do::Nudge(4)),
            (s, Do::Nudge(-4)),
            (s + 1, Do::Nudge(-4)),
            (s + 700, Do::Bpm(911)),
            (2 * s, Do::Nudge(1)),
            (2 * s + 300, Do::Rate(ClickRate::Sixteenths)),
            (3 * s, Do::Nudge(-1)),
            (3 * s + 11, Do::Bpm(2_400)),
            (4 * s, Do::Rate(ClickRate::Eighths)),
            (5 * s, Do::Rate(ClickRate::Off)),
            (5 * s + 9_000, Do::Rate(ClickRate::Eighths)),
        ];
        events.extend((0..12).map(|k| (6 * s + k * 400, Do::Nudge(4))));
        let frames = 8 * s;
        let want = expected(rate as u64, frames, &events);
        let gaps: Vec<usize> = want.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(*gaps.iter().min().unwrap() >= s / 100, "two pulses never run together: {gaps:?}");
        for block in [64, 333, 1_024] {
            let got = starts(&run(rate, block, frames, &events), 2);
            assert_eq!(got, want, "{rate} Hz, blocks of {block}");
        }
    }
}

#[test]
fn every_pulse_is_five_milliseconds_at_one_level_whatever_the_volume() {
    for volume in [0.0, 80.0, 99.0] {
        let mut r = Rig::new(48_000, 2);
        r.send(Command::Mix(Mix { volume, ..Mix::default() }));
        r.tempo(120.0);
        r.seq(SeqCmd::Click(ClickRate::Eighths));
        r.send(Command::NoteOn { note: 60, velocity: 1.0 });
        r.pull(4_800, 256);
        r.send(Command::Tape(TapeCmd::Play { reverse: false }));
        let out = r.pull(48_000, 256);
        for (i, f) in out.as_chunks::<2>().0.iter().enumerate() {
            let want = if i % 12_000 < 240 { PULSE_LEVEL } else { 0.0 };
            assert_eq!(f[0], want, "frame {i} at volume {volume}");
        }
        let right = out.iter().skip(1).step_by(2).fold(0.0f32, |m, x| m.max(x.abs()));
        assert_eq!(right > 0.001, volume > 0.0, "{right}");
    }
}

fn chord(channels: usize, click: ClickRate) -> Vec<f32> {
    let mut r = Rig::new(48_000, channels);
    let mut mix = Mix::default();
    mix.out.left = 60.0;
    r.send(Command::Mix(mix));
    r.seq(SeqCmd::Tempo { bpm: 120.0, follows_tape: true, midi_clock: false, metronome: 0.6 });
    r.seq(SeqCmd::Click(click));
    r.send(Command::Tape(TapeCmd::Play { reverse: false }));
    for note in [60, 64, 71] {
        r.send(Command::NoteOn { note, velocity: 0.9 });
    }
    r.pull(48_000, 256)
}

#[test]
fn the_right_side_is_the_whole_sound_as_mono_and_the_left_only_pulses() {
    let (whole, split) = (chord(2, ClickRate::Off), chord(2, ClickRate::Sixteenths));
    let pairs = whole.as_chunks::<2>().0.iter().zip(split.as_chunks::<2>().0);
    let mut apart = 0;
    for (i, (w, s)) in pairs.enumerate().skip(480) {
        assert_eq!(s[1], 0.5 * (w[0] + w[1]), "frame {i}");
        assert!(s[0] == 0.0 || s[0] == PULSE_LEVEL, "frame {i}: {}", s[0]);
        apart += usize::from(w[0] != w[1]);
    }
    assert!(apart > 40_000, "the sound had two different sides to add up");
}

#[test]
fn one_channel_is_never_split_and_four_are_split_in_pairs() {
    assert!(chord(1, ClickRate::Off) == chord(1, ClickRate::Eighths), "one channel carries the sound alone");
    let (two, four) = (chord(2, ClickRate::Eighths), chord(4, ClickRate::Eighths));
    for (a, b) in two.as_chunks::<2>().0.iter().zip(four.as_chunks::<4>().0) {
        assert_eq!([a[0], a[1], a[0], a[1]], *b);
    }
}

#[test]
fn the_meter_and_the_picture_of_the_sound_never_see_the_pulse() {
    let mut r = Rig::new(48_000, 2);
    r.seq(SeqCmd::Click(ClickRate::Sixteenths));
    r.send(Command::Tape(TapeCmd::Play { reverse: false }));
    assert!(!starts(&r.pull(48_000, 256), 2).is_empty());
    assert_eq!(r.out.engine().status().take_peak(), 0.0);
}

#[test]
fn pulses_start_with_the_first_thing_to_play_and_stop_with_the_last() {
    let mut r = Rig::new(48_000, 2);
    r.tempo(120.0);
    r.seq(SeqCmd::Click(ClickRate::Eighths));
    assert!(starts(&r.pull(48_000, 256), 2).is_empty(), "none while nothing plays");
    let mut p = Phrase { kind: SeqKind::NoteLoop, count: 2, ..Phrase::default() };
    p.notes[..2].copy_from_slice(&[60, 62]);
    r.seq(SeqCmd::Phrase(p));
    r.seq(SeqCmd::Arm(true));
    while r.midi.pop().is_ok() {}
    r.seq(SeqCmd::Start(60));
    let mut notes = Vec::new();
    let mut out = Vec::new();
    for f in 0..14_000 {
        out.extend(r.pull(1, 1));
        while let Ok(m) = r.midi.pop() {
            if m[0] == 0x90 {
                notes.push(f);
            }
        }
    }
    assert_eq!(starts(&out, 2), vec![0, 12_000]);
    assert!(notes[0] == 0 && (notes[2] == 11_999 || notes[2] == 12_000), "with the notes: {notes:?}");
    r.send(Command::Tape(TapeCmd::Play { reverse: false }));
    r.pull(6_000, 256);
    r.seq(SeqCmd::Stop);
    assert_eq!(starts(&r.pull(12_000, 256), 2), vec![4_000], "the tape plays on, and so does the pulse");
    r.send(Command::Tape(TapeCmd::Stop));
    assert!(starts(&r.pull(48_000, 256), 2).is_empty());
    r.send(Command::Tape(TapeCmd::Play { reverse: false }));
    assert_eq!(starts(&r.pull(13_000, 256), 2), vec![0, 12_000], "each start is a first pulse");
}

#[test]
fn the_pulse_keeps_time_through_a_loop_a_jump_a_break_and_a_reverse() {
    let mut r = Rig::new(48_000, 2);
    r.tempo(120.0);
    r.seq(SeqCmd::Click(ClickRate::Eighths));
    r.send(Command::Tape(TapeCmd::LoopSet { start: 0, end: 30_001 }));
    r.send(Command::Tape(TapeCmd::Play { reverse: false }));
    let mut out = r.pull(50_000, 250);
    for c in [TapeCmd::Break(true), TapeCmd::LoopOn(false), TapeCmd::Locate(900_000.0), TapeCmd::Reverse(true)] {
        r.send(Command::Tape(c));
        out.extend(r.pull(20_000, 250));
        let t = r.out.engine().inner().transport();
        assert!(t.playing(), "after {c:?} at {}", t.head());
    }
    assert_eq!(starts(&out, 2), (0..130_000).step_by(12_000).collect::<Vec<_>>());
}

#[test]
fn the_pulse_follows_the_tempo_as_the_tapes_speed_moves_it() {
    let mut r = Rig::new(48_000, 2);
    r.tempo(120.0);
    r.seq(SeqCmd::Click(ClickRate::Eighths));
    r.send(Command::Tape(TapeCmd::Speed(1.5)));
    r.send(Command::Tape(TapeCmd::Play { reverse: false }));
    assert_eq!(starts(&r.pull(33_000, 256), 2), vec![0, 8_000, 16_000, 24_000, 32_000]);
}

#[test]
fn under_a_midi_clock_a_pulse_comes_with_every_twelfth_clock() {
    let mut r = Rig::new(48_000, 2);
    r.seq(SeqCmd::Tempo { bpm: 90.0, follows_tape: false, midi_clock: true, metronome: 0.0 });
    r.seq(SeqCmd::Click(ClickRate::Eighths));
    r.send(Command::Tape(TapeCmd::Play { reverse: false }));
    assert!(starts(&r.pull(24_000, 250), 2).is_empty(), "it waits for the first clock");
    let mut out = Vec::new();
    for _ in 0..25 {
        r.seq(SeqCmd::Pulse);
        out.extend(r.pull(1_000, 250));
    }
    assert_eq!(starts(&out, 2), vec![0, 12_000, 24_000]);
    r.seq(SeqCmd::Nudge(3));
    let mut out = Vec::new();
    for _ in 0..10 {
        r.seq(SeqCmd::Pulse);
        out.extend(r.pull(1_000, 250));
    }
    assert_eq!(starts(&out, 2), vec![8_000], "three clocks sooner");
}

#[test]
fn the_tape_takes_its_speed_from_a_midi_clock_when_linked_and_does_not_drift() {
    let mut r = Rig::new(48_000, 2);
    r.seq(SeqCmd::Tempo { bpm: 100.0, follows_tape: false, midi_clock: true, metronome: 0.0 });
    r.seq(SeqCmd::TapeFollows(true));
    r.send(Command::Tape(TapeCmd::Play { reverse: false }));
    let per_clock = 48_000.0 * 60.0 / (110.0 * 24.0);
    let (mut sent, mut at) = (0, 0usize);
    let mut heads = Vec::new();
    let secs = 120;
    while at < secs * 48_000 {
        while sent as f64 * per_clock <= at as f64 {
            r.seq(SeqCmd::Pulse);
            sent += 1;
        }
        r.pull(480, 480);
        at += 480;
        if at.is_multiple_of(48_000) {
            let t = r.out.engine().inner().transport();
            heads.push(t.head() / reel_tape::RATE as f64 - 1.1 * at as f64 / 48_000.0);
            if at > 20 * 48_000 {
                assert!((t.speed() - 1.1).abs() < 0.006, "{} at {} s", t.speed(), at / 48_000);
            }
        }
    }
    let (early, late) = (heads[40], heads[secs - 1]);
    assert!((late - early).abs() < 0.015, "the tape keeps its place on the clock: {early:.4} to {late:.4} s");
    r.seq(SeqCmd::TapeFollows(false));
    r.send(Command::Tape(TapeCmd::Speed(1.0)));
    r.pull(4_800, 480);
    assert_eq!(r.out.engine().inner().transport().speed(), 1.0);
}

#[test]
fn a_nudge_moves_the_rolling_tape_and_the_notes_by_one_clock_and_leaves_the_tempo() {
    let head = |nudges: &[SeqCmd]| {
        let mut r = Rig::new(48_000, 2);
        r.seq(SeqCmd::Tempo { bpm: 120.0, follows_tape: false, midi_clock: false, metronome: 0.0 });
        r.send(Command::Tape(TapeCmd::Play { reverse: false }));
        r.pull(24_000, 256);
        for n in nudges {
            r.seq(*n);
        }
        r.pull(96_000, 256);
        let m = r.out.engine().inner();
        assert_eq!(m.seq_shared().bpm(), 120.0);
        assert_eq!(m.transport().speed(), 1.0);
        m.transport().head()
    };
    let still = head(&[]);
    let clock = 0.5 * 44_100.0 / 24.0;
    for (n, want) in [
        (vec![SeqCmd::Nudge(1)], clock),
        (vec![SeqCmd::Nudge(-1)], -clock),
        (vec![SeqCmd::NudgeFine(1)], clock / 4.0),
        (vec![SeqCmd::Nudge(1), SeqCmd::Nudge(1), SeqCmd::Nudge(-1)], clock),
    ] {
        let moved = head(&n) - still;
        assert!((moved - want).abs() < 1e-3, "{n:?}: {moved} of {want}");
    }
    let mut r = Rig::new(48_000, 2);
    r.seq(SeqCmd::Nudge(-12));
    r.send(Command::Tape(TapeCmd::Play { reverse: false }));
    r.seq(SeqCmd::Click(ClickRate::Eighths));
    assert_eq!(starts(&r.pull(13_000, 256), 2), vec![0, 12_000], "a nudge with nothing playing is let go");
}

/// A follower of the main out set to move the volume: what it hears, and so the sound, is the
/// same with the output split.
#[test]
fn a_modulator_following_the_main_out_never_hears_the_pulse() {
    use reel_core::{ModKind, Module, Sound};
    use reel_dsp::{Env, Kind};
    let play = |amount: f32, click: ClickRate| {
        let held = Env { attack: 0.002, decay: 0.02, sustain: 1.0, release: 0.02 };
        let params = [2.5 / 3.0, amount, 0.5 / 4.0, 0.5 / 3.0];
        let modulator = Module { kind: ModKind::Follower, params, shifted: [0.0; 4], on: true };
        let sound = Sound { modulator, ..Sound::new("tone", Kind::Fm, [0.0, 0.15, 0.0, 0.0], held) };
        let mut r = Rig::new(48_000, 2);
        r.send(sound.command());
        r.tempo(120.0);
        r.seq(SeqCmd::Click(click));
        r.send(Command::Tape(TapeCmd::Play { reverse: false }));
        r.send(Command::NoteOn { note: 57, velocity: 0.9 });
        r.pull(96_000, 256)
    };
    let mono = |v: &[f32]| v.as_chunks::<2>().0.iter().skip(480).map(|f| 0.5 * (f[0] + f[1])).collect::<Vec<_>>();
    let whole = mono(&play(1.0, ClickRate::Off));
    let split = play(1.0, ClickRate::Sixteenths);
    assert!(starts(&split, 2).len() > 10);
    let right: Vec<f32> = split.as_chunks::<2>().0.iter().skip(480).map(|f| f[1]).collect();
    assert!(whole == right);
    assert!(whole != mono(&play(0.5, ClickRate::Off)), "the follower does move the sound");
}

#[test]
fn after_a_count_in_the_first_pulse_is_on_the_first_frame_recorded() {
    let mut r = Rig::new(48_000, 2);
    r.tempo(133.3);
    r.seq(SeqCmd::Click(ClickRate::Eighths));
    r.send(Command::Tape(TapeCmd::CountIn { beats: 4, bpm: 133.3 }));
    r.send(Command::Tape(TapeCmd::Arm { track: 0, still: false }));
    r.send(Command::Tape(TapeCmd::Play { reverse: false }));
    let (mut out, mut began) = (Vec::new(), None);
    for f in 0..100_000 {
        out.extend(r.pull(1, 1));
        let t = r.out.engine().inner().transport();
        if began.is_none() && t.head() > 0.0 {
            assert!(t.recording());
            began = Some(f);
        }
    }
    let first = starts(&out, 2)[0];
    let began = began.expect("the tape starts after the count-in");
    assert!(first > 80_000 && first.abs_diff(began) <= 1, "pulse {first}, tape {began}");
}
