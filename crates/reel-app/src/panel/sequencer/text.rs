//! The sequences as settings text: nine fields for the note loop and the step grid, then one
//! for the note value, manual mode, played section, arpeggiator, latch, paired loops, drawn line
//! and bouncing notes. Older files stop earlier; what they lack keeps its starting value.

use reel_core::seq::{
    Arp, ArpOrder, ArpTrigger, CHORD, DIVIDERS, Direction, FASTEST, Gaps, KeyLoop, LOOP_STEPS, LOOPS, Latch, Line,
    MAX_GATE, MAX_NOTES, NOTE_VALUES, PairMode, Pairs, Phrase, REST, SHAPES, STEPS, SeqKind, TRIGGERS, Tumble,
};

fn notes_text(notes: &[u8]) -> String {
    notes.iter().map(|n| if *n == REST { "-".into() } else { n.to_string() }).collect::<Vec<_>>().join(".")
}

fn index<T: PartialEq>(all: &[T], x: T) -> usize {
    all.iter().position(|y| *y == x).unwrap_or(0)
}

pub fn to_text(p: &Phrase) -> String {
    let steps: Vec<String> = p.steps.iter().map(|s| notes_text(s)).collect();
    let dir = index(&Direction::ALL, p.direction);
    format!(
        "{} {} {} {} {:.3}/{:.3} {} {} {dir} {}/{} {}",
        p.kind.id(),
        notes_text(&p.notes[..p.count as usize]),
        steps.join(","),
        p.length,
        p.swing,
        p.kept.0,
        p.trigger,
        p.rotate,
        p.hold as u8,
        p.kept.1 as u8,
        extra(p)
    )
}

fn extra(p: &Phrase) -> String {
    let a = &p.arp;
    let l = &p.latch;
    let gaps = index(&Gaps::ALL, a.gaps);
    [
        format!("{},{},{},{}", p.feel_of.id(), p.value, p.manual as u8, p.start),
        format!(
            "{},{},{},{},{},{},{gaps},{:.3}",
            a.value,
            index(&ArpTrigger::ALL, a.trigger),
            index(&ArpOrder::ALL, a.order),
            a.hold as u8,
            a.gate,
            a.octaves,
            a.swing
        ),
        format!("{},{},{},{}", l.split, l.mono as u8, l.transpose, l.hold as u8),
        pairs_text(&p.pairs),
        format!("{},{},{}", p.line.speed, p.line.grid as u8, p.line.hold as u8),
        format!(
            "{},{},{},{},{}",
            p.tumble.speed, p.tumble.weight, p.tumble.shape, p.tumble.bounce, p.tumble.by_hand as u8
        ),
    ]
    .join(";")
}

/// Swing, hold, play mode, then each loop as its length and the notes of its steps.
fn pairs_text(p: &Pairs) -> String {
    let notes = |s: &[u8; CHORD]| s.iter().filter(|n| **n != REST).map(|n| n.to_string()).collect::<Vec<_>>().join(".");
    let one = |l: &KeyLoop| format!("{}:{}", l.length, l.steps.iter().map(notes).collect::<Vec<_>>().join("/"));
    let mut out = format!("{:.3},{},{}", p.swing, p.hold as u8, index(&PairMode::ALL, p.mode));
    for l in &p.loops {
        out.push(',');
        out.push_str(&one(l));
    }
    out
}

fn parse_pairs(t: &str) -> Option<Pairs> {
    let f: Vec<&str> = t.split(',').collect();
    let [swing, hold, mode, loops @ ..] = &f[..] else { return None };
    let mut p = Pairs {
        loops: [KeyLoop::empty(); LOOPS],
        swing: unit(swing)?,
        hold: *hold == "1",
        mode: *PairMode::ALL.get(num::<usize>(mode)?)?,
    };
    if loops.len() != LOOPS {
        return None;
    }
    for (l, t) in p.loops.iter_mut().zip(loops) {
        let (length, steps) = t.split_once(':')?;
        l.length = num::<u8>(length)?.clamp(1, LOOP_STEPS as u8);
        for (step, t) in l.steps.iter_mut().zip(steps.split('/')) {
            for (n, t) in step.iter_mut().zip(t.split('.').filter(|t| !t.is_empty())) {
                *n = num::<u8>(t).filter(|n| *n <= 127)?;
            }
        }
    }
    Some(p)
}

fn parse_line(t: &str, was: Line) -> Option<Line> {
    let f: Vec<&str> = t.split(',').collect();
    let [speed, grid, hold] = f[..] else { return None };
    let speed = num::<u8>(speed)?.min(DIVIDERS.len() as u8 - 1);
    Some(Line { speed, grid: grid == "1", hold: hold == "1", ..was })
}

fn parse_tumble(t: &str) -> Option<Tumble> {
    let f: Vec<&str> = t.split(',').collect();
    let [speed, weight, shape, bounce, by_hand] = f[..] else { return None };
    Some(Tumble {
        speed: num::<i8>(speed)?.clamp(-FASTEST, FASTEST),
        weight: num::<u8>(weight)?.min(100),
        shape: num::<u8>(shape)?.min(SHAPES.len() as u8 - 1),
        bounce: num::<u8>(bounce)?.min(100),
        by_hand: by_hand == "1",
    })
}

fn kind(t: &str) -> Option<SeqKind> {
    SeqKind::ALL.into_iter().find(|k| k.id() == t)
}

fn unit(t: &str) -> Option<f32> {
    t.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0))
}

fn num<T: std::str::FromStr>(t: &str) -> Option<T> {
    t.parse().ok()
}

fn parse_extra(p: &mut Phrase, t: &str) -> Option<()> {
    let parts: Vec<&str> = t.split(';').collect();
    let [seq, arp, latch, ref newer @ ..] = parts[..] else { return None };
    let f: Vec<&str> = seq.split(',').collect();
    let [feel, value, manual, start] = f[..] else { return None };
    p.feel_of = kind(feel).filter(|k| k.stores_notes())?;
    p.value = num::<u8>(value)?.min(NOTE_VALUES.len() as u8 - 1);
    p.manual = manual == "1";
    p.start = num::<u8>(start)?.min(STEPS as u8 - 1);
    let f: Vec<&str> = arp.split(',').collect();
    let [value, trigger, order, hold, gate, octaves, gaps, swing] = f[..] else { return None };
    p.arp = Arp {
        value: num::<u8>(value)?.min(NOTE_VALUES.len() as u8 - 1),
        trigger: *ArpTrigger::ALL.get(num::<usize>(trigger)?)?,
        order: *ArpOrder::ALL.get(num::<usize>(order)?)?,
        hold: hold == "1",
        gate: num::<u8>(gate)?.clamp(1, MAX_GATE),
        octaves: num::<u8>(octaves)?.clamp(1, 4),
        gaps: *Gaps::ALL.get(num::<usize>(gaps)?)?,
        swing: unit(swing)?,
    };
    let f: Vec<&str> = latch.split(',').collect();
    let [split, mono, transpose, hold] = f[..] else { return None };
    p.latch = Latch {
        split: num::<u8>(split)?.min(127),
        mono: mono == "1",
        transpose: num::<i8>(transpose)?.clamp(-24, 24),
        hold: hold == "1",
    };
    if let [pairs, line, tumble, ..] = newer {
        p.pairs = parse_pairs(pairs)?;
        p.line = parse_line(line, p.line)?;
        p.tumble = parse_tumble(tumble)?;
    }
    Some(())
}

pub fn from_text(s: &str) -> Option<Phrase> {
    over(Phrase::default(), s)
}

/// The phrase `s` describes, with whatever an older text lacks as it is in `base`.
pub fn over(base: Phrase, s: &str) -> Option<Phrase> {
    let all: Vec<&str> = s.split(' ').collect();
    let (f, more) = if all.len() == 10 { (&all[..9], Some(all[9])) } else { (&all[..], None) };
    let [kind_text, notes, steps, length, swing, trigger, rotate, dir, hold] = f[..] else { return None };
    let note = |t: &str| if t == "-" { Some(REST) } else { t.parse::<u8>().ok().filter(|n| *n <= 127) };
    let mut p = Phrase { kind: kind(kind_text)?, ..base };
    for (i, t) in notes.split('.').filter(|t| !t.is_empty()).take(MAX_NOTES).enumerate() {
        p.notes[i] = note(t)?;
        p.count = i as u8 + 1;
    }
    for (i, st) in steps.split(',').take(STEPS).enumerate() {
        for (j, t) in st.split('.').filter(|t| !t.is_empty()).take(CHORD).enumerate() {
            p.steps[i][j] = note(t)?;
        }
    }
    p.length = length.parse::<u8>().ok()?.clamp(1, STEPS as u8);
    let (swing, kept_swing) = swing.split_once('/').unwrap_or((swing, swing));
    p.swing = unit(swing)?;
    p.kept.0 = unit(kept_swing)?;
    p.trigger = trigger.parse::<u8>().ok()?.min(TRIGGERS.len() as u8 - 1);
    p.rotate = rotate.parse::<u8>().ok()?.min(STEPS as u8 - 1);
    p.direction = *Direction::ALL.get(dir.parse::<usize>().ok()?)?;
    let (hold, kept_hold) = hold.split_once('/').unwrap_or((hold, hold));
    p.hold = hold == "1";
    p.kept.1 = kept_hold == "1";
    p.feel_of = if p.kind.stores_notes() { p.kind } else { SeqKind::NoteLoop };
    if let Some(more) = more {
        parse_extra(&mut p, more)?;
    }
    Some(p)
}
