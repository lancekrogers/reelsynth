//! The encoders and lines of the paired loops, the drawn line and the bouncing notes.

use super::controls::{Row, at, dead, e, moved, on_off, share, swing};
use super::drawing::POINTS;
use super::{Model, SeqState, drawing, edit, phrase, selected_loop, slot};
use crate::panel::Hue;
use crate::panel::model::note_name;
use reel_core::Command;
use reel_core::seq::{
    CHORD, COLUMNS, DIVIDERS, FASTEST, LINE_LOW, LOOP_STEPS, PairMode, Phrase, REST, ROOT, ROWS, SHAPES, SeqCmd,
    SeqKind,
};

pub(super) fn pairs(p: &Phrase, s: &SeqState) -> (Row, Row) {
    let l = &p.pairs.loops[selected_loop(s)];
    let here = format!("step {}", s.loop_cursor + 1);
    let cursor = e(
        0,
        "cursor",
        here.clone(),
        share(s.loop_cursor, LOOP_STEPS),
        "the step SHIFT and a key put a note on, in the loop of the last white key pressed",
    );
    let length = e(
        2,
        "length",
        format!("{} steps", l.length),
        share(l.length.max(1) as usize - 1, LOOP_STEPS),
        "how many steps this key's loop plays",
    );
    let hold = on_off(3, "hold", p.pairs.hold, "on: loops play on; a key adds its loop or takes it away");
    let erase = e(0, "erase", here, share(s.loop_cursor, LOOP_STEPS), "turn to empty steps, starting at the cursor");
    let mode = e(
        3,
        "play mode",
        p.pairs.mode.name().into(),
        share(at(&PairMode::ALL, p.pairs.mode), 3),
        "a second key: joins in, waits for the first to be let go, or plays a fill while held",
    );
    ([cursor, swing(1, p.pairs.swing), length, hold], [erase, dead(1), dead(2), mode])
}

pub(super) fn turn_pairs(m: &mut Model, i: usize, steps: i32, shift: bool) {
    let (l, c) = (selected_loop(&m.seq), m.seq.loop_cursor);
    let n = phrase(m).pairs.loops[l].length.max(1) as i32;
    let nudged = |c: usize, by: i32| (c as i32 + by).clamp(0, n - 1) as usize;
    match (i, shift) {
        (0, false) => m.seq.loop_cursor = nudged(c, steps),
        (0, true) => {
            for _ in 0..steps.unsigned_abs().min(LOOP_STEPS as u32) {
                let c = m.seq.loop_cursor;
                edit(m, |p| p.pairs.loops[l].steps[c] = [REST; CHORD]);
                m.seq.loop_cursor = nudged(c, steps.signum());
            }
        }
        (1, false) => edit(m, |p| p.pairs.swing = (p.pairs.swing + steps as f32 * 0.04).clamp(0.0, 1.0)),
        (2, false) => {
            let to = (n + steps).clamp(1, LOOP_STEPS as i32);
            edit(m, |p| p.pairs.loops[l].length = to as u8);
            m.seq.loop_cursor = c.min(to as usize - 1);
        }
        (3, false) => edit(m, |p| p.pairs.hold = steps > 0),
        (3, true) => edit(m, |p| p.pairs.mode = moved(&PairMode::ALL, p.pairs.mode, steps.signum())),
        _ => {}
    }
}

pub(super) fn line(p: &Phrase, s: &drawing::Drawing) -> (Row, Row) {
    let l = &p.line;
    let across = (s.x + 1).to_string();
    let height = note_name((LINE_LOW + s.y) as i32);
    let (x, y) = (share(s.x as usize, COLUMNS), share(s.y as usize, ROWS));
    let plain = [
        e(
            0,
            "draw x",
            across.clone(),
            x,
            "draws along the page, which plays from left to right; press it to wipe the page",
        ),
        e(1, "draw y", height.clone(), y, "draws up and down: the height is the pitch"),
        e(2, "move x", across, x, "moves the cursor along without drawing"),
        e(3, "move y", height, y, "moves the cursor up and down without drawing"),
    ];
    let shifted = [
        e(0, "erase", "turn left".into(), 1.0, "turn left to go back along the line, taking it away"),
        e(
            1,
            "divider",
            DIVIDERS[l.speed as usize % DIVIDERS.len()].0.into(),
            share(l.speed as usize, DIVIDERS.len()),
            "how fast the page plays: at x1 it lasts two bars",
        ),
        on_off(2, "grid", l.grid, "marks the beats and the Cs on the page"),
        on_off(3, "hold", l.hold, "turn right to start it and left to stop it"),
    ];
    (plain, shifted)
}

/// Puts what is drawn now into the phrase; with hold on, the first stroke starts it.
pub(super) fn redraw(m: &mut Model) {
    let i = slot(m);
    let was = m.seq.phrases[i].has_notes();
    let columns = m.seq.drawings[i].columns();
    edit(m, |p| p.line.columns = columns);
    if m.seq.phrases[i].line.hold && !was {
        m.send(Command::Seq(SeqCmd::Start(ROOT)));
    }
}

pub(super) fn turn_line(m: &mut Model, i: usize, steps: i32, shift: bool) {
    let d = slot(m);
    match (i, shift) {
        (0 | 1, false) => {
            let (dx, dy) = if i == 0 { (steps, 0) } else { (0, steps) };
            if !m.seq.drawings[d].draw(dx, dy) {
                m.status = format!("The page holds {POINTS} points: take some back with SHIFT and blue");
            }
            redraw(m);
        }
        (2, false) => m.seq.drawings[d].go(steps, 0),
        (3, false) => m.seq.drawings[d].go(0, steps),
        (0, true) if steps < 0 => {
            m.seq.drawings[d].trace_back(steps.unsigned_abs());
            redraw(m);
        }
        (1, true) => {
            edit(m, |p| p.line.speed = (p.line.speed as i32 + steps).clamp(0, DIVIDERS.len() as i32 - 1) as u8)
        }
        (2, true) => edit(m, |p| p.line.grid = steps > 0),
        (3, true) => {
            let (was, on) = (phrase(m).line.hold, steps > 0);
            edit(m, |p| p.line.hold = on);
            if on && !was && phrase(m).has_notes() {
                m.send(Command::Seq(SeqCmd::Start(ROOT)));
            } else if !on {
                m.send(Command::Seq(SeqCmd::Stop));
            }
        }
        _ => {}
    }
}

pub(super) fn bounce(p: &Phrase) -> (Row, Row) {
    let t = &p.tumble;
    let turns = t.speed.unsigned_abs() as f32 / 16.0;
    let value = match t.speed {
        _ if t.by_hand => "by hand".into(),
        0 => "still".into(),
        1.. => format!("right {turns:.2}"),
        _ => format!("left {turns:.2}"),
    };
    let fast = FASTEST as f32;
    let rotation = e(
        0,
        "rotation",
        value,
        (t.speed as f32 + fast) / (2.0 * fast),
        "which way the container turns, and how many turns a bar",
    );
    let weight = e(1, "heaviness", t.weight.to_string(), t.weight as f32 / 100.0, "how fast the notes fall");
    let shape = e(
        2,
        "shape",
        SHAPES[t.shape as usize % SHAPES.len()].0.into(),
        share(t.shape as usize, SHAPES.len()),
        "the container's sides; the last two are open and let the notes out",
    );
    let spring =
        e(3, "bounciness", t.bounce.to_string(), t.bounce as f32 / 100.0, "how much speed a hit leaves a note");
    let hand = on_off(0, "by hand", t.by_hand, "on: the blue encoder turns the container itself");
    ([rotation, weight, shape, spring], [hand, dead(1), dead(2), dead(3)])
}

pub(super) fn turn_bounce(m: &mut Model, i: usize, steps: i32, shift: bool) {
    let part = |v: u8| (v as i32 + steps * 5).clamp(0, 100) as u8;
    match (i, shift) {
        (0, true) => edit(m, |p| p.tumble.by_hand = steps > 0),
        (0, false) if phrase(m).tumble.by_hand => {
            m.send(Command::Seq(SeqCmd::Spin(steps.clamp(-24, 24) as i8)));
        }
        (0, false) => {
            edit(m, |p| p.tumble.speed = (p.tumble.speed as i32 + steps).clamp(-(FASTEST as i32), FASTEST as i32) as i8)
        }
        (1, false) => edit(m, |p| p.tumble.weight = part(p.tumble.weight)),
        (2, false) => {
            edit(m, |p| p.tumble.shape = (p.tumble.shape as i32 + steps).clamp(0, SHAPES.len() as i32 - 1) as u8)
        }
        (3, false) => edit(m, |p| p.tumble.bounce = part(p.tumble.bounce)),
        _ => {}
    }
}

/// A press on the blue encoder: wipes the page or brings it back, or turns the container by
/// hand. True when it did something.
pub(super) fn tap_blue(m: &mut Model) -> bool {
    match phrase(m).kind {
        SeqKind::Line => {
            let d = slot(m);
            let back = m.seq.drawings[d].can_bring_back();
            if !back && m.seq.drawings[d].points.is_empty() {
                m.status = format!("The page is empty: turn blue and {} to draw", Hue::Green.name());
                return true;
            }
            m.seq.drawings[d].wipe();
            redraw(m);
            m.status = if back {
                "The line is back".into()
            } else {
                "Page wiped: press the blue encoder again to bring it back".into()
            };
            true
        }
        SeqKind::Bounce => {
            edit(m, |p| p.tumble.by_hand = !p.tumble.by_hand);
            m.status = if phrase(m).tumble.by_hand {
                "By hand: turn the blue encoder to turn the container".into()
            } else {
                "The container turns with the tempo again".into()
            };
            true
        }
        _ => false,
    }
}

/// With SHIFT, a key sets the height of the drawing cursor and does not sound. True when taken.
pub(super) fn height_key(m: &mut Model, note: u8) -> bool {
    if phrase(m).kind != SeqKind::Line || !m.seq.screen || !m.shift() {
        return false;
    }
    m.mark_shift_used();
    let d = slot(m);
    let name = |n: u8| note_name(n as i32);
    m.status = if m.seq.drawings[d].to_note(note) {
        format!("Cursor at {}", name(note))
    } else {
        format!("The page runs from {} to {}", name(LINE_LOW), name(LINE_LOW + ROWS as u8 - 1))
    };
    true
}

/// What to do next, for the coach line and the status.
pub(super) fn line_for(s: &SeqState, p: &Phrase, d: &drawing::Drawing, shift: bool) -> String {
    let playing = s.shared.as_ref().is_some_and(|s| s.playing.load(std::sync::atomic::Ordering::Relaxed));
    let keys = s.shared.as_ref().map_or_else(Vec::new, |s| s.keys());
    match p.kind {
        SeqKind::Pairs if s.entering => {
            format!("Notes go into the {} loop; OCT + moves on, OCT - empties", note_name(s.loop_key as i32))
        }
        SeqKind::Pairs if shift => "SHIFT on: play keys to set steps, or turn to erase or for the play mode".into(),
        SeqKind::Pairs if !playing => {
            "Hold a white key to play its loop, and a second one with it; SHIFT and keys change it".into()
        }
        SeqKind::Pairs => {
            let names: Vec<String> = keys.iter().take(2).map(|k| note_name(*k as i32)).collect();
            let more = match (p.pairs.mode, p.pairs.hold) {
                (PairMode::Join, true) => "a key adds its loop or takes it away",
                (PairMode::Join, false) if keys.len() > 1 => {
                    "a third key takes the newer one's place; hold keeps them on"
                }
                (PairMode::Join, false) => "another white key joins in; hold keeps them on",
                (PairMode::Replace, true) => "the next key's loop takes its place",
                (PairMode::Replace, false) => "the next key takes over when this one is let go",
                (PairMode::FillIn, _) => "hold another key for a fill",
            };
            format!("Playing {}: {more}", names.join(" and "))
        }
        SeqKind::Line if shift => {
            "SHIFT on: turn blue left to erase, orange right to play; a key sets the height".into()
        }
        SeqKind::Line if d.can_bring_back() => "Page wiped: press the blue encoder to bring the line back".into(),
        SeqKind::Line if d.points.is_empty() => {
            "Turn the blue encoder to draw along and the second one for the pitch".into()
        }
        SeqKind::Line if playing => "Playing the line: draw on, or press another key to move it; SEQ stops".into(),
        SeqKind::Line => "Hold a key to play the line; SHIFT then orange keeps it going, SHIFT then blue erases".into(),
        _ if shift && p.tumble.by_hand => {
            "By hand: tap SHIFT, then turn blue; here blue to the left gives it back to the tempo".into()
        }
        _ if shift => "SHIFT on: blue to the right turns it by hand; tap SHIFT to go back".into(),
        _ if keys.is_empty() => "Press keys to drop notes in: each plays when it hits a side".into(),
        _ => {
            let n = keys.len();
            let notes = if n == 1 { "note" } else { "notes" };
            let more = if p.tumble.by_hand { "turn blue to turn the container" } else { "press keys for more" };
            format!("{n} {notes} bouncing: {more}; shape to the end lets them out")
        }
    }
}
