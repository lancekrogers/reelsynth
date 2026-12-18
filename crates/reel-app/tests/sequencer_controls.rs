//! The sequencers' encoders, rows and presses: the note loop and step grid in the guide's
//! layout with their SHIFT rows, the pattern after each edit, and everything kept in settings.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::Source;
use reel_app::panel::sequencer::drawing::{Drawing, POINTS};
use reel_app::panel::sequencer::{choose, encoders, from_text, grid_tap, phrase, to_text};
use reel_app::panel::{Action, Control, Model};
use reel_audio::MidiEvent;
use reel_core::Command;
use reel_core::seq::{
    Arp, ArpOrder, ArpTrigger, Direction, Gaps, LINE_LOW, Latch, Line, PairMode, Pairs, Phrase, REST, SeqCmd, SeqKind,
    Tumble,
};

fn turn(m: &mut Model, encoder: usize, steps: i32) {
    m.act(Action::Turn { encoder, steps });
}

/// A turn on the SHIFT row.
fn shifted(m: &mut Model, encoder: usize, steps: i32) {
    m.act(Action::Press(Control::Shift));
    turn(m, encoder, steps);
    m.act(Action::Release(Control::Shift));
}

fn names(m: &Model, shift: bool) -> Vec<String> {
    encoders(m, shift).unwrap().iter().map(|e| if e.dead { "-".into() } else { e.name.clone() }).collect()
}

/// First note of each step, or `-`.
fn row(m: &Model) -> String {
    phrase(m).steps.iter().map(|s| if s[0] == REST { '-' } else { 'x' }).collect()
}

#[test]
fn every_sequencer_lays_its_encoders_out_as_the_guide_does() {
    let tmp = TempDir::new("seq-layout");
    let mut p = open(&tmp, &FakeHost::with(lists()));
    let m = &mut p.model;
    let rows: [(SeqKind, [&str; 4], [&str; 4]); 7] = [
        (SeqKind::NoteLoop, ["note value", "swing", "trigger", "hold"], ["-", "-", "rotate", "direction"]),
        (SeqKind::Steps, ["cursor", "swing", "length", "hold"], ["erase", "move notes", "section", "play mode"]),
        (SeqKind::Arp, ["note value", "trigger", "pattern", "hold"], ["length", "octaves", "gaps", "swing"]),
        (SeqKind::Latch, ["split", "voices", "transpose", "hold"], ["split", "voices", "transpose", "hold"]),
        (SeqKind::Pairs, ["cursor", "swing", "length", "hold"], ["erase", "-", "-", "play mode"]),
        (SeqKind::Line, ["draw x", "draw y", "move x", "move y"], ["erase", "divider", "grid", "hold"]),
        (SeqKind::Bounce, ["rotation", "heaviness", "shape", "bounciness"], ["by hand", "-", "-", "-"]),
    ];
    for (kind, plain, shift) in rows {
        choose(m, kind);
        assert_eq!(names(m, false), plain, "{kind:?}");
        assert_eq!(names(m, true), shift, "{kind:?} with SHIFT");
    }
}

#[test]
fn the_step_grid_shift_row_erases_moves_and_chooses_what_plays() {
    let tmp = TempDir::new("seq-grid-shift");
    let mut p = open(&tmp, &FakeHost::with(lists()));
    let m = &mut p.model;
    choose(m, SeqKind::Steps);
    for i in [0, 2, 3, 7, 9] {
        grid_tap(m, i);
    }
    turn(m, 2, -8);
    assert_eq!(phrase(m).length, 8);
    assert_eq!(row(m), "x-xx---x-x------");
    shifted(m, 1, 1);
    assert_eq!(row(m), "xx-xx----x------", "every note in the eight played steps comes one step later, step 8 to 1");
    shifted(m, 1, -2);
    assert_eq!(row(m), "-xx---xx-x------", "and two earlier; step 10, outside the section, stays");
    turn(m, 0, -16);
    turn(m, 0, 1);
    assert_eq!(m.seq.cursor, 1, "the cursor stays inside the section");
    shifted(m, 0, 2);
    assert_eq!(row(m), "------xx-x------", "erasing empties the step under the cursor and moves on");
    assert_eq!(m.seq.cursor, 3);
    shifted(m, 2, 4);
    assert_eq!((phrase(m).start, phrase(m).length), (4, 8), "steps 5 to 12 play");
    assert!((4..12).contains(&m.seq.cursor), "the cursor follows the section: {}", m.seq.cursor);
    shifted(m, 3, 1);
    assert_eq!(phrase(m).direction, Direction::Reverse);
    assert!(m.status.contains("play mode reverse"), "{}", m.status);
    grid_tap(m, 14);
    assert_eq!(phrase(m).length, 11, "a step set past the section lengthens it to reach there");
}

#[test]
fn the_note_loop_steps_by_hand_and_keeps_its_rotate_and_direction_on_shift() {
    let tmp = TempDir::new("seq-loop-hand");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    choose(m, SeqKind::NoteLoop);
    turn(m, 0, 1);
    assert_eq!(phrase(m).value, 4, "a detent finer than a sixteenth");
    m.act(Action::Press(Control::Encoder(0)));
    assert!(phrase(m).manual && m.status.starts_with("By hand"), "{}", m.status);
    assert!(host.0.borrow().sent.iter().any(|c| matches!(c, Command::Seq(SeqCmd::Phrase(p)) if p.manual)));
    m.act(Action::Press(Control::Encoder(0)));
    assert!(!phrase(m).manual);
    shifted(m, 2, 3);
    shifted(m, 3, 1);
    let p = phrase(m);
    assert_eq!((p.rotate, p.direction), (3, Direction::Reverse));
    shifted(m, 0, 5);
    assert_eq!(phrase(m).value, 4, "nothing on SHIFT and the blue encoder");
}

#[test]
fn a_key_after_a_tapped_shift_and_a_turn_plays_and_never_wipes_the_loop() {
    let tmp = TempDir::new("seq-shift-turn-key");
    let mut p = open(&tmp, &FakeHost::with(lists()));
    let m = &mut p.model;
    let key = |m: &mut Model, key: i32| {
        m.act(Action::KeyDown { key, source: reel_app::panel::Source::Mouse, position: None });
        m.act(Action::KeyUp { source: reel_app::panel::Source::Mouse });
    };
    choose(m, SeqKind::NoteLoop);
    press(m, Control::Shift);
    for k in [0, 4, 7] {
        key(m, k);
    }
    press(m, Control::Shift);
    assert_eq!(phrase(m).count, 3);
    press(m, Control::Shift);
    for _ in 0..3 {
        turn(m, 2, 1);
    }
    assert_eq!((phrase(m).rotate, phrase(m).trigger), (3, 0), "every detent of the drag is the SHIFT row's");
    key(m, 5);
    assert!(!m.seq.entering && !m.shift_latched, "the key plays the loop");
    assert_eq!(phrase(m).count, 3, "and the loop is whole");
    press(m, Control::Shift);
    key(m, 5);
    assert_eq!(phrase(m).count, 1, "a tap on SHIFT straight before a key still enters a new loop");
}

#[test]
fn a_press_on_the_orange_encoder_clears_the_latch_only_there() {
    let tmp = TempDir::new("seq-latch-clear");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    choose(m, SeqKind::Arp);
    m.act(Action::Press(Control::Encoder(3)));
    assert!(!host.0.borrow().sent.contains(&Command::Seq(SeqCmd::Clear)));
    choose(m, SeqKind::Latch);
    m.act(Action::Press(Control::Encoder(3)));
    assert!(host.0.borrow().sent.contains(&Command::Seq(SeqCmd::Clear)));
    press(m, Control::Shift);
    m.act(Action::KeyDown { key: 0, source: reel_app::panel::Source::Mouse, position: None });
    assert!(!m.seq.entering, "SHIFT and a key do not enter notes into a latch");
}

#[test]
fn every_setting_comes_back_from_saved_text_and_older_text_still_loads() {
    let mut p = Phrase { kind: SeqKind::Arp, count: 2, value: 5, manual: true, start: 9, ..Phrase::default() };
    p.notes[..2].copy_from_slice(&[60, 67]);
    (p.swing, p.hold, p.kept, p.feel_of) = (0.25, true, (0.5, true), SeqKind::Steps);
    p.arp = Arp {
        value: 2,
        trigger: ArpTrigger::KeySteps,
        order: ArpOrder::Chord,
        hold: true,
        gate: 64,
        octaves: 3,
        gaps: Gaps::Skip(4),
        swing: 0.75,
    };
    p.latch = Latch { split: 48, mono: true, transpose: -7, hold: false };
    p.pairs.loops[3].steps[31] = [60, 64, 67, 71];
    p.pairs.loops[13].length = 32;
    (p.pairs.swing, p.pairs.hold, p.pairs.mode) = (0.5, true, PairMode::FillIn);
    p.line = Line { speed: 6, grid: true, hold: true, ..Line::default() };
    p.tumble = Tumble { speed: -24, weight: 5, shape: 5, bounce: 100, by_hand: true };
    assert_eq!(from_text(&to_text(&p)), Some(p));
    for kind in SeqKind::ALL {
        let q = p.with_kind(kind);
        assert_eq!(from_text(&to_text(&q)), Some(q), "{kind:?}");
    }
    let old = "steps 60.62 60,-,-,-,-,-,-,-,-,-,-,-,-,-,-,- 12 0.300/0.100 2 0 2 1/0";
    let q = from_text(old).expect("text from before the arpeggiator loads");
    assert_eq!((q.kind, q.length, q.swing, q.kept, q.hold), (SeqKind::Steps, 12, 0.3, (0.1, false), true));
    assert_eq!((q.feel_of, q.arp, q.latch), (SeqKind::Steps, Arp::default(), Latch::default()));
    let good = to_text(&p);
    for bad in ["1,2,3", "loop,1,0,0;1,9,0,0,3,1,0,0.0;0,0,0,0", "loop,1,0,0;1,0,0,0,3,1,0,NaN;0,0,0,0"] {
        let text = format!("{} {bad}", good.rsplit_once(' ').unwrap().0);
        assert_eq!(from_text(&text), None, "{bad:?}");
    }
    let older = to_text(&p).rsplitn(4, ';').last().unwrap().to_string();
    let q = from_text(&older).expect("text from before the last three kinds loads");
    assert_eq!((q.arp, q.latch), (p.arp, p.latch));
    assert_eq!((q.pairs, q.line, q.tumble), Default::default());
    for (was, now) in
        [(";0.500,1,2,", ";0.500,1,9,"), (";6,1,1;", ";6,1;"), (";-24,5,", ";-24,x,"), ("60.64.67.71", "60.64.200")]
    {
        let text = to_text(&p);
        assert!(text.contains(was), "{was} in {text}");
        assert_eq!(from_text(&text.replace(was, now)), None, "{now}");
    }
}

#[test]
fn the_loop_and_grid_keep_their_own_feel_through_other_kinds() {
    let p = Phrase { swing: 0.5, hold: true, ..Phrase::default() };
    let grid = p.with_kind(SeqKind::Arp).with_kind(SeqKind::Steps);
    assert_eq!((grid.swing, grid.hold), (0.0, false), "the grid's own, though the arpeggiator came between");
    let back = grid.with_kind(SeqKind::Latch).with_kind(SeqKind::NoteLoop);
    assert_eq!((back.swing, back.hold), (0.5, true));
}

fn key(m: &mut Model, key: i32) {
    m.act(Action::KeyDown { key, source: Source::Mouse, position: None });
    m.act(Action::KeyUp { source: Source::Mouse });
}

fn sent(host: &FakeHost) -> Vec<Command> {
    std::mem::take(&mut host.0.borrow_mut().sent)
}

#[test]
fn the_paired_loops_are_changed_one_key_at_a_time() {
    let tmp = TempDir::new("seq-pairs-edit");
    let host = FakeHost::with(lists());
    {
        let mut p = open(&tmp, &host);
        let m = &mut p.model;
        choose(m, SeqKind::Pairs);
        let start = Pairs::starting(false);
        assert_eq!(phrase(m).pairs, start, "every key has a loop from the first launch");
        key(m, 2);
        assert_eq!(m.seq.loop_key, 62);
        turn(m, 2, 3);
        assert_eq!((phrase(m).pairs.loops[1].length, phrase(m).pairs.loops[0].length), (19, 16), "only D4's loop");
        turn(m, 0, 18);
        assert_eq!(m.seq.loop_cursor, 18);
        turn(m, 0, 9);
        assert_eq!(m.seq.loop_cursor, 18, "the cursor stops at the loop's end");
        m.act(Action::Press(Control::Shift));
        key(m, 6);
        assert_eq!(m.seq.loop_cursor, 0, "a note goes in and the cursor moves on, round to the start");
        key(m, 12);
        press(m, Control::OctaveUp);
        press(m, Control::OctaveDown);
        m.act(Action::Release(Control::Shift));
        assert!(!m.seq.entering && m.octave == 0);
        let l = phrase(m).pairs.loops[1];
        assert_eq!(l.steps[18][0], 66, "black keys go in too");
        assert_eq!(l.steps[0][..2], [start.loops[1].steps[0][0], 72], "a second note on step 1");
        assert_eq!(m.seq.loop_key, 62, "entering notes does not change which loop is shown");
        turn(m, 0, -19);
        shifted(m, 0, 4);
        assert!(phrase(m).pairs.loops[1].steps[..4].iter().all(|s| *s == [REST; 4]), "erased from the cursor on");
        assert_eq!(m.seq.loop_cursor, 4);
        shifted(m, 3, 1);
        assert_eq!(phrase(m).pairs.mode, PairMode::Replace);
        turn(m, 1, 5);
        turn(m, 3, 1);
        assert!(phrase(m).pairs.hold && phrase(m).pairs.swing > 0.1);
        assert!(!phrase(m).hold && phrase(m).swing == 0.0, "the note loop keeps its own hold and swing");
        press(m, Control::Mode(reel_app::panel::Mode::Drum));
        choose(m, SeqKind::Pairs);
        assert_eq!(phrase(m).pairs, Pairs::starting(true), "drum mode has its own loops");
        m.save_now();
    }
    let p = open(&tmp, &host);
    let back = p.model.seq.phrases[0].pairs;
    assert_eq!((back.loops[1].length, back.loops[1].steps[18][0], back.mode), (19, 66, PairMode::Replace));
    assert_eq!(p.model.seq.phrases[1].pairs, Pairs::starting(true));
}

#[test]
fn an_older_settings_file_starts_drum_mode_with_drum_loops() {
    let tmp = TempDir::new("seq-old-drum");
    let host = FakeHost::with(lists());
    {
        let mut p = open(&tmp, &host);
        let old = "loop 60.62 -,-,-,-,-,-,-,-,-,-,-,-,-,-,-,- 16 0.300 0 0 0 1";
        p.model.settings.set("seq.drum", Some(old));
        reel_app::panel::sequencer::restore(&mut p.model);
        assert_eq!(p.model.seq.phrases[1].count, 2);
        assert_eq!(p.model.seq.phrases[1].pairs, Pairs::starting(true));
    }
}

/// The heights that sound in column `x`, as notes.
fn sounds(d: &Drawing, x: usize) -> Vec<u8> {
    (0..25).filter(|r| d.columns()[x] >> r & 1 == 1).map(|r| LINE_LOW + r).collect()
}

#[test]
fn a_drawn_line_sounds_at_the_height_it_runs_at_and_jumps_where_it_goes_up() {
    let mut d = Drawing::default();
    assert_eq!((d.x, LINE_LOW + d.y), (0, 60), "the cursor starts on C4");
    d.draw(4, 0);
    d.draw(0, 7);
    d.draw(2, 0);
    for x in 0..4 {
        assert_eq!(sounds(&d, x), [60], "column {x}");
    }
    for x in 4..=6 {
        assert_eq!(sounds(&d, x), [67], "column {x}: the climb from C4 is a jump");
    }
    assert_eq!(sounds(&d, 7), [0; 0]);
    d.go(2, 3);
    d.draw(0, -3);
    assert_eq!(sounds(&d, 7), [0; 0], "moving draws nothing");
    assert_eq!(sounds(&d, 8), [67], "a stroke straight down sounds where it ends");
    d.go(-8, -7);
    d.draw(3, 0);
    d.go(-3, 12);
    d.draw(3, 0);
    assert_eq!(sounds(&d, 1), [60, 72], "two strokes over each other sound together");
    d.go(-99, -99);
    assert_eq!((d.x, d.y), (0, 0));
    d.draw(-5, 0);
    assert_eq!(d.points.len(), Drawing::from_text(&d.to_text()).unwrap().points.len(), "the edge stops the line");
}

#[test]
fn tracing_back_takes_the_line_away_in_the_order_it_was_drawn() {
    let mut d = Drawing::default();
    d.draw(4, 0);
    d.draw(0, 3);
    let whole = d.clone();
    d.go(5, 2);
    d.draw(2, 0);
    let text = d.to_text();
    assert_eq!(Drawing::from_text(&text), Some(d.clone()), "{text}");
    assert!(d.trace_back(2));
    assert_eq!((d.points.clone(), d.x, d.y), (whole.points.clone(), 9, 17), "the second stroke is gone, to its start");
    d.trace_back(3);
    assert_eq!((d.x, d.y), (4, 12), "back down to where the line turned up");
    d.trace_back(99);
    assert!(d.points.is_empty() && (d.x, d.y) == (0, 12));
    assert!(!d.trace_back(1), "nothing is left");
    for bad in ["", "64.0", "0.25", "0.0 1.1x3", "0.0 1.1r", "0.0 1.1r900", "0.0 1", "a.b"] {
        assert_eq!(Drawing::from_text(bad), None, "{bad:?}");
    }
    let mut full = Drawing::default();
    let mut right = true;
    while full.draw(if right { 63 } else { -63 }, 0) {
        right = !right;
        assert!(full.points.len() <= POINTS);
    }
    assert!(full.points.len() > POINTS - 3, "{}", full.points.len());
    assert_eq!(Drawing::from_text(&full.to_text()).unwrap().points.len(), full.points.len());
}

#[test]
fn the_drawing_screen_draws_moves_erases_wipes_and_starts() {
    let tmp = TempDir::new("seq-line-edit");
    let host = FakeHost::with(lists());
    let start = |c: &[Command]| c.contains(&Command::Seq(SeqCmd::Start(60)));
    {
        let mut p = open(&tmp, &host);
        let m = &mut p.model;
        choose(m, SeqKind::Line);
        turn(m, 0, 6);
        turn(m, 1, 4);
        turn(m, 2, 3);
        turn(m, 3, -2);
        turn(m, 0, 1);
        let rows = |m: &Model, x: usize| phrase(m).line.columns[x];
        assert_eq!((rows(m, 0), rows(m, 6), rows(m, 7), rows(m, 9)), (1 << 12, 1 << 16, 0, 1 << 14));
        sent(&host);
        m.act(Action::Press(Control::Shift));
        m.act(Action::KeyDown { key: 7, source: Source::Mouse, position: None });
        m.act(Action::KeyUp { source: Source::Mouse });
        m.act(Action::Release(Control::Shift));
        assert!(!m.shift_latched, "SHIFT was used");
        assert_eq!(m.seq.drawings[0].y, 19, "SHIFT and G4 put the cursor at G4");
        assert!(!sent(&host).iter().any(|c| matches!(c, Command::NoteOn { .. })), "without a sound");
        m.act(Action::Press(Control::Shift));
        host.midi_in(MidiEvent::NoteOn { channel: 0, note: 60, velocity: 100 });
        m.act(Action::Tick(m.now + 0.1));
        host.midi_in(MidiEvent::NoteOff { channel: 0, note: 60 });
        m.act(Action::Tick(m.now + 0.1));
        assert_eq!(m.seq.drawings[0].y, 19, "a MIDI key has sounded already: it only plays");
        m.act(Action::Release(Control::Shift));
        if m.shift_latched {
            press(m, Control::Shift);
        }
        shifted(m, 0, 3);
        assert_eq!(m.seq.drawings[0].points.len(), 13, "to the right it erases nothing");
        shifted(m, 0, -1);
        assert_eq!(rows(m, 9), 0, "to the left it takes back the last stroke");
        shifted(m, 1, 2);
        shifted(m, 2, 1);
        let l = phrase(m).line;
        assert_eq!((l.speed, l.grid, l.hold), (4, true, false));
        assert!(!start(&sent(&host)));
        shifted(m, 3, 1);
        assert!(start(&sent(&host)), "orange to the right starts it");
        shifted(m, 3, -1);
        assert!(sent(&host).contains(&Command::Seq(SeqCmd::Stop)), "and to the left stops it");
        press(m, Control::Encoder(0));
        assert!(!phrase(m).has_notes() && m.status.contains("wiped"), "{}", m.status);
        press(m, Control::Encoder(0));
        assert!(phrase(m).has_notes(), "a second press brings it back: {}", m.status);
        press(m, Control::Encoder(0));
        shifted(m, 3, 1);
        assert!(!start(&sent(&host)), "an empty page has nothing to start");
        turn(m, 0, 2);
        assert!(start(&sent(&host)), "with hold on, the first stroke starts it");
        m.save_now();
    }
    let p = open(&tmp, &host);
    assert_eq!(p.model.seq.drawings[0].points.len(), 3);
    assert!(p.model.seq.phrases[0].line.columns[..].iter().any(|c| *c != 0), "the line comes back after a restart");
}

#[test]
fn the_container_turns_by_the_tempo_or_by_hand() {
    let tmp = TempDir::new("seq-bounce-edit");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    choose(m, SeqKind::Bounce);
    turn(m, 0, -20);
    turn(m, 1, 40);
    turn(m, 2, -1);
    turn(m, 3, -40);
    assert_eq!(phrase(m).tumble, Tumble { speed: -12, weight: 100, shape: 1, bounce: 0, by_hand: false });
    assert_eq!(encoders(m, false).unwrap()[0].value, "left 0.75");
    sent(&host);
    shifted(m, 0, 1);
    assert!(phrase(m).tumble.by_hand, "SHIFT and blue");
    turn(m, 0, 3);
    assert!(sent(&host).contains(&Command::Seq(SeqCmd::Spin(3))));
    assert_eq!(phrase(m).tumble.speed, -12, "the speed is kept for later");
    press(m, Control::Encoder(0));
    assert!(!phrase(m).tumble.by_hand, "a press changes it too");
    shifted(m, 0, 1);
    shifted(m, 0, -1);
    assert!(!phrase(m).tumble.by_hand);
}
