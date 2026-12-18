//! What leaves for a MIDI output: notes let go on the channel they were started on, a clock
//! compared with a count in whole numbers, and where it starts, stops and goes on.

use reel_audio::{MidiEvent, NullBackend, Parser, Senders, Sounding};
use reel_core::midi_out::{CLOCK, CONTINUE, MidiCmd, MidiOut, MidiSend, Origin, POSITION, START, STOP, wire};
use reel_core::seq::{Phrase, SeqCmd, SeqKind};
use reel_core::{Command, Machine, Sounds};
use reel_tape::live::{LiveConfig, LivePanel, Workers, link};
use reel_tape::{RATE, TapeCmd};

type Message = [u8; 3];
const RATE_OUT: u32 = 48_000;

struct Rig {
    tx: Senders<Command>,
    out: NullBackend<Machine>,
    workers: Workers,
    _panel: LivePanel,
    midi: rtrb::Consumer<Message>,
}

impl Rig {
    fn new(room: usize) -> Rig {
        let (panel, audio, workers) = link(LiveConfig::default());
        let tracks = std::sync::Arc::new(vec![reel_tape::Track::default(); reel_tape::TRACKS]);
        panel.set_tape(std::sync::Arc::new(reel_tape::MemStore::new()), tracks, 3_600 * RATE as i64, None);
        let (to, midi) = rtrb::RingBuffer::new(room);
        let machine = Machine::new(RATE_OUT as f32, audio).with_midi_out(to);
        let (tx, out) = NullBackend::new(machine, 2, RATE_OUT);
        let mut r = Rig { tx, out, workers, _panel: panel, midi };
        r.send(Sounds::default().synth.slot(0).sound.command());
        while r.workers.pump() {}
        r.pull(1);
        r
    }

    fn send(&mut self, c: Command) {
        assert!(self.tx.ui.send(c));
    }

    fn on(&mut self, note: u8) {
        self.send(Command::NoteOn { note, velocity: 1.0 });
    }

    fn off(&mut self, note: u8) {
        self.send(Command::NoteOff { note });
    }

    fn set(&mut self, s: MidiSend) {
        self.send(Command::Midi(MidiCmd::Set(s)));
    }

    fn tempo(&mut self, bpm: f64, follows_tape: bool, midi_clock: bool) {
        self.send(Command::Seq(SeqCmd::Tempo { bpm, follows_tape, midi_clock, metronome: 0.0 }));
    }

    fn play(&mut self) {
        self.send(Command::Tape(TapeCmd::Play { reverse: false }));
    }

    fn stop(&mut self) {
        self.send(Command::Tape(TapeCmd::Stop));
    }

    fn pull(&mut self, frames: usize) -> Vec<f32> {
        while self.workers.pump() {}
        self.out.pull(frames, 256)
    }

    fn sent(&mut self) -> Vec<Message> {
        std::iter::from_fn(|| self.midi.pop().ok()).collect()
    }

    /// What arrives after a block of `frames`.
    fn after(&mut self, frames: usize) -> Vec<Message> {
        self.pull(frames);
        self.sent()
    }

    fn beats(&self) -> u64 {
        self.out.engine().inner().seq_shared().beats.load(std::sync::atomic::Ordering::Relaxed)
    }
}

fn loud(out: &[f32]) -> f32 {
    out.iter().fold(0.0, |m, x| m.max(x.abs()))
}

fn only(v: &[Message], status: u8) -> usize {
    v.iter().filter(|m| m[0] == status).count()
}

#[test]
fn notes_leave_on_channel_one_until_another_is_set() {
    let mut r = Rig::new(64);
    r.on(60);
    r.on(60);
    r.off(60);
    r.off(60);
    r.send(Command::AllNotesOff);
    let same = vec![[0x90, 60, 127], [0x90, 60, 127], [0x80, 60, 0], [0x80, 60, 0], [0xB0, 123, 0]];
    assert_eq!(r.after(64), same);
    r.set(MidiSend { channel: 15, ..MidiSend::default() });
    r.on(60);
    r.send(Command::AllNotesOff);
    assert_eq!(r.after(64), vec![[0x9F, 60, 127], [0xBF, 123, 0]]);
}

#[test]
fn a_held_note_is_let_go_on_its_own_channel_when_the_channel_changes() {
    let mut r = Rig::new(64);
    r.on(60);
    r.on(64);
    r.set(MidiSend { channel: 4, ..MidiSend::default() });
    assert_eq!(r.after(64), vec![[0x90, 60, 127], [0x90, 64, 127], [0x80, 60, 0], [0x80, 64, 0]]);
    r.off(60);
    assert_eq!(r.after(64), Vec::<Message>::new(), "it was let go already");
    r.on(64);
    r.off(64);
    assert_eq!(r.after(64), vec![[0x94, 64, 127], [0x84, 64, 0]]);
}

#[test]
fn shutting_notes_out_lets_go_of_what_is_held_and_sends_no_more() {
    let mut r = Rig::new(64);
    r.on(60);
    r.set(MidiSend { notes: false, ..MidiSend::default() });
    r.off(60);
    r.on(62);
    r.off(62);
    r.send(Command::AllNotesOff);
    assert_eq!(r.after(64), vec![[0x90, 60, 127], [0x80, 60, 0]]);
    r.on(62);
    r.set(MidiSend::default());
    r.off(62);
    assert_eq!(only(&r.after(64), 0x90), 0, "a key already down starts nothing when notes are let out again");
}

#[test]
fn a_release_that_finds_the_ring_full_is_sent_as_soon_as_there_is_room() {
    let mut r = Rig::new(2);
    r.on(60);
    r.on(62);
    r.off(60);
    r.off(62);
    assert_eq!(r.after(64), vec![[0x90, 60, 127], [0x90, 62, 127]]);
    assert_eq!(r.after(64), vec![[0x80, 60, 0], [0x80, 62, 0]]);
    assert!(r.after(64).is_empty());
}

#[test]
fn as_a_controller_the_keys_are_sent_and_not_heard() {
    let remote = MidiSend { remote: true, ..MidiSend::default() };
    let mut r = Rig::new(64);
    r.on(60);
    assert!(loud(&r.pull(4_800)) > 0.02);
    r.set(remote);
    r.pull(96_000);
    assert_eq!(r.sent(), vec![[0x90, 60, 127], [0x80, 60, 0]], "the note held on the way in is let go");
    assert!(loud(&r.pull(4_800)) < 1e-4, "and dies away here");
    r.off(60);
    r.on(67);
    assert_eq!(loud(&r.pull(48_000)), 0.0);
    r.send(Command::Midi(MidiCmd::Controller { number: 2, value: 99 }));
    assert_eq!(r.after(64), vec![[0x90, 67, 127], [0xB0, 2, 99]]);
    r.set(MidiSend::default());
    assert_eq!(r.after(64), vec![[0x80, 67, 0]], "the note held on the way out is let go");
    r.off(67);
    r.on(60);
    assert!(loud(&r.pull(4_800)) > 0.02, "the keys play here again");
    assert_eq!(r.sent(), vec![[0x90, 60, 127]]);
}

#[test]
fn with_no_port_nothing_is_kept_for_the_next_one() {
    let mut r = Rig::new(64);
    r.on(60);
    assert_eq!(r.after(64).len(), 1);
    r.send(Command::Midi(MidiCmd::Port(false)));
    r.off(60);
    r.on(62);
    r.send(Command::Midi(MidiCmd::Port(true)));
    assert_eq!(r.after(64), vec![[0x80, 60, 0]], "only the release of the note sent before");
    r.on(64);
    assert_eq!(r.after(64), vec![[0x90, 64, 127]]);
}

#[derive(Clone, Copy)]
enum Do {
    /// Tenths of a BPM.
    Bpm(u64),
    Nudge(i8),
}

/// Where the clocks belong, counting in whole numbers: a clock is 100 parts of a frame's rate,
/// so each frame moves four times the tempo in tenths.
fn expected(frames: usize, events: &[(usize, Do)]) -> Vec<usize> {
    let clock = 100 * RATE_OUT as i128;
    let (mut place, mut next, mut tenths, mut out) = (0i128, 0i128, 1_200i128, Vec::new());
    for f in 0..frames {
        for (_, e) in events.iter().filter(|e| e.0 == f) {
            match e {
                Do::Bpm(b) => tenths = *b as i128,
                Do::Nudge(n) => place += *n as i128 * clock,
            }
        }
        while place >= next * clock {
            out.push(f);
            next += 1;
        }
        place += 4 * tenths;
    }
    out
}

#[test]
fn twenty_four_clocks_a_beat_through_tempo_changes_and_nudges() {
    let events = [
        (20_011, Do::Bpm(1_333)),
        (50_000, Do::Nudge(1)),
        (70_123, Do::Bpm(619)),
        (90_000, Do::Nudge(-1)),
        (90_000, Do::Nudge(-1)),
        (120_500, Do::Bpm(1_741)),
        (140_000, Do::Nudge(1)),
    ];
    let frames = 192_000;
    let want = expected(frames, &events);
    for block in [1, 61, 1_000] {
        let mut r = Rig::new(4096);
        r.tempo(120.0, true, false);
        r.play();
        let (mut at, mut seen) = (0, Vec::new());
        while at < frames {
            for (_, e) in events.iter().filter(|e| e.0 == at) {
                match e {
                    Do::Bpm(b) => r.tempo(*b as f64 / 10.0, true, false),
                    Do::Nudge(n) => r.send(Command::Seq(SeqCmd::Nudge(*n))),
                }
            }
            let stop = events.iter().map(|e| e.0).filter(|e| *e > at).min().unwrap_or(frames);
            let n = block.min(stop - at);
            if at % 4_096 < n {
                while r.workers.pump() {}
            }
            r.out.pull(n, n);
            let clocks = only(&r.sent(), CLOCK);
            seen.extend(std::iter::repeat_n(at..at + n, clocks));
            at += n;
        }
        assert_eq!(seen.len(), want.len(), "blocks of {block}");
        for (k, (s, w)) in seen.iter().zip(&want).enumerate() {
            assert!(s.contains(w), "blocks of {block}: clock {k} came in {s:?}, not at {w}");
        }
    }
    let beats: usize = expected(96_000, &[(0, Do::Bpm(1_200))]).len();
    assert_eq!(beats, 4 * 24);
}

#[test]
fn an_hour_of_clocks_does_not_drift() {
    let (to, mut from) = rtrb::RingBuffer::new(4096);
    let mut out = MidiOut::new(Some(to));
    let per_frame = 133.3 / 60.0 * 4.0 / RATE_OUT as f64;
    let frames = 3_600 * RATE_OUT as usize;
    let (mut left, mut n) = (frames, 0);
    while left > 0 {
        let k = left.min(1024);
        out.follow(true, true, 0.0);
        out.clocks(k, per_frame);
        n += std::iter::from_fn(|| from.pop().ok()).filter(|m| m[0] == CLOCK).count();
        left -= k;
    }
    assert_eq!(n as u64, (frames as u64 * 4 * 1_333).div_ceil(100 * RATE_OUT as u64));
}

#[test]
fn start_stop_and_continue_go_with_the_tape_and_say_where_it_is() {
    let step = 0.5 * RATE as f64 / 4.0;
    let mut r = Rig::new(4096);
    r.tempo(120.0, true, false);
    assert!(r.after(4_800).is_empty(), "nothing plays yet");
    r.play();
    assert_eq!(r.after(1), vec![[START, 0, 0], [CLOCK, 0, 0]], "the first clock comes with the start");
    r.stop();
    assert_eq!(r.after(256), vec![[STOP, 0, 0]]);
    assert!(r.after(4_800).is_empty(), "no clock while nothing plays");
    r.send(Command::Tape(TapeCmd::Locate(200.0 * step)));
    r.play();
    assert_eq!(r.after(1), vec![[POSITION, 200 % 128, 1], [CONTINUE, 0, 0], [CLOCK, 0, 0]]);
    r.stop();
    r.after(256);
    r.send(Command::Tape(TapeCmd::Locate(8.5 * step)));
    r.play();
    assert!(r.after(2_990).is_empty(), "between two sixteenths it waits for the next");
    assert_eq!(r.after(20), vec![[POSITION, 9, 0], [CONTINUE, 0, 0], [CLOCK, 0, 0]]);
}

#[test]
fn the_songs_origin_can_be_the_loops_start() {
    let step = 0.5 * RATE as f64 / 4.0;
    let mut r = Rig::new(4096);
    r.tempo(120.0, true, false);
    r.set(MidiSend { origin: Origin::LoopIn, ..MidiSend::default() });
    r.send(Command::Tape(TapeCmd::LoopPoints { start: Some((32.0 * step) as i64), end: Some((48.0 * step) as i64) }));
    r.send(Command::Tape(TapeCmd::Locate(36.0 * step)));
    r.play();
    assert_eq!(r.after(2)[..2], [[POSITION, 4, 0], [CONTINUE, 0, 0]]);
    r.stop();
    r.send(Command::Tape(TapeCmd::Locate(32.0 * step)));
    r.after(256);
    r.play();
    assert_eq!(r.after(2)[0], [START, 0, 0]);
    r.stop();
    r.send(Command::Tape(TapeCmd::Locate(31.0 * step)));
    r.after(256);
    r.play();
    assert!(r.after(5_990).is_empty(), "before the origin nothing runs");
    assert_eq!(r.after(20)[0], [START, 0, 0]);
}

#[test]
fn only_the_one_keeping_the_beat_sends_a_clock() {
    let realtime = |v: &[Message]| v.iter().filter(|m| m[0] >= 0xF0).count();
    let mut r = Rig::new(4096);
    r.tempo(120.0, false, false);
    r.play();
    assert_eq!(realtime(&r.after(48_000)), 0, "free sends none");
    r.tempo(120.0, true, true);
    for _ in 0..48 {
        r.tx.aux.send(Command::Seq(SeqCmd::Pulse));
        assert_eq!(realtime(&r.after(1_000)), 0, "a clock followed is not sent back");
    }
    for c in [SeqCmd::ClockStop, SeqCmd::ClockContinue, SeqCmd::ClockStart] {
        r.tx.aux.send(Command::Seq(c));
        assert_eq!(realtime(&r.after(1_000)), 0, "{c:?}");
    }
    r.stop();
    r.after(256);
    r.send(Command::Tape(TapeCmd::Locate(0.0)));
    r.tempo(120.0, true, false);
    r.set(MidiSend { clock: false, ..MidiSend::default() });
    r.play();
    assert_eq!(realtime(&r.after(7_000)), 0, "clock shut out");
    r.set(MidiSend::default());
    let v = r.after(5_010);
    assert_eq!(v[..2], [[POSITION, 2, 0], [CONTINUE, 0, 0]], "let out while the tape plays, it joins on a sixteenth");
    r.tempo(120.0, false, false);
    assert_eq!(r.after(48_000), vec![[STOP, 0, 0]], "leaving beat match stops the others");
}

fn events(v: &[Message], parser: &mut Parser) -> Vec<MidiEvent> {
    let mut out = Vec::new();
    for m in v {
        parser.feed(wire(m), |e| out.push(e));
    }
    out
}

#[test]
fn another_of_these_following_the_clock_keeps_the_same_beat_and_sends_none() {
    let phrase = || {
        let mut p = Phrase { kind: SeqKind::NoteLoop, count: 4, ..Phrase::default() };
        p.notes[..4].copy_from_slice(&[60, 62, 64, 65]);
        p
    };
    for block in [64, 480, 1_024] {
        let (mut a, mut b) = (Rig::new(4096), Rig::new(4096));
        a.tempo(120.0, true, false);
        b.tempo(90.0, true, true);
        for r in [&mut a, &mut b] {
            r.send(Command::Seq(SeqCmd::Phrase(phrase())));
            r.send(Command::Seq(SeqCmd::Arm(true)));
        }
        b.on(48);
        b.after(block);
        a.on(48);
        let mut parser = Parser::default();
        let (mut mine, mut theirs) = (Vec::new(), Vec::new());
        for k in 0..240_000 / block {
            if k == 60_000 / block {
                a.tempo(97.0, true, false);
            }
            if k == 120_000 / block {
                a.send(Command::Seq(SeqCmd::Nudge(2)));
            }
            if k == 180_000 / block {
                a.send(Command::Seq(SeqCmd::Nudge(-3)));
            }
            let sent = a.after(block);
            mine.extend(sent.iter().filter(|m| m[0] == 0x90).map(|m| m[1]));
            for e in events(&sent, &mut parser) {
                let c = match e {
                    MidiEvent::Clock => SeqCmd::Pulse,
                    MidiEvent::Start => SeqCmd::ClockStart,
                    MidiEvent::Continue => SeqCmd::ClockContinue,
                    MidiEvent::Stop => SeqCmd::ClockStop,
                    _ => continue,
                };
                assert!(b.tx.aux.send(Command::Seq(c)));
            }
            let back = b.after(block);
            assert!(back.iter().all(|m| m[0] < 0xF0), "{back:?}");
            theirs.extend(back.iter().filter(|m| m[0] == 0x90).map(|m| m[1]));
            assert!(mine.len().abs_diff(theirs.len()) <= 1, "blocks of {block}, {k}: {} {}", mine.len(), theirs.len());
        }
        assert!(mine.len() > 10, "{}", mine.len());
        assert_eq!(mine[..10], theirs[..10]);
        assert!(a.beats().abs_diff(b.beats()) <= 1, "{} {}", a.beats(), b.beats());
    }
}

#[test]
fn a_clock_goes_out_as_one_byte_and_a_position_as_three() {
    assert_eq!(wire(&[CLOCK, 0, 0]), [CLOCK]);
    assert_eq!(wire(&[START, 0, 0]), [START]);
    assert_eq!(wire(&[CONTINUE, 0, 0]), [CONTINUE]);
    assert_eq!(wire(&[STOP, 0, 0]), [STOP]);
    assert_eq!(wire(&[0xC3, 7, 0]), [0xC3, 7]);
    assert_eq!(wire(&[POSITION, 9, 1]), [POSITION, 9, 1]);
    assert_eq!(wire(&[0x91, 60, 100]), [0x91, 60, 100]);
}

#[test]
fn detune_moves_a_pitched_sound_by_cents_and_notes() {
    let pitch = |semis: f32, note: u8| {
        let mut r = Rig::new(64);
        let env = reel_dsp::Env { attack: 0.001, decay: 0.1, sustain: 1.0, release: 0.1 };
        let s = reel_core::Sound::new("plain", reel_dsp::Kind::Dual, [0.0; 4], env);
        r.send(s.command());
        r.send(Command::Detune(semis));
        r.on(note);
        r.pull(4_800);
        let x: Vec<f32> = r.pull(48_000).iter().step_by(2).copied().collect();
        x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f64
    };
    assert_eq!(pitch(3.0, 60), pitch(0.0, 63));
    let cents = 1_200.0 * (pitch(0.5, 72) / pitch(0.0, 72)).log2();
    assert!((cents - 50.0).abs() < 4.0, "{cents}");
}

#[test]
fn a_port_that_closes_is_first_told_to_end_what_it_was_sent() {
    let close = |sent: &[Message]| {
        let (mut s, mut out) = (Sounding::default(), Vec::new());
        sent.iter().for_each(|m| s.sent(m));
        s.close(|m| out.push(m));
        out
    };
    assert_eq!(close(&[]), vec![[0xB0, 123, 0]]);
    let held = [[0x92, 60, 90], [0x92, 64, 90], [0x82, 60, 0], [0x95, 100, 1], [START, 0, 0], [CLOCK, 0, 0]];
    assert_eq!(close(&held), vec![[STOP, 0, 0], [0x82, 64, 0], [0x85, 100, 0], [0xB2, 123, 0], [0xB5, 123, 0]]);
}
