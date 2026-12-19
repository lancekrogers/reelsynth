//! What the display says about the tape in large words: armed, counting in, recording, and
//! what a take holds once it stops, or why nothing was recorded. Also the presses that start
//! recording at once: PLAY or a key while REC is held.

use super::ease;
use super::model::Model;
use super::tape::{beats, clock, send, track, watch};
use super::types::{Control, Mode};
use reel_tape::TapeCmd;
use reel_tape::live::{COUNT_IN, PLAYING, STOPPED};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Rec,
    Armed,
    Info,
    Warn,
}

/// Large words over the display: `big` ones fill its middle, the others its top line.
#[derive(Clone, Debug, PartialEq)]
pub struct Banner {
    pub title: String,
    pub sub: String,
    pub tone: Tone,
    pub big: bool,
    /// One short line, leaving the reels and lanes in view.
    pub slim: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flash {
    pub banner: Banner,
    pub at: f64,
    pub hold: f64,
}

/// How long a confirmation stays, and a report of what a take holds.
pub const SHORT: f64 = 1.8;
pub const LONG: f64 = 8.0;

fn show(m: &mut Model, title: String, sub: String, tone: Tone, big: bool, hold: f64) {
    m.tape.flash = Some(Flash { banner: Banner { title, sub, tone, big, slim: false }, at: m.now, hold });
}

/// A short confirmation of a tape press on the display's top line.
pub fn flash(m: &mut Model, title: impl Into<String>) {
    let sub = m.status.clone();
    show(m, title.into(), sub, Tone::Info, false, SHORT);
}

/// Ends a short confirmation of a press on the tape, as a list opens over it.
pub(super) fn settle(m: &mut Model) {
    m.tape.flash = m.tape.flash.take().filter(|f| f.banner.big);
}

/// A large warning built from the status: a press that could not do its job.
pub fn warn(m: &mut Model, title: impl Into<String>, short: Option<&str>) {
    let sub = short.map_or_else(|| m.status.clone(), str::to_string);
    show(m, title.into(), sub, Tone::Warn, true, LONG);
}

/// The notice that stays up while click sync splits the output.
pub const SPLIT: &str = "CLICK SYNC: LEFT IS PULSES";

/// What the display shows now, if anything.
pub fn banner(m: &Model) -> Option<Banner> {
    let l = &m.tape.live;
    if let Some(k) = l.recording {
        let from = m.tape.rec_from.unwrap_or(l.head);
        let still = l.armed.is_some_and(|a| a.1) || l.state != PLAYING;
        let sub = if still {
            "reels still: turn blue to move the tape; STOP ends it".to_string()
        } else {
            let way = if l.reverse { " backwards (SHIFT was on at PLAY)" } else { "" };
            format!("{} on tape{way}; STOP ends it", clock((l.head - from).abs()))
        };
        let slim = m.mode == Mode::Tape;
        let word = if m.tape.resampling { "RESAMPLE" } else { "REC" };
        let title = if slim {
            format!("{word}  TRACK {}  {}", k + 1, clock((l.head - from).abs()))
        } else {
            format!("{word}  TRACK {}", k + 1)
        };
        return Some(Banner { title, sub, tone: Tone::Rec, big: false, slim });
    }
    if l.state == COUNT_IN {
        let n = if l.count == 0 { beats(m) as u32 } else { l.count };
        let way = if l.reverse { ", backwards" } else { "" };
        let sub = format!("count-in: track {} records after the clicks{way}", track_armed(m) + 1);
        return Some(Banner { title: n.to_string(), sub, tone: Tone::Armed, big: true, slim: false });
    }
    if let Some((k, _)) = l.armed.filter(|_| l.state == STOPPED) {
        let sub = match (m.tape.resampling, m.tape.count_in) {
            (true, _) => "press PLAY to resample everything heard onto it, in place of what is there",
            (_, true) => "press PLAY to record (after a count-in)",
            _ => "press PLAY to record",
        };
        let title = format!("ARMED - TRACK {}", k + 1);
        return Some(Banner { title, sub: sub.into(), tone: Tone::Armed, big: true, slim: false });
    }
    if let Some(b) = super::memories::banner(m) {
        return Some(b);
    }
    if let Some(f) = m.tape.flash.as_ref().filter(|f| m.now - f.at < f.hold) {
        return Some(f.banner.clone());
    }
    if m.tempo.click() && m.skin() != super::types::Skin::Studio {
        let green = super::types::Hue::Green.name();
        let sub = format!("not for headphones or speakers; to end it: TEMPO, then tap the {green} encoder");
        let title = SPLIT.into();
        return Some(Banner { title, sub, tone: Tone::Armed, big: false, slim: false });
    }
    if l.state == PLAYING && m.mode != Mode::Mixer {
        let sub = format!("REC records on track {} from here", track(m) + 1);
        let title = "PLAYING - NOT RECORDING".into();
        return Some(Banner { title, sub, tone: Tone::Info, big: false, slim: false });
    }
    None
}

fn track_armed(m: &Model) -> usize {
    m.tape.live.armed.map_or(track(m), |a| a.0)
}

/// Starts recording the armed track now, without a count-in: PLAY or a key while REC is held.
pub(super) fn record_now(m: &mut Model) {
    let Some((k, _)) = m.tape.live.armed else { return };
    let bpm = m.tempo.bpm as f32;
    send(m, TapeCmd::CountIn { beats: 0, bpm });
    send(m, TapeCmd::Play { reverse: false });
    send(m, TapeCmd::CountIn { beats: beats(m), bpm });
    watch(m, k);
    m.tape.wind = None;
    m.tape.wind_latched = false;
    m.tape.rec_again = false;
    m.tape.live.state = PLAYING;
    m.tape.live.recording = Some(k);
    m.tape.rec_from = Some(m.tape.live.head);
    started(m);
    m.status = format!("Recording track {} from {}: play; STOP ends it", k + 1, clock(m.tape.live.head));
}

/// The tape starts rolling: the counts of notes begin again.
pub(super) fn started(m: &mut Model) {
    m.tape.notes_recorded = 0;
    m.tape.notes_rolled = 0;
    m.tape.flash = None;
}

/// A key or MIDI note is about to sound.
pub(super) fn note(m: &mut Model) {
    if m.mode != Mode::Tape {
        m.tape.stop_latched = false;
    }
    let l = m.tape.live;
    if l.recording.is_some() {
        m.tape.notes_recorded += 1;
        return;
    }
    let armed = matches!(l.armed, Some((_, false))) && l.state == STOPPED;
    if armed && m.audio.is_ok() && (m.tape.rec_held || ease::on(m, ease::NOTE_STARTS)) {
        record_now(m);
        m.tape.notes_recorded += 1;
        return;
    }
    if l.state == PLAYING {
        m.tape.notes_rolled += 1;
    }
}

/// Why notes played onto the tape left it silent.
pub(super) fn silent_reason(m: &Model) -> String {
    let s = m.sound();
    let n = m.bank().selected() + 1;
    if m.tape.notes_recorded == 0 {
        return "no key was played and no input reached the tape".into();
    }
    if s.engine.samples() && s.sample.is_none() {
        return format!("sound {n} is a sampler with nothing sampled; keys 1-8 pick another sound");
    }
    if let Some(why) = super::intake::silent_reason(m) {
        return why;
    }
    if s.play.volume <= 0.0 && s.engine != reel_dsp::Kind::InputProcessor {
        return format!("sound {n}'s volume is 0 (SHIFT on its envelope screen)");
    }
    "the keys played made no sound".into()
}

/// A take was stored: the display says how long it is and what to do next, or why it is silent.
pub(super) fn committed(m: &mut Model, track: usize, len: i64, peak: f32) {
    let t = track + 1;
    if peak > 0.0 {
        let title = format!("RECORDED {}", clock(len as f64));
        let back = if m.mode == Mode::Tape || super::ease::on(m, super::ease::STOP_ARROWS) {
            "STOP then <<"
        } else {
            "TAPE then <<"
        };
        let sub = format!("on track {t}: {back} goes to the start, PLAY plays it; undo removes it");
        show(m, title, sub, Tone::Info, true, LONG);
    } else {
        let sub = m.status.clone();
        show(m, format!("TRACK {t}: ONLY SILENCE"), sub, Tone::Warn, true, LONG);
    }
}

/// A recording ended with nothing kept.
pub(super) fn nothing(m: &mut Model, track: usize) {
    let sub = m.status.clone();
    show(m, format!("NOTHING RECORDED ON TRACK {}", track + 1), sub, Tone::Warn, true, LONG);
}

/// STOP after the tape rolled with no track recording: says so when keys were played.
pub(super) fn stopped_unrecorded(m: &mut Model) {
    if m.tape.notes_rolled == 0 {
        return;
    }
    m.status = "Nothing was recorded: no track was armed. REC arms one, then PLAY records".into();
    let sub = "no track was armed: REC arms one, then PLAY records".to_string();
    show(m, "NOTHING RECORDED".into(), sub, Tone::Warn, true, LONG);
}

/// Keys whose press is the next step, pulsing.
pub fn pulsing(m: &Model) -> Vec<Control> {
    let l = &m.tape.live;
    if l.recording.is_some() {
        return vec![Control::Rec, Control::Stop];
    }
    if l.state == COUNT_IN {
        return vec![Control::Rec];
    }
    if l.armed.is_some() && l.state == STOPPED {
        return vec![Control::Rec, Control::Play];
    }
    if super::intake::wants_key(m) {
        return vec![Control::Sample];
    }
    Vec::new()
}
