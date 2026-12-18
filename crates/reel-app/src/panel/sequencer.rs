//! The sequencer on the panel: SEQ starts and stops it, SHIFT held (or tapped) enters notes,
//! keys transpose it, and its screen shows the notes or the step grid.

use super::model::{Model, note_name};
use super::types::Mode;
use reel_core::Command;
use reel_core::seq::{CHORD, Direction, MAX_NOTES, Phrase, REST, ROOT, STEPS, SeqCmd, SeqKind, SeqShared};
use std::sync::Arc;

mod controls;
mod text;

pub use controls::{encoders, tap, turn};
pub use text::{from_text, to_text};

#[derive(Clone, Debug, Default)]
pub struct SeqState {
    /// Synth mode's and drum mode's sequences.
    pub phrases: [Phrase; 2],
    pub on: bool,
    pub screen: bool,
    /// Notes are being entered (SHIFT held, or tapped to stay).
    pub entering: bool,
    pub entry_latched: bool,
    /// The next note entered starts a new sequence.
    fresh: bool,
    /// The SHIFT now latched was used to turn encoders: the next key plays rather than
    /// entering notes over the sequence.
    shift_turned: bool,
    pub cursor: usize,
    pub last_note: Option<u8>,
    pub shared: Option<Arc<SeqShared>>,
}

impl SeqState {
    pub fn phrase(&self, mode: Mode) -> &Phrase {
        &self.phrases[(mode == Mode::Drum) as usize]
    }
}

pub fn kind_name(k: SeqKind) -> &'static str {
    match k {
        SeqKind::NoteLoop => "note loop",
        SeqKind::Steps => "step grid",
        SeqKind::Arp => "arpeggiator",
        SeqKind::Latch => "note latch",
    }
}

fn slot(m: &Model) -> usize {
    (m.sound_mode == Mode::Drum) as usize
}

pub fn phrase(m: &Model) -> &Phrase {
    &m.seq.phrases[slot(m)]
}

fn edit(m: &mut Model, f: impl FnOnce(&mut Phrase)) {
    let i = slot(m);
    f(&mut m.seq.phrases[i]);
    send_phrase(m);
    m.changed();
}

pub fn send_phrase(m: &mut Model) {
    let p = *phrase(m);
    m.send(Command::Seq(SeqCmd::Phrase(p)));
}

fn playing(m: &Model) -> bool {
    m.seq.shared.as_ref().is_some_and(|s| s.playing.load(std::sync::atomic::Ordering::Relaxed))
}

/// Switches the sequencer on with its screen shown, or off.
pub fn set_on(m: &mut Model, on: bool) {
    m.seq.on = on;
    m.seq.entering = false;
    m.seq.entry_latched = false;
    send_phrase(m);
    m.send(Command::Seq(SeqCmd::Entry(false)));
    m.send(Command::Seq(SeqCmd::Arm(on)));
    if on {
        close_screens(m);
        m.seq.screen = true;
        if !m.mode.has_sounds() {
            m.mode = m.sound_mode;
        }
    } else {
        m.seq.screen = false;
    }
}

/// A newly opened output: the tempo, the sequence and whether it is on.
pub fn attach(m: &mut Model) {
    m.seq.shared = m.host.seq_shared();
    super::tempo::send(m);
    super::mixer::send(m);
    send_phrase(m);
    let (on, entering) = (m.seq.on, m.seq.entering);
    m.send(Command::Seq(SeqCmd::Entry(entering)));
    m.send(Command::Seq(SeqCmd::Arm(on)));
}

/// SEQ: the chooser when nothing has been entered yet; on and playing from C4 when there are
/// notes; off when on. SHIFT then SEQ always opens the chooser.
pub fn press(m: &mut Model, shift: bool) {
    let ready = m.seq.phrases[slot(m)].ready();
    if shift || !m.seq.on && !ready {
        super::lists::open_chooser(m, super::types::Chooser::Sequencer);
        return;
    }
    if m.seq.on && !m.seq.screen {
        close_screens(m);
        m.seq.screen = true;
        m.status = "The sequencer: SEQ again turns it off".into();
        return;
    }
    if m.seq.on {
        set_on(m, false);
        m.status = "Sequencer off: the keys play the sound".into();
        return;
    }
    set_on(m, true);
    let p = *phrase(m);
    let name = kind_name(p.kind);
    m.status = match p.kind {
        SeqKind::Arp | SeqKind::Latch => controls::keys_line(&m.seq, &p),
        _ if p.manual && p.kind == SeqKind::NoteLoop => format!("The {name}, by hand: each key plays the next note"),
        _ if p.has_notes() => {
            m.send(Command::Seq(SeqCmd::Start(ROOT)));
            format!("The {name} plays from C4: keys move it, SEQ stops it")
        }
        _ => format!("The {name} is empty: hold SHIFT (or tap it) and play keys to enter notes"),
    };
}

/// The sequencer chosen from its chooser: on, with its screen.
pub fn choose(m: &mut Model, kind: SeqKind) {
    edit(m, |p| {
        *p = p.with_kind(kind);
        if !controls::directions(kind).contains(&p.direction) {
            p.direction = Direction::Forward;
        }
    });
    set_on(m, true);
    let p = *phrase(m);
    m.status = match (kind, p.has_notes()) {
        (SeqKind::Arp | SeqKind::Latch, _) => controls::keys_line(&m.seq, &p),
        (_, true) => format!("{}: press a key to play it from that key", capital(kind_name(kind))),
        (SeqKind::Steps, false) => "Step grid on: tap the grid, or hold SHIFT and play keys".into(),
        (SeqKind::NoteLoop, false) => "Note loop on: hold SHIFT (or tap it) and play keys to enter notes".into(),
    };
}

/// The kinds the chooser lists, with what each does.
pub const CHOICES: [(SeqKind, &str); 4] = [
    (SeqKind::NoteLoop, "Note loop: up to 128 notes played over and over"),
    (SeqKind::Steps, "Step grid: 16 steps, tap them on the screen"),
    (SeqKind::Arp, "Arpeggiator: the keys held, one after another"),
    (SeqKind::Latch, "Note latch: keys stay on until pressed again"),
];

/// Closes the sequencer's screen and the tempo screen; the sequencer keeps playing.
pub fn close_screens(m: &mut Model) {
    end_entry(m);
    m.tempo.screen = false;
    m.seq.screen = false;
}

/// BACK on the tempo or sequencer screen. True when it closed one.
pub fn back(m: &mut Model) -> bool {
    if m.tempo.screen {
        m.tempo.screen = false;
        m.status = "Tempo closed".into();
        return true;
    }
    if m.seq.screen {
        if m.seq.entering {
            stop_entry(m);
        }
        m.seq.screen = false;
        m.status = if m.seq.on { "The sequencer stays on: SEQ shows it again".into() } else { "Closed".into() };
        return true;
    }
    false
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// A key (or OCT key) played on the sequencer screen with SHIFT held starts entering notes
/// until SHIFT is let go; with SHIFT tapped first, until the next tap. True when entering.
pub fn start_entry(m: &mut Model, shift: bool) -> bool {
    if m.seq.entering {
        m.shift_used |= m.shift_held;
        return true;
    }
    if !(m.seq.on && m.seq.screen && m.overlay.is_none() && shift && phrase(m).kind.stores_notes()) {
        return false;
    }
    if m.shift_latched && m.seq.shift_turned {
        m.seq.shift_turned = false;
        m.shift_latched = false;
        return false;
    }
    m.seq.entering = true;
    m.seq.entry_latched = !m.shift_held;
    m.shift_latched = false;
    m.shift_used = true;
    m.seq.fresh = phrase(m).kind == SeqKind::NoteLoop;
    m.send(Command::Seq(SeqCmd::Entry(true)));
    true
}

/// SHIFT let go while entering: entry made while it was held ends, and a tap ends entry
/// started after a tap. True when SHIFT was taken here.
pub fn shift_released(m: &mut Model, used: bool) -> bool {
    m.seq.shift_turned = false;
    if !m.seq.entering || m.seq.entry_latched && used {
        return false;
    }
    stop_entry(m);
    true
}

/// Ends entering notes, if it is going on.
pub fn end_entry(m: &mut Model) {
    if m.seq.entering {
        stop_entry(m);
    }
}

fn stop_entry(m: &mut Model) {
    m.seq.entering = false;
    m.seq.entry_latched = false;
    m.send(Command::Seq(SeqCmd::Entry(false)));
    let p = phrase(m);
    m.status = match p.kind {
        SeqKind::NoteLoop => format!("{} notes: press a key to play them from it", p.count),
        _ => "Steps set: press a key to play them from it".into(),
    };
}

/// A key let go while entering: the note goes into the sequence.
pub fn entered(m: &mut Model, note: u8) {
    let fresh = std::mem::take(&mut m.seq.fresh);
    m.seq.last_note = Some(note);
    let cursor = m.seq.cursor;
    match phrase(m).kind {
        SeqKind::NoteLoop => {
            edit(m, |p| {
                if fresh {
                    p.count = 0;
                }
                if (p.count as usize) < MAX_NOTES {
                    p.notes[p.count as usize] = note;
                    p.count += 1;
                }
            });
            m.status = format!("Note {}: {}", phrase(m).count, note_name(note as i32));
        }
        _ => {
            edit(m, |p| put(&mut p.steps[cursor], note));
            m.seq.cursor = controls::in_section(phrase(m), cursor, 1);
            m.status = format!("Step {}: {}", cursor + 1, note_name(note as i32));
        }
    }
}

fn put(step: &mut [u8; CHORD], note: u8) {
    if step.contains(&note) {
        return;
    }
    match step.iter().position(|n| *n == REST) {
        Some(i) => step[i] = note,
        None => {
            step.rotate_left(1);
            step[CHORD - 1] = note;
        }
    }
}

/// The octave keys while entering: up adds a rest (or moves the cursor on), down takes the last
/// note away (or empties the step at the cursor). True when taken.
pub fn arrow(m: &mut Model, up: bool, shift: bool) -> bool {
    if !start_entry(m, shift) {
        return false;
    }
    m.seq.fresh = false;
    let cursor = m.seq.cursor;
    match (phrase(m).kind, up) {
        (SeqKind::NoteLoop, true) => {
            edit(m, |p| {
                if (p.count as usize) < MAX_NOTES {
                    p.notes[p.count as usize] = REST;
                    p.count += 1;
                }
            });
            m.status = format!("Rest added: {} notes", phrase(m).count);
        }
        (SeqKind::NoteLoop, false) => {
            edit(m, |p| p.count = p.count.saturating_sub(1));
            m.status = format!("Last note taken away: {} left", phrase(m).count);
        }
        (_, true) => {
            m.seq.cursor = controls::in_section(phrase(m), cursor, 1);
            m.status = format!("Cursor on step {}", m.seq.cursor + 1);
        }
        (_, false) => {
            edit(m, |p| p.steps[cursor] = [REST; CHORD]);
            m.status = format!("Step {} emptied", cursor + 1);
        }
    }
    true
}

/// A tap on step `i` of the grid: an empty step takes the last note played (C4 at first), a set
/// one is emptied; the cursor moves there.
pub fn grid_tap(m: &mut Model, i: usize) {
    if i >= STEPS {
        return;
    }
    let note = m.seq.last_note.unwrap_or(ROOT);
    m.seq.cursor = i;
    let set = phrase(m).steps[i].iter().any(|n| *n != REST);
    edit(m, |p| {
        p.steps[i] = [REST; CHORD];
        if !set {
            p.steps[i][0] = note;
        }
        let offset = (i + STEPS - p.start as usize) % STEPS;
        if !set && offset >= p.length as usize {
            p.length = offset as u8 + 1;
        }
    });
    m.status = if set {
        format!("Step {} emptied", i + 1)
    } else {
        format!("Step {}: {}; a key played first sets the note a tap puts in", i + 1, note_name(note as i32))
    };
}

/// The coach line while the sequencer screen is shown.
pub fn coach(m: &Model) -> Option<String> {
    if !(m.seq.on && m.seq.screen) {
        return None;
    }
    let p = phrase(m);
    if matches!(p.kind, SeqKind::Arp | SeqKind::Latch) {
        return Some(match p.kind {
            SeqKind::Arp if m.shift() => {
                "SHIFT on: turn for note length, octaves, gaps and swing; SHIFT again goes back".into()
            }
            _ => controls::keys_line(&m.seq, p),
        });
    }
    Some(match () {
        _ if m.seq.entering && p.kind == SeqKind::NoteLoop => {
            "Play keys to enter notes; OCT + adds a rest, OCT - takes the last away".into()
        }
        _ if m.seq.entering => "Play keys to put notes at the cursor; OCT + moves on, OCT - empties".into(),
        _ if m.shift() && p.kind == SeqKind::NoteLoop => {
            "SHIFT on: play keys to enter notes, or turn rotate and direction; SHIFT again goes back".into()
        }
        _ if m.shift() => {
            "SHIFT on: play keys to set steps, or turn to erase or move them; SHIFT again goes back".into()
        }
        _ if !p.has_notes() && p.kind == SeqKind::Steps => {
            "Tap the grid to set steps, or hold SHIFT and play keys; SEQ turns it off".into()
        }
        _ if !p.has_notes() => "Hold SHIFT (or tap it) and play keys to enter notes; SEQ turns it off".into(),
        _ if p.kind == SeqKind::NoteLoop && p.manual => {
            "By hand: each key plays the next note; press the blue encoder for the tempo".into()
        }
        _ if playing(m) && p.kind == SeqKind::Steps => {
            "Playing: tap steps to change them, keys move it; SEQ stops".into()
        }
        _ if playing(m) => "Playing: keys move it, SEQ stops; SHIFT then SEQ picks another kind".into(),
        _ if p.kind == SeqKind::Steps => {
            "Tap steps to set or clear them; press a key to play; SHIFT erases and moves them".into()
        }
        _ => "Press a key to play it, or the blue encoder to step by hand; SHIFT: rotate, direction".into(),
    })
}

pub fn title(m: &Model) -> Option<String> {
    if !(m.seq.screen && m.seq.on) || m.overlay.is_some() {
        return None;
    }
    let name = capital(kind_name(phrase(m).kind));
    Some(if m.seq.entering { format!("{name}: entering notes") } else { name })
}

/// OCT - and OCT + while notes are being entered.
pub fn arrow_labels(m: &Model) -> Option<[String; 2]> {
    if !m.seq.entering {
        return None;
    }
    Some(match phrase(m).kind {
        SeqKind::NoteLoop => ["DELETE".into(), "REST".into()],
        _ => ["EMPTY".into(), "NEXT".into()],
    })
}

/// What the picture shows: the notes or steps, the one playing and the cursor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeqView {
    pub kind: Option<SeqKind>,
    pub cells: Vec<String>,
    /// The step or note loop index playing; the note playing for the arpeggiator.
    pub at: Option<usize>,
    /// Which note of its pass the arpeggiator is playing.
    pub place: Option<usize>,
    pub cursor: Option<usize>,
    pub length: usize,
    /// How it plays, and the keys the arpeggiator plays from or the latch keeps on.
    pub phrase: Phrase,
    pub keys: Vec<u8>,
}

pub fn view(m: &Model) -> Option<SeqView> {
    if !(m.seq.on && m.seq.screen) || m.overlay.is_some() {
        return None;
    }
    let p = phrase(m);
    let name = |n: u8| if n == REST { String::new() } else { note_name(n as i32) };
    let (cells, cursor, length) = match p.kind {
        SeqKind::NoteLoop => {
            let cells = p.notes[..p.count as usize].iter().map(|n| if *n == REST { "-".into() } else { name(*n) });
            (cells.collect(), None, p.count as usize)
        }
        SeqKind::Steps => {
            let cells = p.steps.iter().map(|s| s.iter().filter(|n| **n != REST).map(|n| name(*n)).collect::<Vec<_>>());
            (cells.map(|v| v.join(" ")).collect(), Some(m.seq.cursor), p.length as usize)
        }
        SeqKind::Arp | SeqKind::Latch => (Vec::new(), None, 0),
    };
    let at = m.seq.shared.as_ref().and_then(|s| s.at()).filter(|_| playing(m));
    let place = m.seq.shared.as_ref().and_then(|s| s.place()).filter(|_| playing(m));
    let keys = m.seq.shared.as_ref().map_or_else(Vec::new, |s| s.keys());
    Some(SeqView { kind: Some(p.kind), cells, at, place, cursor, length, phrase: *p, keys })
}

/// The sequences as settings text: kind, notes, steps and how they play.
pub fn store(m: &mut Model) {
    for (i, key) in ["seq.synth", "seq.drum"].iter().enumerate() {
        let text = to_text(&m.seq.phrases[i]);
        m.settings.set(key, Some(&text));
    }
}

pub fn restore(m: &mut Model) {
    for (i, key) in ["seq.synth", "seq.drum"].iter().enumerate() {
        if let Some(p) = m.settings.get(key).and_then(from_text) {
            m.seq.phrases[i] = p;
        }
    }
}
