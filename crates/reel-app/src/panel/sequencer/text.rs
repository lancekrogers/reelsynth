//! The sequences as settings text: nine fields for the note loop and the step grid, then one
//! for the note value, manual mode, played section, arpeggiator and latch, absent in older files.

use reel_core::seq::{
    Arp, ArpOrder, ArpTrigger, CHORD, Direction, Gaps, Latch, MAX_GATE, MAX_NOTES, NOTE_VALUES, Phrase, REST, STEPS,
    SeqKind, TRIGGERS,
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
    ]
    .join(";")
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
    let [seq, arp, latch, ..] = parts[..] else { return None };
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
    Some(())
}

pub fn from_text(s: &str) -> Option<Phrase> {
    let all: Vec<&str> = s.split(' ').collect();
    let (f, more) = if all.len() == 10 { (&all[..9], Some(all[9])) } else { (&all[..], None) };
    let [kind_text, notes, steps, length, swing, trigger, rotate, dir, hold] = f[..] else { return None };
    let note = |t: &str| if t == "-" { Some(REST) } else { t.parse::<u8>().ok().filter(|n| *n <= 127) };
    let mut p = Phrase { kind: kind(kind_text)?, ..Phrase::default() };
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
