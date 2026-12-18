//! The paired loops and the drawn line: every note on its frame at 120 BPM and 48 kHz, where a
//! sixteenth is 6000 frames.

mod seqs;
use reel_core::seq::{
    COLUMNS, DIVIDERS, KeyLoop, LINE_LOW, LOOPS, Line, PairMode, Pairs, Phrase, REST, SeqCmd, SeqKind, loop_of,
};
use seqs::Rig;

const STEP: usize = 6_000;

/// Loop C plays 60 on every fourth step of 8, loop D 70 and 72 on the odd steps of 6, loop E 80
/// on each step of 1.
fn pairs(mode: PairMode, hold: bool) -> Phrase {
    let mut p = Pairs { loops: [KeyLoop::empty(); LOOPS], swing: 0.0, hold, mode };
    (p.loops[0].length, p.loops[1].length, p.loops[2].length) = (8, 6, 1);
    p.loops[0].steps[0][0] = 60;
    p.loops[0].steps[4][0] = 60;
    for i in [1, 3, 5] {
        p.loops[1].steps[i][..2].copy_from_slice(&[70, 72]);
    }
    p.loops[2].steps[0][0] = 80;
    Phrase { kind: SeqKind::Pairs, pairs: p, ..Phrase::default() }
}

/// Runs `steps` sixteenths a frame at a time; the notes started and the step each is on.
fn steps(r: &mut Rig, steps: usize) -> Vec<(usize, u8)> {
    r.run(steps * STEP, 1);
    r.ons()
        .into_iter()
        .map(|(f, n)| {
            assert_eq!(f % STEP, 0, "note {n} at {f} is on a step");
            (f / STEP, n)
        })
        .collect()
}

#[test]
fn every_white_key_has_its_own_loop_and_black_keys_play_the_sound() {
    let whites: Vec<usize> = (53..=76).filter_map(loop_of).collect();
    assert_eq!(whites, [10, 11, 12, 13, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9], "fourteen white keys from F3 to E5");
    assert_eq!(loop_of(60), loop_of(84), "two octaves up they come round again");
    assert!((0..=127).all(|n| loop_of(n).is_some() != [1, 3, 6, 8, 10].contains(&(n % 12))));
    let mut r = Rig::new(48_000.0, 120.0);
    r.arm(pairs(PairMode::Join, true));
    r.down(61);
    r.run(STEP, 64);
    r.up(61);
    assert_eq!(r.ons(), [(0, 61)]);
    assert!(!r.m.sequencer().playing());
}

#[test]
fn a_second_key_joins_its_loop_in_step_with_the_first() {
    let mut r = Rig::new(48_000.0, 120.0);
    r.arm(pairs(PairMode::Join, false));
    r.down(60);
    assert_eq!(steps(&mut r, 10), [(0, 60), (4, 60), (8, 60)], "its own loop of eight steps");
    r.run(STEP / 2, 1);
    r.down(62);
    r.run(STEP / 2, 1);
    r.ons();
    let got = steps(&mut r, 8);
    assert_eq!(
        got,
        [(12, 60), (13, 70), (13, 72), (15, 70), (15, 72), (16, 60), (17, 70), (17, 72), (19, 70), (19, 72)]
    );
    r.up(60);
    assert_eq!(steps(&mut r, 4), [(21, 70), (21, 72), (23, 70), (23, 72)], "the one still held goes on");
    r.up(62);
    r.heard.clear();
    assert_eq!(steps(&mut r, 4), [], "and it stops with the last key");
}

#[test]
fn three_keys_play_the_first_and_the_newest() {
    let mut r = Rig::new(48_000.0, 120.0);
    r.arm(pairs(PairMode::Join, false));
    for k in [60, 62, 64] {
        r.down(k);
    }
    assert_eq!(steps(&mut r, 3), [(0, 60), (1, 80), (2, 80), (3, 80)]);
}

#[test]
fn replace_waits_for_the_first_key_to_be_let_go() {
    let mut r = Rig::new(48_000.0, 120.0);
    r.arm(pairs(PairMode::Replace, false));
    r.down(60);
    r.down(62);
    assert_eq!(steps(&mut r, 5), [(0, 60), (4, 60)], "only the first while both are held");
    r.up(60);
    assert_eq!(steps(&mut r, 5), [(7, 70), (7, 72), (9, 70), (9, 72)], "then the second, still in step");

    let mut r = Rig::new(48_000.0, 120.0);
    r.arm(pairs(PairMode::Replace, true));
    r.down(60);
    r.up(60);
    assert_eq!(steps(&mut r, 5).len(), 2, "hold keeps the first on");
    r.down(62);
    r.up(62);
    assert_eq!(steps(&mut r, 3), [(7, 70), (7, 72)], "and the next key pressed takes over");
}

#[test]
fn a_fill_plays_instead_while_its_key_is_held() {
    for hold in [false, true] {
        let mut r = Rig::new(48_000.0, 120.0);
        r.arm(pairs(PairMode::FillIn, hold));
        r.down(60);
        if hold {
            r.up(60);
        }
        assert_eq!(steps(&mut r, 2), [(0, 60)]);
        r.down(62);
        assert_eq!(steps(&mut r, 4), [(3, 70), (3, 72), (5, 70), (5, 72)], "hold {hold}: step 4 is the fill's");
        r.up(62);
        assert_eq!(steps(&mut r, 3), [(8, 60)], "hold {hold}: back to the first, in step");
    }
}

#[test]
fn with_hold_a_key_adds_its_loop_or_takes_it_away() {
    let mut r = Rig::new(48_000.0, 120.0);
    r.arm(pairs(PairMode::Join, true));
    let tap = |r: &mut Rig, k| {
        r.down(k);
        r.up(k);
    };
    tap(&mut r, 60);
    tap(&mut r, 62);
    assert_eq!(steps(&mut r, 2), [(0, 60), (1, 70), (1, 72)]);
    tap(&mut r, 64);
    assert_eq!(steps(&mut r, 2), [(3, 80), (4, 60), (4, 80)], "a third takes the place of the newer one");
    tap(&mut r, 60);
    assert_eq!(steps(&mut r, 2), [(5, 80), (6, 80)]);
    tap(&mut r, 64);
    assert!(!r.m.sequencer().playing(), "with the last one gone it stops");
    r.heard.clear();
    assert_eq!(steps(&mut r, 2), []);
    tap(&mut r, 60);
    steps(&mut r, 1);
    r.seq(SeqCmd::Phrase(pairs(PairMode::Join, false)));
    assert!(!r.m.sequencer().playing(), "hold off with no key down stops it");
}

#[test]
fn swing_delays_every_second_step_and_a_shared_note_sounds_once() {
    let mut p = pairs(PairMode::Join, false);
    p.pairs.swing = 0.5;
    p.pairs.loops[1].steps[0][0] = 60;
    let mut r = Rig::new(48_000.0, 120.0);
    r.arm(p);
    r.down(60);
    r.down(62);
    r.run(2 * STEP, 1);
    let late = STEP + STEP / 4;
    let got: Vec<_> = r.ons().into_iter().filter(|e| e.0 > 0).collect();
    assert_eq!(got, [(late, 70), (late, 72)]);
    let mut r = Rig::new(48_000.0, 120.0);
    p.pairs.loops[0].steps[1][0] = 70;
    p.pairs.swing = 0.0;
    r.arm(p);
    r.down(60);
    r.down(62);
    assert_eq!(steps(&mut r, 1), [(0, 60), (1, 70), (1, 72)], "70 is in both loops");
}

#[test]
fn the_starting_loops_all_play_and_drum_mode_has_its_own() {
    let (synth, drum) = (Pairs::starting(false), Pairs::starting(true));
    for p in [&synth, &drum] {
        for (i, l) in p.loops.iter().enumerate() {
            assert!((1..=32).contains(&l.length), "loop {i}");
            let notes = l.steps[..l.length as usize].iter().filter(|s| s[0] != REST).count();
            assert!(notes >= 2, "loop {i} has {notes} notes");
            assert!(p.loops[..i].iter().all(|o| o != l), "loop {i} is its own");
        }
    }
    assert!(synth.loops != drum.loops);
    let mut r = Rig::new(48_000.0, 120.0);
    r.arm(Phrase { kind: SeqKind::Pairs, ..Phrase::default() });
    r.down(60);
    assert_eq!(steps(&mut r, 4), [(0, 60), (2, 63), (4, 67)], "a new user's first key plays at once");
}

#[test]
fn the_pairs_go_on_where_a_midi_stop_left_them() {
    let mut r = Rig::new(48_000.0, 120.0);
    r.seq(SeqCmd::Tempo { bpm: 120.0, follows_tape: false, midi_clock: true, metronome: 0.0 });
    r.arm(pairs(PairMode::Join, true));
    r.down(60);
    r.up(60);
    let pulses = |r: &mut Rig, n: usize| {
        for _ in 0..n {
            r.seq(SeqCmd::Pulse);
            r.run(10, 10);
        }
        r.ons().into_iter().map(|e| e.1).collect::<Vec<_>>()
    };
    assert_eq!(pulses(&mut r, 1), [60], "the first note waits for the clock");
    r.seq(SeqCmd::ClockStop);
    assert!(!r.m.sequencer().playing());
    r.seq(SeqCmd::ClockContinue);
    assert_eq!(pulses(&mut r, 23), [] as [u8; 0]);
    assert_eq!(pulses(&mut r, 1), [60], "step 5, 24 clocks on");
}

/// A line level at C4 for four columns, up to E4 for two, then nothing, then C4 and G4 together.
fn line(speed: u8, hold: bool) -> Phrase {
    let row = |n: u8| 1u32 << (n - LINE_LOW);
    let mut l = Line { speed, hold, ..Line::default() };
    l.columns[..4].fill(row(60));
    l.columns[4..6].fill(row(64));
    l.columns[8] = row(60) | row(67);
    Phrase { kind: SeqKind::Line, line: l, ..Phrase::default() }
}

#[test]
fn the_height_of_the_line_is_its_pitch_and_a_level_line_holds_its_note() {
    let half = STEP / 2;
    let mut r = Rig::new(48_000.0, 120.0);
    r.arm(line(2, false));
    r.down(60);
    r.run(10 * half, 1);
    let want = [
        (0, 60, 127),
        (4 * half, 60, 0),
        (4 * half, 64, 127),
        (6 * half, 64, 0),
        (8 * half, 67, 127),
        (8 * half, 60, 127),
        (9 * half, 60, 0),
        (9 * half, 67, 0),
    ];
    let mut got = r.heard.clone();
    let mut want = want.to_vec();
    got.sort();
    want.sort();
    assert_eq!(got, want);
    r.heard.clear();
    r.up(60);
    r.run(half, 1);
    assert_eq!(r.heard, [], "and it stops with the key");
}

#[test]
fn the_divider_runs_from_a_quarter_of_the_speed_to_sixteen_times_it() {
    let want = [
        ("/4", 12_000.0),
        ("/2", 6_000.0),
        ("x1", 3_000.0),
        ("x2", 1_500.0),
        ("x4", 750.0),
        ("x8", 375.0),
        ("x16", 187.5),
    ];
    for (i, (name, column)) in want.into_iter().enumerate() {
        assert_eq!(DIVIDERS[i].0, name);
        let mut r = Rig::new(48_000.0, 120.0);
        r.arm(line(i as u8, false));
        r.down(60);
        r.run((column * 5.0) as usize, 1);
        let got = r.ons();
        assert_eq!(got, [(0, 60), ((column * 4.0) as usize, 64)], "{name}");
    }
}

#[test]
fn a_key_plays_the_line_from_its_start_moved_to_that_key_and_the_page_comes_round() {
    let mut r = Rig::new(48_000.0, 120.0);
    r.arm(line(6, false));
    r.down(67);
    r.run((187.5 * COLUMNS as f64) as usize, 1);
    let got: Vec<u8> = r.ons().into_iter().map(|e| e.1).collect();
    assert_eq!(got, [67, 71, 74, 67, 67], "a fifth up, then the start of the page again");
}

#[test]
fn an_empty_page_leaves_the_keys_to_the_sound_and_rubbing_it_out_stops_it() {
    let mut r = Rig::new(48_000.0, 120.0);
    r.arm(Phrase { kind: SeqKind::Line, ..Phrase::default() });
    r.down(62);
    r.run(100, 10);
    r.up(62);
    assert_eq!(r.heard, [(0, 62, 127), (100, 62, 0)]);
    r.heard.clear();
    r.seq(SeqCmd::Phrase(line(2, true)));
    r.seq(SeqCmd::Start(60));
    r.run(STEP, 64);
    assert_eq!(Rig::left_on(&r.heard), [60], "playing a level stretch");
    r.seq(SeqCmd::Phrase(Phrase { kind: SeqKind::Line, ..Phrase::default() }));
    assert_eq!(Rig::left_on(&r.heard), [] as [u8; 0]);
    assert!(!r.m.sequencer().playing());
}

#[test]
fn redrawing_under_the_playhead_moves_the_note_at_the_next_column() {
    let mut r = Rig::new(48_000.0, 120.0);
    r.arm(line(2, true));
    r.seq(SeqCmd::Start(60));
    r.run(STEP / 4, 1);
    let mut p = line(2, true);
    p.line.columns[1] = 1 << 24;
    r.seq(SeqCmd::Phrase(p));
    r.run(STEP / 2, 1);
    assert_eq!(r.ons(), [(0, 60), (STEP / 2, 72)]);
}

#[test]
fn turning_them_off_leaves_nothing_sounding() {
    for p in [pairs(PairMode::Join, true), line(2, true), Phrase { kind: SeqKind::Bounce, ..Phrase::default() }] {
        for away in [SeqCmd::Arm(false), SeqCmd::Stop, SeqCmd::Phrase(Phrase::default()), SeqCmd::ClockStop] {
            let mut r = Rig::new(48_000.0, 120.0);
            r.arm(p);
            let keys = if p.kind == SeqKind::Bounce { vec![60, 64, 67, 71] } else { vec![60] };
            for k in &keys {
                r.down(*k);
            }
            for _ in 0..400 {
                r.run(64, 64);
                if Rig::left_on(&r.heard).len() == keys.len().min(1) {
                    break;
                }
            }
            assert!(!Rig::left_on(&r.heard).is_empty(), "{:?} sounds", p.kind);
            let clock = SeqCmd::Tempo { bpm: 120.0, follows_tape: false, midi_clock: true, metronome: 0.0 };
            if away == SeqCmd::ClockStop {
                r.seq(clock);
            }
            r.seq(away);
            for k in &keys {
                r.up(*k);
            }
            r.run(64, 64);
            assert_eq!(Rig::left_on(&r.heard), [] as [u8; 0], "{:?} after {away:?}", p.kind);
        }
    }
}
