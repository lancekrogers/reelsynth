//! Mixdowns: two kept recordings of everything heard through the master out, each up to six
//! minutes. Recording starts here and goes on while the tape, the keys or a sequencer play;
//! a slot that holds a mixdown asks before it is recorded over.

use super::lists::ListRow;
use super::model::Model;
use super::tape::clock;
use super::types::Overlay;
use reel_core::Command;
use reel_core::mixdown::{MIXDOWN_SECONDS, MixNote, MixdownCmd, Order, repair};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

pub const SLOTS: usize = 2;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MixdownState {
    /// The slot recorded into, played and exported: 0 or 1.
    pub slot: usize,
    pub recording: bool,
    /// Stopped, and the file is being finished.
    pub storing: bool,
    pub playing: bool,
    /// A record press on a slot that holds a mixdown is waiting for yes or no.
    pub asking: bool,
    /// Rate of the recording under way.
    rate: u32,
    /// The number of the playback under way.
    play: u64,
}

/// What a row of the mixdown list does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Info,
    Record,
    Overwrite(bool),
    Stop,
    Play,
    StopPlaying,
    Other,
    Export,
    ExportTracks,
    Bounce,
}

pub fn path(m: &Model, slot: usize) -> Option<PathBuf> {
    m.dirs.as_ref().map(|d| d.mixdowns().join(format!("mixdown-{}.wav", slot + 1)))
}

fn temp_path(m: &Model, slot: usize) -> Option<PathBuf> {
    m.dirs.as_ref().map(|d| d.mixdowns().join(format!("mixdown-{}.new.wav", slot + 1)))
}

/// Frames and rate of the mixdown kept in `slot`, if there is one.
pub fn stored(m: &Model, slot: usize) -> Option<(u64, u32)> {
    let p = path(m, slot)?;
    let mut head = [0u8; 44];
    let mut f = std::fs::File::open(&p).ok()?;
    std::io::Read::read_exact(&mut f, &mut head).ok()?;
    let rate = u32::from_le_bytes([head[24], head[25], head[26], head[27]]);
    let len = f.metadata().ok()?.len();
    (rate > 0).then_some((len.saturating_sub(44) / 8, rate))
}

fn length(m: &Model, slot: usize) -> Option<String> {
    stored(m, slot).map(|(frames, rate)| clock(frames as f64 * reel_tape::RATE as f64 / rate as f64))
}

/// Opens the mixdown list.
pub fn open(m: &mut Model) {
    m.help = false;
    m.mixdown.asking = false;
    super::record::settle(m);
    m.overlay = Some(Overlay::Mixdown { sel: 0 });
    let first = entries(m).iter().position(|(i, r)| *i != Item::Info && !r.heading).unwrap_or(0);
    m.overlay = Some(Overlay::Mixdown { sel: first });
    m.status = match path(m, m.mixdown.slot) {
        Some(_) => "Two mixdowns are kept; the list says where".into(),
        None => "Mixdowns need a data folder, and there is none".into(),
    };
}

pub fn entries(m: &Model) -> Vec<(Item, ListRow)> {
    let d = &m.mixdown;
    let n = d.slot + 1;
    let row = |label: String, detail: &str| ListRow { label, detail: detail.into(), ..ListRow::default() };
    let mut out = Vec::new();
    let held = length(m, d.slot);
    let title = match &held {
        Some(len) => format!("Mixdown {n}, side {}: {len}", side(d.slot)),
        None => format!("Mixdown {n}, side {}: empty", side(d.slot)),
    };
    out.push((Item::Info, ListRow::heading(&title)));
    if d.recording {
        let secs = recorded_seconds(m);
        let left = clock((MIXDOWN_SECONDS as f64 - secs).max(0.0) * reel_tape::RATE as f64);
        out.push((Item::Stop, row(format!("Stop recording mixdown {n}"), &format!("T2; {left} left"))));
    } else if d.storing {
        out.push((Item::Info, ListRow::heading("Storing the mixdown...")));
    } else if d.asking {
        let len = held.clone().unwrap_or_default();
        out.push((Item::Overwrite(false), row(format!("No: keep mixdown {n}"), "")));
        out.push((Item::Overwrite(true), row(format!("Yes: record over mixdown {n} ({len})"), "it is replaced")));
    } else {
        out.push((Item::Record, row(format!("Record mixdown {n}: everything heard from now"), "T4; up to 6:00")));
    }
    if held.is_some() && !d.recording && !d.storing {
        if d.playing {
            out.push((Item::StopPlaying, row(format!("Stop playing mixdown {n}"), "T2")));
        } else {
            out.push((Item::Play, row(format!("Play mixdown {n}"), "T1")));
        }
        out.push((Item::Export, row(format!("Export mixdown {n} as a WAV file"), "choose where")));
    }
    if !d.recording && !d.storing {
        let other = 1 - d.slot;
        let what = length(m, other).unwrap_or_else(|| "empty".into());
        out.push((
            Item::Other,
            row(format!("Use mixdown {} instead ({what})", other + 1), &format!("T3; side {}", side(other))),
        ));
    }
    out.push((Item::Info, ListRow::heading("Straight from the tape")));
    out.push((Item::Bounce, row("Mix down the whole tape now and export it".into(), "choose where")));
    out.push((Item::ExportTracks, row("Export the four tracks as WAV files".into(), "choose where")));
    if let Some(p) = path(m, d.slot) {
        let dir = p.parent().unwrap_or(Path::new("")).to_path_buf();
        let text = format!(
            "A mixdown holds what the master out plays, with the EQ, master effect and drive the tape never gets. Kept in {}",
            super::tablet::shown(m, &dir)
        );
        out.push((Item::Info, ListRow::tall(&text)));
    }
    out
}

/// The two kept mixdowns as the sides of a tape.
fn side(slot: usize) -> char {
    if slot == 0 { 'A' } else { 'B' }
}

/// T1 to T4 on the list of mixdowns: play, stop (or play when nothing runs), the other side,
/// record. Each does what its row does, and nothing when the row is not there; recording over a
/// kept mixdown still asks, and only the rows answer.
pub fn t_key(m: &mut Model, i: usize) {
    if m.mixdown.asking {
        m.status = format!("Mixdown {} is kept until you pick Yes; T keys do not answer", m.mixdown.slot + 1);
        return;
    }
    let wants: &[Item] = match i {
        0 => &[Item::Play],
        1 => &[Item::Stop, Item::StopPlaying, Item::Play],
        2 => &[Item::Other],
        _ => &[Item::Record],
    };
    let rows = entries(m);
    match wants.iter().find(|w| rows.iter().any(|(r, _)| r == *w)) {
        Some(item) => run(m, *item),
        None => {
            m.status = match (m.mixdown.recording, m.mixdown.storing) {
                (true, _) => format!("Mixdown {} is recording: T2 completes it", m.mixdown.slot + 1),
                (_, true) => "The mixdown is being stored: a moment".into(),
                _ if m.mixdown.playing => format!("Mixdown {} is playing: T2 stops it", m.mixdown.slot + 1),
                _ => format!("Mixdown {} is empty: T4 records it", m.mixdown.slot + 1),
            }
        }
    }
}

fn recorded_seconds(m: &Model) -> f64 {
    let frames = m.host.mixdown().map_or(0, |md| md.shared.recorded.load(Relaxed));
    frames as f64 / m.mixdown.rate.max(1) as f64
}

pub fn run(m: &mut Model, item: Item) {
    match item {
        Item::Info => {}
        Item::Record if stored(m, m.mixdown.slot).is_some() => {
            m.mixdown.asking = true;
            let no = entries(m).iter().position(|(i, _)| *i == Item::Overwrite(false)).unwrap_or(0);
            m.overlay = Some(Overlay::Mixdown { sel: no });
            m.status = format!("Mixdown {} holds a recording: record over it?", m.mixdown.slot + 1);
        }
        Item::Record | Item::Overwrite(true) => start(m),
        Item::Overwrite(false) => {
            m.mixdown.asking = false;
            m.status = format!(
                "Mixdown {} kept; 'Use mixdown {}' records into the other",
                m.mixdown.slot + 1,
                2 - m.mixdown.slot
            );
        }
        Item::Stop => stop(m),
        Item::Play => play(m),
        Item::StopPlaying => {
            stop_playing(m);
            m.status = format!("Mixdown {} stopped", m.mixdown.slot + 1);
        }
        Item::Other => {
            stop_playing(m);
            m.mixdown.slot = 1 - m.mixdown.slot;
            m.mixdown.asking = false;
            m.settings.set("mixdown.slot", Some(&(m.mixdown.slot + 1).to_string()));
            m.changed();
            let n = m.mixdown.slot + 1;
            m.status = match length(m, m.mixdown.slot) {
                Some(len) => format!("Mixdown {n} ({len}) is ready to play, export or record over"),
                None => format!("Mixdown {n} is empty and ready to record"),
            };
        }
        Item::Export => {
            if let Some(p) = path(m, m.mixdown.slot) {
                super::export::open(m, super::export::What::Mixdown(p));
            }
        }
        Item::ExportTracks => super::export::open(m, super::export::What::Tracks),
        Item::Bounce => super::export::open(m, super::export::What::Bounce),
    }
}

fn start(m: &mut Model) {
    m.mixdown.asking = false;
    let (Some(md), Some(rate)) = (m.host.mixdown(), m.host.output_rate()) else {
        m.status = "No sound output: a mixdown records what the output plays. MENU, then Settings".into();
        return;
    };
    let (Some(dest), Some(temp)) = (path(m, m.mixdown.slot), temp_path(m, m.mixdown.slot)) else {
        m.status = "Mixdowns need a data folder, and there is none".into();
        return;
    };
    if let Some(dir) = dest.parent()
        && let Err(e) = std::fs::create_dir_all(dir)
    {
        m.status = format!("Cannot make {}: {e}", dir.display());
        return;
    }
    stop_playing(m);
    md.record(temp, dest, rate);
    m.send(Command::Mixdown(MixdownCmd::Record(true)));
    m.mixdown.recording = true;
    m.mixdown.rate = rate;
    m.overlay = None;
    m.status = format!(
        "Recording mixdown {}: play the tape, the keys or a sequencer; MENU, then Mixdowns, stops it",
        m.mixdown.slot + 1
    );
}

fn stop(m: &mut Model) {
    m.send(Command::Mixdown(MixdownCmd::Record(false)));
    if let Some(md) = m.host.mixdown() {
        md.send(Order::Finish);
    }
    m.mixdown.recording = false;
    m.mixdown.storing = true;
    m.status = format!("Storing mixdown {}...", m.mixdown.slot + 1);
}

fn play(m: &mut Model) {
    let (Some(md), Some(p)) = (m.host.mixdown(), path(m, m.mixdown.slot)) else {
        m.status = "No sound output to play the mixdown through".into();
        return;
    };
    if stored(m, m.mixdown.slot).is_some_and(|(_, rate)| Some(rate) != m.host.output_rate()) {
        m.status = "This mixdown was recorded at another rate; export it to hear it elsewhere".into();
        return;
    }
    m.mixdown.play = md.play(p);
    m.send(Command::Mixdown(MixdownCmd::Play(true)));
    m.mixdown.playing = true;
    m.status = format!("Playing mixdown {}", m.mixdown.slot + 1);
}

fn stop_playing(m: &mut Model) {
    if m.mixdown.playing {
        m.send(Command::Mixdown(MixdownCmd::Play(false)));
        if let Some(md) = m.host.mixdown() {
            md.send(Order::StopPlay);
        }
        m.mixdown.playing = false;
    }
}

/// Takes what the mixdown recorder finished and notices a mixdown that reached its end.
pub fn tick(m: &mut Model) {
    let Some(md) = m.host.mixdown() else {
        if m.mixdown.recording || m.mixdown.storing {
            m.mixdown.recording = false;
            m.mixdown.storing = false;
            m.status = "The output closed: the mixdown so far is stored".into();
        }
        m.mixdown.playing = false;
        return;
    };
    if m.mixdown.recording && md.shared.full.load(Relaxed) {
        stop(m);
        m.status = format!("Mixdown {} reached 6:00 and stopped; storing it", m.mixdown.slot + 1);
    }
    if m.mixdown.playing && md.ended(m.mixdown.play) {
        m.mixdown.playing = false;
        m.status = format!("Mixdown {} played to its end", m.mixdown.slot + 1);
    }
    for note in md.notes() {
        match note {
            MixNote::Stored { path, frames } => {
                m.mixdown.storing = false;
                let len = clock(frames as f64 * reel_tape::RATE as f64 / m.mixdown.rate.max(1) as f64);
                let lost = md.shared.dropped.swap(0, Relaxed);
                let warn = if lost > 0 {
                    format!("; {lost} frames were lost: the disk could not keep up")
                } else {
                    String::new()
                };
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                m.status = format!("Mixdown {} stored: {len} ({name}){warn}", m.mixdown.slot + 1);
            }
            MixNote::Empty => {
                m.mixdown.storing = false;
                m.status = format!("Nothing reached mixdown {}; it is as it was", m.mixdown.slot + 1);
            }
            MixNote::Failed(why) => {
                if m.mixdown.recording {
                    m.send(Command::Mixdown(MixdownCmd::Record(false)));
                }
                m.mixdown.recording = false;
                m.mixdown.storing = false;
                m.status = format!("The mixdown failed: {why}");
            }
        }
    }
}

/// The output is about to close and open again: a mixdown being recorded is stored by the
/// close, and playback ends.
pub fn output_changing(m: &mut Model) {
    let d = &mut m.mixdown;
    if d.recording || d.storing {
        m.status = format!("The output changed: mixdown {} is stored as far as it got", d.slot + 1);
    }
    d.recording = false;
    d.storing = false;
    d.playing = false;
}

/// What the readout adds while a mixdown records or plays.
pub fn readout(m: &Model) -> Option<String> {
    let n = m.mixdown.slot + 1;
    if m.mixdown.recording {
        let at = clock(recorded_seconds(m) * reel_tape::RATE as f64);
        return Some(format!("MIXDOWN {n} REC {at}"));
    }
    m.mixdown.playing.then(|| format!("mixdown {n} playing"))
}

/// On the way out: notes let go, a mixdown being recorded stored, everything saved, and the
/// output closed so the tape and the mixdown finish their files.
pub fn quit(m: &mut Model) {
    m.release_all();
    if m.mixdown.recording {
        stop(m);
    }
    stop_playing(m);
    super::tape::keep_head(m);
    m.save_now();
    m.host.close_output();
}

/// On start: the slot in use, and mixdowns a crash left unfinished made whole.
pub fn restore(m: &mut Model) -> Vec<String> {
    m.mixdown.slot = m.settings.number("mixdown.slot").map_or(0, |n| (n as usize).clamp(1, SLOTS) - 1);
    let mut notes = Vec::new();
    for slot in 0..SLOTS {
        let (Some(temp), Some(dest)) = (temp_path(m, slot), path(m, slot)) else { continue };
        if !temp.exists() {
            continue;
        }
        notes.push(match repair(&temp, &dest) {
            Ok(0) => continue,
            Ok(frames) => {
                let rate = stored(m, slot).map_or(48_000, |(_, r)| r);
                let len = clock(frames as f64 * reel_tape::RATE as f64 / rate as f64);
                format!("Recovered mixdown {} ({len}), still recording when the app last stopped", slot + 1)
            }
            Err(e) => format!(
                "A mixdown cut short when the app last stopped could not be recovered ({}): {e}",
                temp.display()
            ),
        });
    }
    notes
}
