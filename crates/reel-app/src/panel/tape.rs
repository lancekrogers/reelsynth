use super::model::Model;
use super::screens::Encoder;
use super::types::{Hue, Mode};
use reel_core::Command;
use reel_tape::live::{COUNT_IN, EDGE_END, LivePanel, PLAYING};
use reel_tape::{LoadReport, RATE, Tape, TapeCmd, TapeInfo, Tapes, WriterNote};
use std::path::PathBuf;
use std::rc::Rc;

/// Seconds of tape across the screen, chosen with the green encoder.
pub const ZOOMS: [f64; 8] = [2.0, 5.0, 10.0, 20.0, 40.0, 60.0, 120.0, 360.0];
/// Speeds SHIFT + violet steps through: two octaves down to two up by octaves, fifths and fourths.
pub const SPEED_STEPS: [f64; 9] = [0.25, 0.5, 0.667_42, 0.749_15, 1.0, 1.334_84, 1.498_31, 2.0, 4.0];
/// A press let go within this many seconds is a tap: break, reverse and wind stay on.
pub const TAP: f64 = 0.3;
/// Beats counted in before recording.
pub const COUNT_BEATS: u8 = 4;

/// What the callback last reported.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Live {
    pub head: f64,
    pub motion: f64,
    pub state: u8,
    pub reverse: bool,
    pub armed: Option<(usize, bool)>,
    pub recording: Option<usize>,
    pub count: u32,
    pub loop_in: Option<i64>,
    pub loop_out: Option<i64>,
    pub looping: bool,
    pub brk: bool,
    pub trick_reverse: bool,
    pub chop: bool,
    pub flushing: bool,
}

impl Live {
    pub fn rolling(&self) -> bool {
        self.state == PLAYING || self.state == COUNT_IN
    }
}

/// A recording in progress, for saying afterwards why it held nothing.
#[derive(Clone, Copy, Debug)]
struct Watch {
    track: usize,
    level: f32,
    lost: u64,
    edge: Option<u8>,
}

/// The tape as the panel holds it: the take lists, where they live, and the transport settings.
pub struct TapeState {
    pub tape: Tape,
    /// TAPE was tapped again in tape mode: the arrows undo and redo until another key.
    pub combo: bool,
    /// TAPE is held: the arrows undo and redo while it is.
    pub combo_held: bool,
    /// Where tapes are kept; none when the panel has no data folder.
    pub home: Option<PathBuf>,
    pub id: Option<String>,
    pub speed: f64,
    pub level: f32,
    pub zoom: usize,
    pub count_in: bool,
    pub live: Live,
    pub stop_down: bool,
    pub stop_latched: bool,
    pub brk_latched: bool,
    pub rev_latched: bool,
    pub chop_latched: bool,
    /// The recording armed or under way takes everything heard, in place of what is there.
    pub resampling: bool,
    /// The sound the lift buffer holds, if it is one.
    pub held: super::onto_tape::Held,
    /// SHIFT then TAPE was pressed: T1-T4 erase a track.
    pub erasing: bool,
    /// Why the recording in progress is not being kept, shown again when it stops.
    pub failed: Option<String>,
    /// Tapes the browser lists, read when it opens and after each change.
    pub listed: Vec<TapeInfo>,
    /// The tape whose erase waits for a second tap.
    pub erase_tape: Option<String>,
    /// How long the last tape switch took, in milliseconds.
    pub switch_ms: Option<f64>,
    /// The picture's left edge when the touch on it began, so a drag does not chase the head.
    pub touch_from: Option<f64>,
    pub(super) pressed: [Option<f64>; 8],
    pub(super) wind: Option<(i8, f64)>,
    pub(super) wind_latched: bool,
    /// REC is held down.
    pub rec_held: bool,
    /// REC was pressed again while armed and stopped: recording starts when it is let go,
    /// unless PLAY or a key used the hold.
    pub(super) rec_again: bool,
    /// A large word on the display about what just happened.
    pub flash: Option<super::record::Flash>,
    /// Where the recording in progress began, so the take is drawn as it grows.
    pub rec_from: Option<f64>,
    /// Notes played since the tape last started, while recording and while not.
    pub notes_recorded: u32,
    pub notes_rolled: u32,
    pub(super) stop_at: f64,
    watch: Option<Watch>,
    lost_seen: u64,
}

impl Default for TapeState {
    fn default() -> Self {
        TapeState {
            tape: Tape::new(Tape::default().capacity),
            combo: false,
            combo_held: false,
            home: None,
            id: None,
            speed: 1.0,
            level: 1.0,
            zoom: 3,
            count_in: true,
            live: Live::default(),
            stop_down: false,
            stop_latched: false,
            brk_latched: false,
            rev_latched: false,
            chop_latched: false,
            resampling: false,
            held: Default::default(),
            erasing: false,
            failed: None,
            listed: Vec::new(),
            erase_tape: None,
            switch_ms: None,
            touch_from: None,
            pressed: [None; 8],
            wind: None,
            wind_latched: false,
            rec_held: false,
            rec_again: false,
            flash: None,
            rec_from: None,
            notes_recorded: 0,
            notes_rolled: 0,
            stop_at: f64::NEG_INFINITY,
            watch: None,
            lost_seen: 0,
        }
    }
}

/// Tape time as m:ss.s.
pub fn clock(frames: f64) -> String {
    let t = (frames.max(0.0) / RATE as f64 * 10.0).round() as i64;
    format!("{}:{:02}.{}", t / 600, (t / 10) % 60, t % 10)
}

/// Steps of the tape counter's last field in a second.
const COUNTER_STEPS: i64 = 24;

/// The tape counter over the reels: minutes, seconds and 24ths of a second, as m:ss:ff.
pub fn counter(frames: f64) -> String {
    let t = (frames.max(0.0) / RATE as f64 * COUNTER_STEPS as f64).floor() as i64;
    let s = t / COUNTER_STEPS;
    format!("{}:{:02}:{:02}", s / 60, s % 60, t % COUNTER_STEPS)
}

pub fn percent(speed: f64) -> String {
    format!("{:.0}%", speed * 100.0)
}

impl TapeState {
    /// The track T1-T4 pick in tape mode, and the one REC records.
    /// A recording pass may still be on its way to the tape.
    pub fn writing(&self) -> bool {
        self.watch.is_some()
    }

    pub(super) fn watch_off(&mut self) {
        self.watch = None;
    }

    /// The track a recording is on, or is still being stored to.
    pub fn writing_track(&self) -> Option<usize> {
        self.watch.map(|w| w.track)
    }

    pub fn head(&self) -> i64 {
        self.live.head.round() as i64
    }

    /// End of the last take on any track.
    pub fn last_end(&self) -> i64 {
        (0..reel_tape::TRACKS).map(|t| self.tape.last_end(t)).max().unwrap_or(0)
    }

    pub fn undo_name(&self) -> Option<String> {
        let steps = self.tape.undo_steps();
        let n = steps.len() + self.tape.redo_steps().len();
        steps.last().map(|s| format!("Undo {}/{n}: {}", steps.len(), s.name))
    }

    pub fn redo_name(&self) -> Option<String> {
        let steps = self.tape.redo_steps();
        let done = self.tape.undo_steps().len();
        steps.last().map(|s| format!("Redo {}/{}: {}", done + 1, done + steps.len(), s.name))
    }
}

pub fn track(m: &Model) -> usize {
    m.pages[Mode::Tape.index()].min(3)
}

pub(super) fn link(m: &Model) -> Option<Rc<LivePanel>> {
    m.host.tape()
}

pub(super) fn send(m: &mut Model, c: TapeCmd) -> bool {
    m.send(Command::Tape(c))
}

/// Loads the tape the settings name, recovering any recording a crash left behind; returns what
/// the panel should say about it.
pub fn open(m: &mut Model) -> Option<String> {
    let dirs = m.dirs.clone()?;
    let home = dirs.data.join("tapes");
    m.tape.home = Some(home.clone());
    let id = m.settings.get("tape.current").map(str::to_string)?;
    if !home.is_dir() {
        return None;
    }
    let loaded = Tapes::open(&home).and_then(|t| t.load(&id));
    match loaded {
        Ok((mut tape, report)) => {
            let mut notes = recover(&mut tape, &report);
            match tape.remove_unused(&report) {
                Ok((0, _)) => {}
                Ok((n, bytes)) => notes.push(format!(
                    "Removed {n} unused audio file{} ({:.1} MB) a crash left behind; every take is kept",
                    if n == 1 { "" } else { "s" },
                    bytes as f64 / 1e6
                )),
                Err(e) => notes.push(format!("Unused audio could not be cleared: {e}")),
            }
            m.tape.live.head = tape.head.clamp(0.0, tape.capacity as f64);
            m.tape.tape = tape;
            m.tape.id = Some(id);
            (!notes.is_empty()).then(|| notes.join("; "))
        }
        Err(e) => Some(format!("The tape could not be opened ({e}); a new one starts when you record")),
    }
}

/// Puts back recordings a crash cut short; returns what to say about the load.
pub(super) fn recover(tape: &mut Tape, report: &LoadReport) -> Vec<String> {
    let mut notes = report.problems.clone();
    for p in &report.passes {
        match tape.recover(p) {
            Ok(Some((t, a, b))) => notes.push(format!(
                "Recovered {} of track {}, still recording when the app last stopped",
                clock((b - a) as f64),
                t + 1
            )),
            Ok(None) => {}
            Err(e) => {
                notes.push(format!("A recording cut short when the app last stopped could not be recovered: {e}"))
            }
        }
    }
    notes
}

/// Gives the tape a folder on disk before the first recording.
pub fn ensure_disk(m: &mut Model) -> Result<(), String> {
    if m.tape.tape.folder().is_some() {
        return Ok(());
    }
    let Some(home) = m.tape.home.clone() else {
        return Err("there is no data folder to keep the tape in".into());
    };
    let (id, mut tape) = Tapes::open(&home).and_then(|t| t.create(None)).map_err(|e| e.to_string())?;
    tape.style = m.tape.tape.style;
    if !m.tape.tape.name.is_empty() {
        tape.name = m.tape.tape.name.clone();
    }
    m.tape.tape = tape;
    m.settings.set("tape.current", Some(&id));
    m.tape.id = Some(id);
    m.changed();
    attach(m);
    Ok(())
}

/// Hands the tape and the transport settings to a newly opened output.
pub fn attach(m: &mut Model) {
    m.tape.watch_off();
    let Some(l) = link(m) else { return };
    let t = &m.tape.tape;
    l.set_tape(t.shared_store(), t.snapshot(), t.capacity, t.folder().map(|p| p.to_path_buf()));
    let (now, beats, style) = (super::memories::now(m), beats(m), m.tape.tape.style);
    let live = m.tape.live;
    for c in [
        TapeCmd::Speed(now.speed),
        TapeCmd::Level(now.level),
        TapeCmd::CountIn { beats, bpm: m.tempo.bpm as f32 },
        TapeCmd::Style(style),
    ] {
        send(m, c);
    }
    super::chop::attach(m);
    if let (Some(a), Some(b)) = (live.loop_in, live.loop_out) {
        send(m, TapeCmd::LoopSet { start: a, end: b });
        send(m, TapeCmd::LoopOn(live.looping));
    }
    l.seek(live.head);
}

pub(super) fn beats(m: &Model) -> u8 {
    if m.tape.count_in { COUNT_BEATS } else { 0 }
}

/// Keeps where the head is in the tape's file, for the next start.
pub(super) fn keep_head(m: &mut Model) {
    if m.tape.tape.folder().is_some() && m.tape.tape.head != m.tape.live.head {
        m.tape.tape.head = m.tape.live.head;
        if let Err(e) = m.tape.tape.save() {
            m.status = format!("The tape was not saved: {e}");
        }
    }
}

/// After an edit or undo: the callback gets the new take lists and the tape is saved.
pub(super) fn tracks_changed(m: &mut Model) -> bool {
    m.tape.tape.head = m.tape.live.head;
    if let Some(l) = link(m) {
        l.set_tracks(m.tape.tape.snapshot());
    }
    if m.tape.tape.folder().is_some()
        && let Err(e) = m.tape.tape.save()
    {
        m.status = format!("The tape was not saved: {e}");
        return false;
    }
    true
}

pub(super) fn watch(m: &mut Model, track: usize) {
    let lost = link(m).map_or(0, |l| l.status.lost());
    m.tape.watch = Some(Watch { track, level: super::memories::now(m).level, lost, edge: None });
}

/// Reads what the callback and the writer report.
pub fn tick(m: &mut Model) {
    let left = m.host.leftover_notes();
    if !left.is_empty() {
        m.tape.live.recording = None;
        m.tape.live.armed = None;
        m.tape.live.flushing = false;
        for n in left {
            note(m, n);
        }
    }
    super::onto_tape::look(m);
    let Some(l) = link(m) else { return };
    let st = &l.status;
    let (loop_in, loop_out, looping) = st.loop_points();
    m.tape.live = Live {
        head: st.head(),
        motion: st.motion(),
        state: st.state(),
        reverse: st.reverse(),
        armed: st.armed(),
        recording: st.recording(),
        count: st.count_in(),
        loop_in,
        loop_out,
        looping,
        brk: st.breaking(),
        trick_reverse: st.trick_reverse(),
        chop: st.chopping(),
        flushing: st.flushing(),
    };
    match (m.tape.live.recording, m.tape.rec_from) {
        (Some(_), None) => m.tape.rec_from = Some(m.tape.live.head),
        (None, Some(_)) => m.tape.rec_from = None,
        _ => {}
    }
    if let Some(e) = st.take_edge() {
        if let Some(w) = m.tape.watch.as_mut() {
            w.edge = Some(e);
        }
        m.status = if e == EDGE_END { "The tape is at its end".into() } else { "The tape is at its start".into() };
    }
    let lost = st.lost();
    if lost > m.tape.lost_seen {
        let ms = (lost - m.tape.lost_seen) as f64 * 1000.0 / RATE as f64;
        m.tape.lost_seen = lost;
        m.status = format!("{ms:.0} ms of the recording were lost: the disk could not keep up");
    }
    for f in st.take_faults() {
        m.status = format!("Tape audio could not be read and plays as silence: {}", f.message);
    }
    for n in l.notes() {
        note(m, n);
    }
}

fn note(m: &mut Model, n: WriterNote) {
    let w = m.tape.watch;
    match n {
        WriterNote::Committed { track, start, end, chunk, peak, pass, replaced, .. } => {
            let what = if replaced { "resample onto" } else { "record" };
            m.tape.tape.adopt_as(what, track, start, end, chunk);
            let name = if replaced { "resampled".into() } else { m.sound().name.clone() };
            let saved = tracks_changed(m);
            let unsaved = (!saved).then(|| m.status.clone());
            if saved && m.tape.tape.folder().is_some() {
                let _ = std::fs::remove_file(&pass);
            }
            let t = track + 1;
            let len = clock((end - start) as f64);
            let lost = link(m).map_or(0, |l| l.status.lost());
            let edge = w.and_then(|w| w.edge);
            m.status = if replaced && peak <= 0.0 {
                format!("Track {t} took {len} of silence: nothing was heard from the master out")
            } else if let Some(e) = edge.filter(|_| peak <= 0.0 && end - start < RATE as i64 / 10) {
                let at = if e == EDGE_END { "end" } else { "start" };
                format!("Track {t} recorded almost nothing: the tape was already at its {at}. Move the head first")
            } else if peak <= 0.0 && w.is_some_and(|w| w.level <= 0.0) {
                format!("Track {t} recorded {len} of silence: the record level is 0 (orange encoder)")
            } else if peak <= 0.0 {
                format!("Track {t} recorded {len} of silence: {}", super::record::silent_reason(m))
            } else if w.is_some_and(|w| lost > w.lost) {
                let ms = (lost - w.map_or(0, |w| w.lost)) as f64 * 1000.0 / RATE as f64;
                format!("Track {t} recorded {len}, but {ms:.0} ms were lost: the disk could not keep up")
            } else if let Some(e) = w.and_then(|w| w.edge) {
                let at = if e == EDGE_END { "end" } else { "start" };
                format!("Track {t} recorded {len}; recording stopped at the {at} of the tape")
            } else if replaced {
                format!("Resampled {len} onto track {t} at {}", clock(start as f64))
            } else {
                format!("Track {t} recorded {len} at {}", clock(start as f64))
            };
            if let Some(why) = unsaved {
                m.status = format!("{}; {why} (the recording is kept for the next start)", m.status);
            }
            if peak > 0.0 {
                super::mixer::recorded(m, track, &name);
            }
            super::record::committed(m, track, end - start, peak);
            if let Some(w) = m.tape.watch.as_mut() {
                w.lost = lost;
                w.edge = None;
            }
        }
        WriterNote::Empty { track } => {
            let t = track + 1;
            m.status = match w.and_then(|w| w.edge) {
                Some(e) => {
                    let at = if e == EDGE_END { "end" } else { "start" };
                    format!("Nothing recorded on track {t}: the tape was already at its {at}. Move the head first")
                }
                None => format!(
                    "Nothing recorded on track {t}: the tape did not move. PLAY rolls it; with SHIFT then REC, turn blue"
                ),
            };
            super::record::nothing(m, track);
        }
        WriterNote::Failed { track, error, .. } => {
            let text = format!("Track {} was not recorded: {error}", track + 1);
            m.status = text.clone();
            m.tape.failed = Some(text);
            super::record::nothing(m, track);
        }
        WriterNote::Ended { .. } => m.tape.watch = None,
    }
}

/// The tape's speed: the one set, or the MIDI clock's while it follows that.
pub(super) fn speed_now(m: &Model) -> f64 {
    let heard = link(m).filter(|_| m.tempo.leads_tape()).map(|l| l.status.speed());
    heard.filter(|s| *s > 0.0).unwrap_or_else(|| super::memories::now(m).speed)
}

/// The line under the display: where the tape is, how fast, the loop, and what records.
pub fn readout(m: &Model) -> String {
    let t = &m.tape;
    let l = &t.live;
    let mut parts = vec![clock(l.head)];
    parts.push(match (l.recording, l.state, l.armed) {
        (Some(k), _, _) => format!("RECORDING T{}", k + 1),
        (_, COUNT_IN, _) => format!("count-in {}", l.count),
        (_, PLAYING, _) if l.reverse != l.trick_reverse => "playing backwards".into(),
        (_, PLAYING, Some((k, _))) => format!("playing, T{} armed", k + 1),
        (_, PLAYING, None) => "playing".into(),
        (_, _, Some((k, _))) => format!("stopped, T{} armed", k + 1),
        _ if t.wind.is_some() => "winding".into(),
        _ => "stopped".into(),
    });
    parts.push(format!("speed {}", percent(speed_now(m))));
    if let (Some(a), Some(b)) = (l.loop_in, l.loop_out) {
        parts.push(format!("loop {}-{} {}", clock(a as f64), clock(b as f64), if l.looping { "on" } else { "off" }));
    } else if let Some(a) = l.loop_in {
        parts.push(format!("loop in {}", clock(a as f64)));
    }
    if l.brk {
        parts.push("break".into());
    }
    if l.chop {
        parts.push(format!("chop {}", super::chop::name(m)));
    }
    if m.tempo.click() {
        parts.insert(0, "CLICK SYNC".into());
    }
    if let Some(md) = super::mixdown::readout(m) {
        parts.insert(0, md);
    }
    parts.join("  ")
}

fn point(p: Option<i64>) -> String {
    p.map_or("not set".into(), |p| clock(p as f64))
}

/// The four encoders in tape mode.
pub fn encoders(m: &Model, shift: bool) -> [Encoder; 4] {
    let t = &m.tape;
    let super::memories::Settled { level, .. } = super::memories::now(m);
    let speed = speed_now(m);
    let rows = [
        (("scrub", clock(t.live.head)), ("slide take", format!("track {}", track(m) + 1))),
        (("loop out", point(t.live.loop_out)), ("loop in", point(t.live.loop_in))),
        (("speed", percent(speed)), ("speed steps", percent(speed))),
        (("record level", format!("{:.0}%", level * 100.0)), ("record level", format!("{:.0}%", level * 100.0))),
    ];
    let helps = [
        "moves the tape; with SHIFT it slides the take under the head",
        "where the loop ends; with SHIFT where it starts; tap it to show more or less tape",
        "tape speed and pitch, a quarter semitone a step; with SHIFT: octaves, fifths and fourths",
        "how loud the keys go onto the tape (heard at this level while a track is armed)",
    ];
    let positions = [
        (t.live.head / t.tape.capacity.max(1) as f64) as f32,
        t.live.loop_out.map_or(0.0, |p| p as f64 / t.tape.capacity.max(1) as f64) as f32,
        ((speed.log2() + 2.0) / 4.0) as f32,
        level,
    ];
    std::array::from_fn(|i| {
        let (main, alt) = rows[i].clone();
        let (now, other) = if shift && i != 3 { (alt, main) } else { (main, alt) };
        Encoder {
            hue: Hue::ALL[i],
            name: now.0.into(),
            value: now.1,
            position: positions[i].clamp(0.0, 1.0),
            other: (i < 3).then(|| (other.0.into(), other.1)),
            dead: false,
            help: helps[i].into(),
        }
    })
}

/// The coach line while the tape records, counts in or waits armed, in any mode; and the tape
/// mode's next step.
pub fn coach(m: &Model) -> Option<String> {
    let l = &m.tape.live;
    if let Some(k) = m.tape.writing_track().filter(|_| l.flushing || l.recording.is_none() && !l.rolling()) {
        return Some(format!("Storing the recording on track {}; edits on it wait a moment", k + 1));
    }
    if let Some(k) = l.recording.filter(|_| m.tape.resampling) {
        return Some(format!("Track {} takes everything heard: play along or just listen; STOP ends it", k + 1));
    }
    if let Some(k) = l.recording {
        return Some(if l.armed.is_some_and(|a| a.1) || l.state != PLAYING {
            format!("Recording track {} with the reels still: turn blue to move the tape; STOP ends", k + 1)
        } else {
            format!("Recording track {}: play the keys; STOP or REC ends it", k + 1)
        });
    }
    if l.state == COUNT_IN {
        return Some(match l.count {
            0 => "Count-in: four clicks, then recording starts".into(),
            n => format!("Count-in: recording starts after {n} more clicks"),
        });
    }
    if let Some((k, _)) = l.armed {
        let over = match (super::tape_keys::overdub_note(m, k).is_empty(), m.tape.resampling) {
            (true, _) => "",
            (_, true) => " to resample (takes the place of what is there)",
            _ => " (adds to what is there)",
        };
        let again = if super::ease::on(m, super::ease::REC_AGAIN) { "PLAY or REC again" } else { "PLAY" };
        return Some(format!("Track {} armed{over}: press {again} to record; STOP disarms", k + 1));
    }
    if let Some(f) = m.tape.flash.as_ref().filter(|f| f.banner.big && m.now - f.at < f.hold) {
        if f.banner.sub != m.status {
            return Some(f.banner.sub.clone());
        }
        return Some(if m.audio.is_err() {
            "Next: MENU, then Settings, chooses a sound output".into()
        } else {
            format!("Next: REC arms track {}, then PLAY records what you play", track(m) + 1)
        });
    }

    if m.tape.erasing {
        return Some("Erase: press T1-T4 to erase that track (undo brings it back); BACK cancels".into());
    }
    if m.mode.has_sounds() && l.state == PLAYING && m.tape.notes_rolled > 0 {
        return Some(format!("Playing the tape, not recording: REC records on track {} from here", track(m) + 1));
    }
    if m.mode != Mode::Tape {
        return None;
    }
    if let Some(line) = super::memories::coach(m) {
        return Some(line);
    }
    if l.state == PLAYING && m.tape.wind.is_none() && m.tape.tape.tracks.iter().all(|t| t.takes.is_empty()) {
        return Some(format!("Playing, not recording: REC records on track {} from here", track(m) + 1));
    }
    let t = track(m) + 1;
    if m.tape.stop_latched {
        return Some("STOP pressed: << goes to the start, >> to the end of the last take".into());
    }
    let empty = (0..4).all(|k| m.tape.tape.tracks[k].takes.is_empty());
    Some(if empty {
        format!("REC (or R) arms track {t}, then PLAY (or Space) records what you play")
    } else if l.rolling() {
        "Keys 1 and 2 set loop in and out, 3 loops; 4 breaks, 5 reverses, 6 chops; 7 and 8 are memories".into()
    } else if m.tape.head() >= m.tape.last_end() {
        "The head is past the takes: STOP then << goes to the start, then PLAY to listen".into()
    } else if m.tape.tape.tracks[t - 1].takes.is_empty() {
        format!("REC records on track {t}; for another sound press SYNTH or DRUM, then a key 1-8")
    } else {
        format!("PLAY plays the tape; T1-T4 pick a track; REC adds to track {t}")
    })
}

/// The tape picture: the takes of each track around the head.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TapeView {
    /// Takes of each track as fractions of the screen's width, and whether the head is on it.
    pub lanes: [Vec<(f32, f32, bool)>; 4],
    pub head: f32,
    pub loop_span: Option<(f32, f32, bool)>,
    pub selected: usize,
    pub recording: Option<usize>,
    pub armed: Option<usize>,
    /// The time at the head, as the counter over the reels shows it.
    pub counter: String,
    /// The tape is running, and which way.
    pub rolling: bool,
    pub reverse: bool,
    /// What the lift buffer holds, in words.
    pub lifted: String,
    /// The beat markers as fractions of the width, and whether a bar starts at each.
    pub marks: Vec<(f32, bool)>,
    /// Seconds into the tape, and how much of it is wound onto the right reel (0 to 1).
    pub seconds: f32,
    pub wound: f32,
    /// The take being recorded, from where it began to the head: its track and both ends.
    pub growing: Option<(usize, f32, f32)>,
}

pub fn picture(m: &Model) -> TapeView {
    let t = &m.tape;
    let span = ZOOMS[t.zoom] * RATE as f64;
    let start = view_start(m);
    let frac = |p: f64| ((p - start) / span) as f32;
    let lanes = std::array::from_fn(|k| {
        t.tape.tracks[k]
            .takes
            .iter()
            .filter(|tk| (tk.end() as f64) > start && (tk.start as f64) < start + span)
            .map(|tk| (frac(tk.start as f64).max(0.0), frac(tk.end() as f64).min(1.0), tk.contains(t.head())))
            .collect()
    });
    let l = &t.live;
    TapeView {
        lanes,
        head: frac(l.head),
        loop_span: match (l.loop_in, l.loop_out) {
            (Some(a), Some(b)) => Some((frac(a as f64), frac(b as f64), l.looping)),
            _ => None,
        },
        selected: track(m),
        recording: l.recording,
        armed: l.armed.map(|a| a.0),
        counter: counter(l.head),
        rolling: l.rolling(),
        reverse: l.reverse,
        lifted: super::onto_tape::words(m),
        marks: super::grid::marks(m, start, span),
        seconds: (l.head / RATE as f64) as f32,
        wound: (l.head / t.tape.capacity.max(1) as f64).clamp(0.0, 1.0) as f32,
        growing: match (l.recording, t.rec_from) {
            (Some(k), Some(a)) => Some((k, frac(a.min(l.head)), frac(a.max(l.head)))),
            _ => None,
        },
    }
}

/// The lift buffer by where it came from and how long it is.
pub fn lifted_words(tape: &Tape) -> String {
    match tape.lifted() {
        None => "lift buffer empty".into(),
        Some(l) if l.several_tracks() => format!("lifted: {} tracks, {}", l.tracks().len(), clock(l.len as f64)),
        Some(l) => format!("lifted: from track {}, {}", l.parts[0].track + 1, clock(l.len as f64)),
    }
}

/// The tape position at the picture's left edge.
pub fn view_start(m: &Model) -> f64 {
    (m.tape.live.head - ZOOMS[m.tape.zoom] * RATE as f64 / 4.0).max(0.0)
}

/// Where a touch at `at` (0 to 1 across a picture starting at `start`) is on the tape.
pub fn touch_position(m: &Model, start: f64, at: f32) -> f64 {
    let span = ZOOMS[m.tape.zoom] * RATE as f64;
    (start + at.clamp(0.0, 1.0) as f64 * span).min(m.tape.tape.capacity as f64)
}
