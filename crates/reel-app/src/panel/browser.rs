use super::lists::ListRow;
use super::model::Model;
use super::tape::{attach, clock, send};
use super::types::Overlay;
use reel_tape::{MAX_TAPES, Style, Tape, TapeCmd, TapeInfo, Tapes, clean_name};
use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Heading,
    Load(String),
    New,
    Rename,
    Erase,
    Style(usize),
}

fn style_words(s: Style) -> &'static str {
    match s.name {
        "clean" => "Clean: as recorded",
        "fine" => "Fine: a little warmth",
        "worn" => "Worn: soft top, slow wobble",
        _ => "Lo-fi: dull, noisy, wobbly",
    }
}

fn tape_name(m: &Model) -> String {
    match &m.tape.tape.name {
        n if n.is_empty() => "this tape".into(),
        n => n.clone(),
    }
}

pub fn entries(m: &Model) -> Vec<(Item, ListRow)> {
    let row = |label: String, detail: &str| ListRow { label, detail: detail.into(), ..ListRow::default() };
    let mut out = vec![(Item::Heading, ListRow::heading(&format!("Tapes ({} of {MAX_TAPES})", m.tape.listed.len())))];
    for t in &m.tape.listed {
        let label = if t.damaged { format!("{} (damaged)", t.name) } else { t.name.clone() };
        let current = m.tape.id.as_deref() == Some(t.id.as_str());
        let detail = format!("{} used, {}", clock(t.used as f64), t.style);
        out.push((
            Item::Load(t.id.clone()),
            ListRow { label, detail, mark: current, choice: true, ..ListRow::default() },
        ));
    }
    if m.tape.listed.is_empty() {
        out.push((Item::Heading, ListRow::heading("No tapes kept yet: the first REC makes one")));
    }
    out.push((Item::New, row("New empty tape".into(), "")));
    let this = match m.tape.tape.name.as_str() {
        "" => "This tape (no name yet)".to_string(),
        n => format!("This tape: {n}"),
    };
    out.push((Item::Heading, ListRow::heading(&this)));
    let rename = match &m.tape.naming {
        Some(buf) => row(format!("Name: {buf}_"), "type, Enter keeps it, Esc cancels"),
        None => row("Rename this tape".into(), "tap, then type"),
    };
    out.push((Item::Rename, rename));
    let erase = if m.tape.erase_tape.is_some() && m.tape.erase_tape == m.tape.id {
        row(format!("Erase {} and all its audio? Tap again to erase", tape_name(m)), "cannot be undone")
    } else {
        row("Erase this tape".into(), "asks first")
    };
    out.push((Item::Erase, erase));
    out.push((Item::Heading, ListRow::heading("Style: how the tape sounds; the takes stay as they are")));
    for (k, s) in Style::ALL.into_iter().enumerate() {
        let mark = m.tape.tape.style == s;
        out.push((Item::Style(k), ListRow { label: style_words(s).into(), mark, choice: true, ..ListRow::default() }));
    }
    out
}

/// Reads the tape folder's list again.
fn refresh(m: &mut Model) {
    m.tape.listed = m
        .tape
        .home
        .as_ref()
        .and_then(|h| if h.is_dir() { Tapes::open(h).and_then(|t| t.list()).ok() } else { None })
        .unwrap_or_default();
}

pub fn open(m: &mut Model) {
    refresh(m);
    m.help = false;
    m.tape.naming = None;
    m.tape.erase_tape = None;
    m.overlay = Some(Overlay::Tapes { sel: 0 });
    let sel = entries(m).iter().position(|(_, r)| r.mark).unwrap_or(1);
    m.overlay = Some(Overlay::Tapes { sel });
    m.status = "Tapes: tap one to load it; New, Rename, Erase and the style are below".into();
}

/// Why the tape cannot be switched or erased now, if it cannot.
fn busy(m: &Model) -> Option<&'static str> {
    let l = &m.tape.live;
    if l.recording.is_some() || l.flushing || m.tape.writing() {
        Some("Recording is still being written: STOP and wait a moment, then try again")
    } else if l.armed.is_some() {
        Some("A track is armed: press REC to disarm it first")
    } else {
        None
    }
}

pub fn run(m: &mut Model, item: Item) {
    if !matches!(item, Item::Erase) {
        m.tape.erase_tape = None;
    }
    if !matches!(item, Item::Rename) && m.tape.naming.is_some() {
        m.tape.naming = None;
    }
    match item {
        Item::Heading => {}
        Item::Load(id) if m.tape.id.as_deref() == Some(id.as_str()) => {
            m.status = format!("{} is the tape loaded now", tape_name(m));
        }
        Item::Load(id) => load(m, &id),
        Item::New => new(m),
        Item::Rename => match m.tape.naming.take() {
            Some(buf) => finish_name(m, buf),
            None => {
                m.tape.naming = Some(m.tape.tape.name.clone());
                m.status = "Type a name, then Enter (Esc cancels)".into();
            }
        },
        Item::Erase => erase(m),
        Item::Style(k) => style(m, k),
    }
}

/// Keeps the tape loaded now so nothing is lost when another takes its place.
fn keep(m: &mut Model) -> Result<(), String> {
    if m.tape.tape.folder().is_none() {
        return Ok(());
    }
    m.tape.tape.head = m.tape.live.head;
    m.tape.tape.save().map_err(|e| format!("{} could not be saved, so it stays loaded: {e}", tape_name(m)))
}

fn switch(m: &mut Model, id: Option<String>, tape: Tape) {
    send(m, TapeCmd::Stop);
    send(m, TapeCmd::LoopOn(false));
    m.tape.live.head = tape.head.clamp(0.0, tape.capacity as f64);
    m.tape.tape = tape;
    m.tape.id = id.clone();
    m.settings.set("tape.current", id.as_deref());
    m.changed();
    attach(m);
    refresh(m);
}

fn tapes(m: &Model) -> Result<Tapes, String> {
    let home = m.tape.home.clone().ok_or("there is no data folder to keep tapes in")?;
    Tapes::open(&home).map_err(|e| e.to_string())
}

fn load(m: &mut Model, id: &str) {
    if let Some(why) = busy(m) {
        m.status = why.into();
        return;
    }
    if let Err(e) = keep(m) {
        m.status = e;
        return;
    }
    let started = Instant::now();
    let loaded = tapes(m).and_then(|t| t.load(id).map_err(|e| e.to_string()));
    match loaded {
        Ok((mut tape, report)) => {
            let found = super::tape::recover(&mut tape, &report);
            switch(m, Some(id.to_string()), tape);
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            m.tape.switch_ms = Some(ms);
            let notes = if found.is_empty() { String::new() } else { format!("; {}", found.join("; ")) };
            m.status = format!("Loaded {} in {ms:.0} ms{notes}", tape_name(m));
        }
        Err(e) => m.status = format!("That tape could not be loaded: {e}"),
    }
}

fn new(m: &mut Model) {
    if let Some(why) = busy(m) {
        m.status = why.into();
        return;
    }
    if m.tape.listed.len() >= MAX_TAPES {
        m.status = format!("All {MAX_TAPES} tapes are in use: erase one first");
        return;
    }
    if let Err(e) = keep(m) {
        m.status = e;
        return;
    }
    match tapes(m).and_then(|t| t.create(None).map_err(|e| e.to_string())) {
        Ok((id, tape)) => {
            switch(m, Some(id), tape);
            m.status = format!("New empty tape: {}", tape_name(m));
        }
        Err(e) => m.status = format!("No new tape: {e}"),
    }
}

fn erase(m: &mut Model) {
    if let Some(why) = busy(m) {
        m.status = why.into();
        return;
    }
    let Some(id) = m.tape.id.clone() else {
        m.status = "This tape is not kept on disk yet; erase its tracks with SHIFT then TAPE".into();
        return;
    };
    if m.tape.erase_tape.as_deref() != Some(id.as_str()) {
        m.tape.erase_tape = Some(id);
        m.status = format!("Tap the Erase row again to erase {} for good; anything else keeps it", tape_name(m));
        return;
    }
    m.tape.erase_tape = None;
    let name = tape_name(m);
    send(m, TapeCmd::Stop);
    let fresh = Tape::new(m.tape.tape.capacity);
    let style = m.tape.tape.style;
    switch(m, None, fresh);
    m.tape.tape.style = style;
    match tapes(m).and_then(|t| t.erase(&id).map_err(|e| e.to_string())) {
        Ok(()) => m.status = format!("Erased {name}; an empty tape is loaded"),
        Err(e) => m.status = format!("{name} could not be erased: {e}"),
    }
    refresh(m);
}

fn style(m: &mut Model, k: usize) {
    let s = Style::ALL[k.min(3)];
    m.tape.tape.style = s;
    send(m, TapeCmd::Style(s));
    let saved = match m.tape.tape.folder() {
        Some(_) => m.tape.tape.save().map_err(|e| e.to_string()),
        None => Ok(()),
    };
    refresh(m);
    m.status = match saved {
        Ok(()) => format!("Style: {}; the recordings are unchanged", style_words(s)),
        Err(e) => format!("Style: {} (not saved: {e})", style_words(s)),
    };
}

fn finish_name(m: &mut Model, buf: String) {
    let name = match clean_name(&buf) {
        Ok(n) => n,
        Err(_) => {
            m.status = "A name needs at least one letter; the old name is kept".into();
            return;
        }
    };
    m.tape.tape.name = name.clone();
    if m.tape.tape.folder().is_some()
        && let Err(e) = m.tape.tape.save()
    {
        m.status = format!("Renamed to {name}, but it could not be saved: {e}");
        return;
    }
    refresh(m);
    m.status = format!("Renamed the tape to {name}");
}

/// A character typed while a name is being edited.
pub fn typed(m: &mut Model, c: char) {
    let Some(buf) = m.tape.naming.as_mut() else { return };
    match c {
        '\n' | '\r' => {
            let buf = std::mem::take(buf);
            m.tape.naming = None;
            finish_name(m, buf);
        }
        '\u{1b}' => {
            m.tape.naming = None;
            m.status = "Name unchanged".into();
        }
        '\u{8}' => {
            buf.pop();
        }
        c if !c.is_control() && buf.chars().count() < 40 => buf.push(c),
        _ => {}
    }
}

/// The tapes the browser lists, for tests and the coach.
pub fn listed(m: &Model) -> &[TapeInfo] {
    &m.tape.listed
}
