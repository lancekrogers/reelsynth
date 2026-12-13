//! The sequencer on the panel: SEQ starts and stops it, SHIFT held (or tapped) enters notes,
//! keys transpose it, and its screen shows the notes or the step grid.

use super::model::{Model, note_name};
use super::screens::Encoder;
use super::types::{Hue, Mode};
use reel_core::Command;
use reel_core::seq::{CHORD, Direction, MAX_NOTES, Phrase, REST, ROOT, STEPS, SeqCmd, SeqKind, SeqShared, TRIGGERS};
use std::sync::Arc;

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
    let empty = !m.seq.phrases[slot(m)].has_notes();
    if shift || !m.seq.on && empty {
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
    let name = kind_name(phrase(m).kind);
    if phrase(m).has_notes() {
        m.send(Command::Seq(SeqCmd::Start(ROOT)));
        m.status = format!("The {name} plays from C4: keys move it, SEQ stops it");
    } else {
        m.status = format!("The {name} is empty: hold SHIFT (or tap it) and play keys to enter notes");
    }
}

/// The sequencer chosen from its chooser: on, with its screen.
pub fn choose(m: &mut Model, kind: SeqKind) {
    edit(m, |p| {
        *p = p.with_kind(kind);
        if !directions(kind).contains(&p.direction) {
            p.direction = Direction::Forward;
        }
    });
    set_on(m, true);
    m.status = match (kind, phrase(m).has_notes()) {
        (_, true) => format!("{}: press a key to play it from that key", capital(kind_name(kind))),
        (SeqKind::Steps, false) => "Step grid on: tap the grid, or hold SHIFT and play keys".into(),
        (SeqKind::NoteLoop, false) => "Note loop on: hold SHIFT (or tap it) and play keys to enter notes".into(),
    };
}

/// The two kinds the chooser lists, with what each does.
pub const CHOICES: [(SeqKind, &str); 2] = [
    (SeqKind::NoteLoop, "Note loop: up to 128 notes played over and over"),
    (SeqKind::Steps, "Step grid: 16 steps, tap them on the screen"),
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
    if !(m.seq.on && m.seq.screen && m.overlay.is_none() && shift) {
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
        SeqKind::Steps => "Steps set: press a key to play them from it".into(),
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
        SeqKind::Steps => {
            edit(m, |p| put(&mut p.steps[cursor], note));
            m.seq.cursor = (cursor + 1) % phrase(m).length.max(1) as usize;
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
        (SeqKind::Steps, true) => {
            m.seq.cursor = (cursor + 1) % phrase(m).length.max(1) as usize;
            m.status = format!("Cursor on step {}", m.seq.cursor + 1);
        }
        (SeqKind::Steps, false) => {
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
        if !set && i >= p.length as usize {
            p.length = (i + 1) as u8;
        }
    });
    m.status = if set {
        format!("Step {} emptied", i + 1)
    } else {
        format!("Step {}: {}; a key played first sets the note a tap puts in", i + 1, note_name(note as i32))
    };
}

const STATES: [&str; 2] = ["off", "on"];

fn trigger_name(t: u8) -> String {
    match TRIGGERS[t as usize % TRIGGERS.len()] {
        (1, 1) => "every step".into(),
        (k, n) => format!("{k} in {n}"),
    }
}

fn directions(kind: SeqKind) -> [Direction; 3] {
    match kind {
        SeqKind::NoteLoop => [Direction::Forward, Direction::Reverse, Direction::Random],
        SeqKind::Steps => [Direction::Forward, Direction::Reverse, Direction::Cycle],
    }
}

/// The sequencer screen's encoders: hold, swing, trigger or length, direction; SHIFT gives
/// rotate (and the cursor on the grid).
pub fn encoders(m: &Model, shift: bool) -> Option<[Encoder; 4]> {
    if !m.seq.screen || m.seq.entering {
        return None;
    }
    let p = phrase(m);
    let e = |i: usize, name: &str, value: String, position: f32, help: &str| Encoder {
        hue: Hue::ALL[i],
        name: name.into(),
        value,
        position,
        other: None,
        dead: false,
        help: help.into(),
    };
    let dead = |i: usize| Encoder { dead: true, ..e(i, "", String::new(), 0.0, "") };
    let dirs = directions(p.kind);
    let dir_at = dirs.iter().position(|d| *d == p.direction).unwrap_or(0);
    if shift {
        let n = match p.kind {
            SeqKind::NoteLoop => TRIGGERS[p.trigger as usize % TRIGGERS.len()].1 as usize,
            SeqKind::Steps => p.length.max(1) as usize,
        };
        let rotate = e(
            0,
            "rotate",
            format!("{}", p.rotate),
            p.rotate as f32 / n.max(2) as f32,
            "where it starts, for the notes and the trigger rhythm",
        );
        let cursor = match p.kind {
            SeqKind::Steps => e(
                1,
                "cursor",
                format!("step {}", m.seq.cursor + 1),
                m.seq.cursor as f32 / (STEPS - 1) as f32,
                "where SHIFT and a key put a note",
            ),
            SeqKind::NoteLoop => dead(1),
        };
        return Some([rotate, cursor, dead(2), dead(3)]);
    }
    let third = match p.kind {
        SeqKind::NoteLoop => e(
            2,
            "trigger",
            trigger_name(p.trigger),
            p.trigger as f32 / (TRIGGERS.len() - 1) as f32,
            "on which sixteenths it moves to the next note",
        ),
        SeqKind::Steps => e(
            2,
            "length",
            format!("{} steps", p.length),
            (p.length as f32 - 1.0) / (STEPS - 1) as f32,
            "how many steps play",
        ),
    };
    Some([
        e(
            0,
            "hold",
            STATES[p.hold as usize].into(),
            p.hold as u8 as f32,
            "on: it keeps playing after the key is let go",
        ),
        e(1, "swing", format!("{:.0} %", 50.0 + 25.0 * p.swing), p.swing, "how late every second sixteenth comes"),
        third,
        e(3, "direction", p.direction.name().into(), dir_at as f32 / 2.0, "the order the notes play in"),
    ])
}

/// A turn on the sequencer screen.
pub fn turn(m: &mut Model, i: usize, steps: i32, shift: bool) {
    let d = steps.signum();
    let kind = phrase(m).kind;
    match (shift, i, kind) {
        (true, 0, _) => edit(m, |p| p.rotate = (p.rotate as i32 + steps).clamp(0, STEPS as i32 - 1) as u8),
        (true, 1, SeqKind::Steps) => {
            let last = phrase(m).length.max(1) as i32 - 1;
            m.seq.cursor = (m.seq.cursor as i32 + steps).clamp(0, last) as usize;
        }
        (true, ..) => {}
        (false, 0, _) => edit(m, |p| p.hold = d > 0),
        (false, 1, _) => edit(m, |p| p.swing = (p.swing + steps as f32 * 0.04).clamp(0.0, 1.0)),
        (false, 2, SeqKind::NoteLoop) => {
            edit(m, |p| p.trigger = (p.trigger as i32 + steps).clamp(0, TRIGGERS.len() as i32 - 1) as u8)
        }
        (false, 2, SeqKind::Steps) => {
            edit(m, |p| p.length = (p.length as i32 + steps).clamp(1, STEPS as i32) as u8);
            m.seq.cursor = m.seq.cursor.min(phrase(m).length.max(1) as usize - 1);
        }
        (false, _, _) => {
            let dirs = directions(kind);
            let at = dirs.iter().position(|x| *x == phrase(m).direction).unwrap_or(0) as i32;
            let to = dirs[(at + d).clamp(0, 2) as usize];
            edit(m, |p| p.direction = to);
        }
    }
    if let Some(e) = encoders(m, shift) {
        m.status = format!("{} {}", e[i].name, e[i].value);
    }
}

/// The coach line while the sequencer screen is shown.
pub fn coach(m: &Model) -> Option<String> {
    if !(m.seq.on && m.seq.screen) {
        return None;
    }
    let p = phrase(m);
    Some(match () {
        _ if m.seq.entering && p.kind == SeqKind::NoteLoop => {
            "Play keys to enter notes; OCT + adds a rest, OCT - takes the last away".into()
        }
        _ if m.seq.entering => "Play keys to put notes at the cursor; OCT + moves on, OCT - empties".into(),
        _ if m.shift() => match phrase(m).kind {
            SeqKind::NoteLoop => "SHIFT on: play keys to enter notes (OCT + a rest); SHIFT again cancels".into(),
            SeqKind::Steps => "SHIFT on: play keys to put notes on steps (OCT + moves on); SHIFT again cancels".into(),
        },
        _ if !p.has_notes() && p.kind == SeqKind::Steps => {
            "Tap the grid to set steps, or hold SHIFT and play keys; SEQ turns it off".into()
        }
        _ if !p.has_notes() => "Hold SHIFT (or tap it) and play keys to enter notes; SEQ turns it off".into(),
        _ if playing(m) && p.kind == SeqKind::Steps => {
            "Playing: tap steps to change them, keys move it; SEQ stops".into()
        }
        _ if playing(m) => "Playing: keys move it, SEQ stops; SHIFT then SEQ picks the other kind".into(),
        _ if p.kind == SeqKind::Steps => "Tap steps to set or clear them; press a key to play from it".into(),
        _ => "Press a key to play it from that key; TEMPO sets the speed".into(),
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
        SeqKind::Steps => ["EMPTY".into(), "NEXT".into()],
    })
}

/// What the picture shows: the notes or steps, the one playing and the cursor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeqView {
    pub kind: Option<SeqKind>,
    pub cells: Vec<String>,
    pub at: Option<usize>,
    pub cursor: Option<usize>,
    pub length: usize,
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
    };
    let at = m.seq.shared.as_ref().and_then(|s| s.at()).filter(|_| playing(m));
    Some(SeqView { kind: Some(p.kind), cells, at, cursor, length })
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

fn notes_text(notes: &[u8]) -> String {
    notes.iter().map(|n| if *n == REST { "-".into() } else { n.to_string() }).collect::<Vec<_>>().join(".")
}

pub fn to_text(p: &Phrase) -> String {
    let kind = match p.kind {
        SeqKind::NoteLoop => "loop",
        SeqKind::Steps => "steps",
    };
    let steps: Vec<String> = p.steps.iter().map(|s| notes_text(s)).collect();
    let dir = Direction::ALL.iter().position(|d| *d == p.direction).unwrap_or(0);
    format!(
        "{kind} {} {} {} {:.3}/{:.3} {} {} {dir} {}/{}",
        notes_text(&p.notes[..p.count as usize]),
        steps.join(","),
        p.length,
        p.swing,
        p.kept.0,
        p.trigger,
        p.rotate,
        p.hold as u8,
        p.kept.1 as u8
    )
}

pub fn from_text(s: &str) -> Option<Phrase> {
    let f: Vec<&str> = s.split(' ').collect();
    let [kind, notes, steps, length, swing, trigger, rotate, dir, hold] = f[..] else { return None };
    let note = |t: &str| if t == "-" { Some(REST) } else { t.parse::<u8>().ok().filter(|n| *n <= 127) };
    let mut p = Phrase {
        kind: match kind {
            "loop" => SeqKind::NoteLoop,
            "steps" => SeqKind::Steps,
            _ => return None,
        },
        ..Phrase::default()
    };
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
    let unit = |t: &str| t.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0));
    let (swing, kept_swing) = swing.split_once('/').unwrap_or((swing, swing));
    p.swing = unit(swing)?;
    p.kept.0 = unit(kept_swing)?;
    p.trigger = trigger.parse::<u8>().ok()?.min(TRIGGERS.len() as u8 - 1);
    p.rotate = rotate.parse::<u8>().ok()?.min(STEPS as u8 - 1);
    p.direction = *Direction::ALL.get(dir.parse::<usize>().ok()?)?;
    let (hold, kept_hold) = hold.split_once('/').unwrap_or((hold, hold));
    p.hold = hold == "1";
    p.kept.1 = kept_hold == "1";
    Some(p)
}
