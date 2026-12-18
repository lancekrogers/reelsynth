//! The encoders of each sequencer's screen: what they are called, show and change, with the
//! SHIFT row shown small under each, and what a press on an encoder does.

use super::{Model, SeqState, capital, edit, kind_name, phrase, rows, slot};
use crate::panel::model::note_name;
use crate::panel::screens::Encoder;
use crate::panel::types::Hue;
use reel_core::Command;
use reel_core::seq::{
    ArpOrder, ArpTrigger, CHORD, Direction, Gaps, MAX_GATE, NOTE_VALUES, Phrase, REST, STEPS, SeqCmd, SeqKind, TRIGGERS,
};

const STATES: [&str; 2] = ["off", "on"];
/// Semitones the latched notes move up or down.
const TRANSPOSE: i32 = 24;
/// Letters of the other row's name and value that fit under an encoder on the narrowest panel.
const OTHER_ROOM: usize = 14;

fn trigger_name(t: u8) -> String {
    match TRIGGERS[t as usize % TRIGGERS.len()] {
        (1, 1) => "every step".into(),
        (k, n) => format!("{k} in {n}"),
    }
}

/// The orders a kind can play its notes in.
pub(super) fn directions(kind: SeqKind) -> [Direction; 3] {
    match kind {
        SeqKind::Steps => [Direction::Forward, Direction::Reverse, Direction::Cycle],
        _ => [Direction::Forward, Direction::Reverse, Direction::Random],
    }
}

pub(super) fn at<T: PartialEq>(all: &[T], x: T) -> usize {
    all.iter().position(|y| *y == x).unwrap_or(0)
}

pub(super) fn share(i: usize, n: usize) -> f32 {
    i as f32 / (n.max(2) - 1) as f32
}

pub(super) fn moved<T: Copy + PartialEq>(all: &[T], x: T, steps: i32) -> T {
    let to = (at(all, x) as i32 + steps).clamp(0, all.len() as i32 - 1);
    all[to as usize]
}

/// Step `offset` of the played section, from the cursor `c`, staying inside the section.
pub(super) fn in_section(p: &Phrase, c: usize, offset: i32) -> usize {
    let n = p.length.max(1) as i32;
    let here = ((c + STEPS - p.start as usize) % STEPS) as i32;
    let to = (here.min(n - 1) + offset).rem_euclid(n);
    (p.start as usize + to as usize) % STEPS
}

/// The cursor `c` moved by `steps` as a turn does: it stops at the ends of the played section.
fn nudged(p: &Phrase, c: usize, steps: i32) -> usize {
    let n = p.length.max(1) as i32;
    let here = (((c + STEPS - p.start as usize) % STEPS) as i32).min(n - 1);
    (p.start as usize + (here + steps).clamp(0, n - 1) as usize) % STEPS
}

pub(super) type Row = [Encoder; 4];

pub(super) fn e(i: usize, name: &str, value: String, position: f32, help: &str) -> Encoder {
    Encoder {
        hue: Hue::ALL[i],
        name: name.into(),
        value,
        position: position.clamp(0.0, 1.0),
        other: None,
        dead: false,
        help: help.into(),
    }
}

pub(super) fn dead(i: usize) -> Encoder {
    Encoder { dead: true, ..e(i, "", String::new(), 0.0, "") }
}

pub(super) fn on_off(i: usize, name: &str, on: bool, help: &str) -> Encoder {
    e(i, name, STATES[on as usize].into(), on as u8 as f32, help)
}

pub(super) fn swing(i: usize, v: f32) -> Encoder {
    e(i, "swing", format!("{:.0} %", 50.0 + 25.0 * v), v, "how late every second note comes")
}

fn value_of(i: usize, v: u8, help: &str) -> Encoder {
    let k = v as usize % NOTE_VALUES.len();
    e(i, "note value", NOTE_VALUES[k].0.into(), share(k, NOTE_VALUES.len()), help)
}

fn note_loop(p: &Phrase) -> (Row, Row) {
    let value = if p.manual {
        e(0, "note value", "manual".into(), 0.0, "each key plays the next note; press it to step with the tempo again")
    } else {
        value_of(0, p.value, "how long each step is; press it and each key plays the next note by hand")
    };
    let trigger = e(
        2,
        "trigger",
        trigger_name(p.trigger),
        share(p.trigger as usize, TRIGGERS.len()),
        "on which steps it moves to the next note",
    );
    let n = TRIGGERS[p.trigger as usize % TRIGGERS.len()].1 as usize;
    let rotate = e(
        2,
        "rotate",
        p.rotate.to_string(),
        share(p.rotate as usize, n),
        "where it starts, for the notes and the trigger rhythm",
    );
    let dirs = directions(SeqKind::NoteLoop);
    let direction =
        e(3, "direction", p.direction.name().into(), share(at(&dirs, p.direction), 3), "the order the notes play in");
    (
        [value, swing(1, p.swing), trigger, on_off(3, "hold", p.hold, "on: it keeps playing after the key is let go")],
        [dead(0), dead(1), rotate, direction],
    )
}

fn step_grid(p: &Phrase, cursor: usize) -> (Row, Row) {
    let cursor_at = e(
        0,
        "cursor",
        format!("step {}", cursor + 1),
        share(cursor, STEPS),
        "the step SHIFT and a key put a note on, and SHIFT turns empty",
    );
    let length = e(
        2,
        "length",
        format!("{} steps", p.length),
        share(p.length.max(1) as usize - 1, STEPS),
        "how many steps play",
    );
    let erase = e(
        0,
        "erase",
        format!("step {}", cursor + 1),
        share(cursor, STEPS),
        "turn to empty steps, starting at the cursor",
    );
    let offset = e(1, "move notes", "earlier, later".into(), 0.5, "turn to move every note in the section in time");
    let section = e(
        2,
        "section",
        format!("step {}", p.start + 1),
        share(p.start as usize, STEPS),
        "which steps play: where the played section starts",
    );
    let dirs = directions(SeqKind::Steps);
    let play =
        e(3, "play mode", p.direction.name().into(), share(at(&dirs, p.direction), 3), "the order the steps play in");
    (
        [
            cursor_at,
            swing(1, p.swing),
            length,
            on_off(3, "hold", p.hold, "on: it keeps playing after the key is let go"),
        ],
        [erase, offset, section, play],
    )
}

fn arpeggiator(p: &Phrase) -> (Row, Row) {
    let a = &p.arp;
    let trigger = e(
        1,
        "trigger",
        a.trigger.name().into(),
        share(at(&ArpTrigger::ALL, a.trigger), ArpTrigger::ALL.len()),
        "when it starts again from the first note: free, once per chord, each key, a new chord, or a note per key",
    );
    let order = e(
        2,
        "pattern",
        a.order.name().into(),
        share(at(&ArpOrder::ALL, a.order), ArpOrder::ALL.len()),
        "the order the keys held play in",
    );
    let length = e(
        0,
        "length",
        format!("{} ticks", a.gate),
        (a.gate as f32 - 1.0) / (MAX_GATE - 1) as f32,
        "how long each note sounds: 24 ticks to the beat",
    );
    let octaves =
        e(1, "octaves", a.octaves.to_string(), share(a.octaves as usize - 1, 4), "how many octaves it plays over");
    let gaps = e(
        2,
        "gaps",
        a.gaps.name(),
        share(at(&Gaps::ALL, a.gaps), Gaps::ALL.len()),
        "rest: a silent step; skip: a note passed over",
    );
    (
        [
            value_of(0, a.value, "how often a note plays"),
            trigger,
            order,
            on_off(3, "hold", a.hold, "on: it plays on after the keys are let go, until a new chord"),
        ],
        [length, octaves, gaps, swing(3, a.swing)],
    )
}

pub(super) fn split_name(split: u8) -> String {
    if split == 0 { "every key".into() } else { note_name(split as i32) }
}

fn note_latch(p: &Phrase) -> (Row, Row) {
    let l = &p.latch;
    let split = e(
        0,
        "split",
        if l.split == 0 { split_name(0) } else { format!("from {}", split_name(l.split)) },
        l.split as f32 / 127.0,
        "keys from here up stay on; keys below it play as usual",
    );
    let voices = e(
        1,
        "voices",
        if l.mono { "one" } else { "many" }.into(),
        l.mono as u8 as f32,
        "many: each key adds a note; one: a new key takes over",
    );
    let transpose = e(
        2,
        "transpose",
        format!("{:+}", l.transpose),
        (l.transpose as f32 + TRANSPOSE as f32) / (2.0 * TRANSPOSE as f32),
        "how far the notes sound from their keys, in semitones",
    );
    let hold = on_off(3, "hold", l.hold, "on: notes stay until pressed again; press this encoder to clear them all");
    let row = [split, voices, transpose, hold];
    (row.clone(), row)
}

/// The sequencer screen's encoders: this row, with the other SHIFT row small under it.
pub fn encoders(m: &Model, shift: bool) -> Option<[Encoder; 4]> {
    if !m.seq.screen || m.seq.entering {
        return None;
    }
    let p = phrase(m);
    let (plain, shifted) = match p.kind {
        SeqKind::NoteLoop => note_loop(p),
        SeqKind::Steps => step_grid(p, m.seq.cursor),
        SeqKind::Arp => arpeggiator(p),
        SeqKind::Latch => return Some(note_latch(p).0),
        SeqKind::Pairs => rows::pairs(p, &m.seq),
        SeqKind::Line => rows::line(p, &m.seq.drawings[slot(m)]),
        SeqKind::Bounce => rows::bounce(p),
    };
    let (mut now, other) = if shift { (shifted, plain) } else { (plain, shifted) };
    for (x, o) in now.iter_mut().zip(other) {
        if !o.dead {
            let room = o.name.len() + o.value.len() <= OTHER_ROOM;
            x.other = Some((o.name, if room { o.value } else { String::new() }));
        }
    }
    Some(now)
}

/// A turn on the sequencer screen.
pub fn turn(m: &mut Model, i: usize, steps: i32, shift: bool) {
    m.seq.shift_turned = shift;
    let d = steps.signum();
    let cursor = m.seq.cursor;
    match phrase(m).kind {
        SeqKind::NoteLoop if shift => turn_loop_shifted(m, i, steps),
        SeqKind::NoteLoop => match i {
            0 if phrase(m).manual => edit(m, |p| p.manual = false),
            0 => edit(m, |p| p.value = (p.value as i32 + steps).clamp(0, NOTE_VALUES.len() as i32 - 1) as u8),
            1 => edit(m, |p| p.swing = (p.swing + steps as f32 * 0.04).clamp(0.0, 1.0)),
            2 => edit(m, |p| p.trigger = (p.trigger as i32 + steps).clamp(0, TRIGGERS.len() as i32 - 1) as u8),
            _ => edit(m, |p| p.hold = d > 0),
        },
        SeqKind::Steps if shift => turn_grid_shifted(m, i, steps),
        SeqKind::Steps => match i {
            0 => m.seq.cursor = nudged(phrase(m), cursor, steps),
            1 => edit(m, |p| p.swing = (p.swing + steps as f32 * 0.04).clamp(0.0, 1.0)),
            2 => {
                edit(m, |p| p.length = (p.length as i32 + steps).clamp(1, STEPS as i32) as u8);
                m.seq.cursor = in_section(phrase(m), cursor, 0);
            }
            _ => edit(m, |p| p.hold = d > 0),
        },
        SeqKind::Arp if shift => edit(m, |p| {
            let a = &mut p.arp;
            match i {
                0 => a.gate = (a.gate as i32 + steps).clamp(1, MAX_GATE as i32) as u8,
                1 => a.octaves = (a.octaves as i32 + d).clamp(1, 4) as u8,
                2 => a.gaps = moved(&Gaps::ALL, a.gaps, steps),
                _ => a.swing = (a.swing + steps as f32 * 0.04).clamp(0.0, 1.0),
            }
        }),
        SeqKind::Arp => edit(m, |p| {
            let a = &mut p.arp;
            match i {
                0 => a.value = (a.value as i32 + steps).clamp(0, NOTE_VALUES.len() as i32 - 1) as u8,
                1 => a.trigger = moved(&ArpTrigger::ALL, a.trigger, steps),
                2 => a.order = moved(&ArpOrder::ALL, a.order, steps),
                _ => a.hold = d > 0,
            }
        }),
        SeqKind::Latch => edit(m, |p| {
            let l = &mut p.latch;
            match i {
                0 => l.split = (l.split as i32 + steps).clamp(0, 127) as u8,
                1 => l.mono = d > 0,
                2 => l.transpose = (l.transpose as i32 + steps).clamp(-TRANSPOSE, TRANSPOSE) as i8,
                _ => l.hold = d > 0,
            }
        }),
        SeqKind::Pairs => rows::turn_pairs(m, i, steps, shift),
        SeqKind::Line => rows::turn_line(m, i, steps, shift),
        SeqKind::Bounce => rows::turn_bounce(m, i, steps, shift),
    }
    if let Some(e) = encoders(m, shift)
        && !e[i].dead
    {
        m.status = format!("{} {}", e[i].name, e[i].value);
    }
}

fn turn_loop_shifted(m: &mut Model, i: usize, steps: i32) {
    match i {
        2 => edit(m, |p| p.rotate = (p.rotate as i32 + steps).clamp(0, STEPS as i32 - 1) as u8),
        3 => {
            let dirs = directions(SeqKind::NoteLoop);
            edit(m, |p| p.direction = moved(&dirs, p.direction, steps.signum()))
        }
        _ => {}
    }
}

fn turn_grid_shifted(m: &mut Model, i: usize, steps: i32) {
    match i {
        0 => {
            let d = steps.signum();
            for _ in 0..steps.unsigned_abs().min(STEPS as u32) {
                let c = m.seq.cursor;
                edit(m, |p| p.steps[c] = [REST; CHORD]);
                m.seq.cursor = nudged(phrase(m), c, d);
            }
        }
        1 => edit(m, |p| shift_section(p, steps)),
        2 => {
            edit(m, |p| p.start = (p.start as i32 + steps).clamp(0, STEPS as i32 - 1) as u8);
            m.seq.cursor = in_section(phrase(m), m.seq.cursor, 0);
        }
        _ => {
            let dirs = directions(SeqKind::Steps);
            edit(m, |p| p.direction = moved(&dirs, p.direction, steps.signum()))
        }
    }
}

/// Moves the notes of the played section `by` steps later, wrapping inside it.
fn shift_section(p: &mut Phrase, by: i32) {
    let n = p.length.clamp(1, STEPS as u8) as usize;
    let at = |i: usize| (p.start as usize + i) % STEPS;
    let was: [[u8; CHORD]; STEPS] = p.steps;
    for i in 0..n {
        let from = (i as i32 - by).rem_euclid(n as i32) as usize;
        p.steps[at(i)] = was[at(from)];
    }
}

/// A press on encoder `i` of the sequencer screen; true when it did something.
pub fn tap(m: &mut Model, i: usize) -> bool {
    if !(m.seq.on && m.seq.screen) || m.seq.entering {
        return false;
    }
    match (phrase(m).kind, i) {
        (SeqKind::NoteLoop, 0) => {
            edit(m, |p| p.manual = !p.manual);
            m.status = if phrase(m).manual {
                "By hand: each key plays the next note; press the blue encoder again for the tempo".into()
            } else {
                "With the tempo again: press a key to play it from that key".into()
            };
            true
        }
        (SeqKind::Latch, 3) => {
            m.send(Command::Seq(SeqCmd::Clear));
            m.status = "Every latched note let go".into();
            true
        }
        (_, 0) => rows::tap_blue(m),
        _ => false,
    }
}

/// What the latch or arpeggiator is doing now, for the coach line and the status.
pub(super) fn keys_line(s: &SeqState, p: &Phrase) -> String {
    let keys = s.shared.as_ref().map_or_else(Vec::new, |s| s.keys());
    let name = capital(kind_name(p.kind));
    match p.kind {
        SeqKind::Latch if keys.is_empty() => {
            let below = if p.latch.split > 0 {
                format!("; keys below {} play as usual", note_name(p.latch.split as i32))
            } else {
                String::new()
            };
            if p.latch.hold {
                format!("{name}: a key stays on until pressed again{below}")
            } else {
                format!("{name}: notes stay while any key is down; turn orange for hold{below}")
            }
        }
        SeqKind::Latch => format!("{} latched: press a key again to let go, or the orange encoder for all", keys.len()),
        SeqKind::Arp if keys.is_empty() => format!("{name}: hold a chord and it plays one key after another"),
        SeqKind::Arp => {
            let names: Vec<String> = keys.iter().map(|k| note_name(*k as i32)).collect();
            format!("Playing {}: SHIFT shows length, octaves, gaps and swing", names.join(" "))
        }
        _ => String::new(),
    }
}
