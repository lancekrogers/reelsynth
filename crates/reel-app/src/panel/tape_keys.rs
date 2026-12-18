use super::model::Model;
use super::record::{self, flash};
use super::tape::{self, SPEED_STEPS, TAP, ZOOMS, clock, link, percent, send, track, tracks_changed, watch};
use super::types::{Control, Mode};
use reel_tape::live::{COUNT_IN, PLAYING, STOPPED};
use reel_tape::{MAX_SPEED, MIN_LOOP, MIN_SPEED, RATE, TapeCmd};

const NO_OUTPUT: &str = "no sound output is open; MENU, then Settings, chooses one";

/// REC, PLAY, STOP, the edit buttons, jumps, undo and redo.
pub(super) fn press(m: &mut Model, c: Control, shift: bool) {
    if !matches!(c, Control::Stop | Control::OctaveDown | Control::OctaveUp) {
        m.tape.stop_latched = false;
    }
    match c {
        Control::Rec => {
            m.tape.rec_held = true;
            rec(m, false);
        }
        Control::Play => play(m, shift),
        Control::Stop if shift => super::grid::next(m),
        Control::Stop => stop(m),
        Control::Lift | Control::Drop | Control::Split => edit(m, c, shift),
        Control::ToStart => jump(m, false),
        Control::ToEnd => jump(m, true),
        Control::Undo => undo(m, false),
        Control::Redo => undo(m, true),
        _ => {}
    }
}

pub(super) fn release(m: &mut Model, c: Control) {
    match c {
        Control::Rec => {
            m.tape.rec_held = false;
            if std::mem::take(&mut m.tape.rec_again) && m.tape.live.armed.is_some() {
                play(m, false);
            }
        }
        Control::Stop => m.tape.stop_down = false,
        Control::OctaveDown | Control::OctaveUp => {
            if let Some((_, at)) = m.tape.wind
                && !m.tape.wind_latched
            {
                if m.now - at < TAP {
                    m.tape.wind_latched = true;
                    m.status = "Winding on: tap << or >> again, or STOP, to stop".into();
                } else {
                    stop_wind(m);
                }
            }
        }
        Control::Sound(i @ (6 | 7)) => super::memories::release(m, i - super::memories::FIRST_KEY),
        Control::Sound(i @ 3..=5) => {
            if let Some(at) = m.tape.pressed[i].take() {
                if m.now - at < TAP {
                    let what = ["Break", "Reverse", "Chop"][i - 3];
                    *latch(m, i) = true;
                    m.status = format!("{what} stays on; tap key {} again to end it", i + 1);
                } else {
                    trick_off(m, i);
                }
            }
        }
        _ => {}
    }
}

/// Whether key 4, 5 or 6 was tapped to stay on.
fn latch(m: &mut Model, i: usize) -> &mut bool {
    match i {
        3 => &mut m.tape.brk_latched,
        4 => &mut m.tape.rev_latched,
        _ => &mut m.tape.chop_latched,
    }
}

fn trick_off(m: &mut Model, i: usize) {
    *latch(m, i) = false;
    match i {
        3 => {
            send(m, TapeCmd::Break(false));
            m.status = "Break off: the tape is heard again, in time".into();
        }
        4 => {
            send(m, TapeCmd::Reverse(false));
            m.status = "Reverse off".into();
        }
        _ => super::chop::off(m),
    }
}

/// Held tricks and winding end when the window loses the keys.
pub(super) fn release_all(m: &mut Model) {
    for i in 3..6 {
        if m.tape.pressed[i].take().is_some() {
            trick_off(m, i);
        }
    }
    m.tape.stop_down = false;
    m.tape.rec_held = false;
    m.tape.rec_again = false;
    if m.tape.wind.is_some() && !m.tape.wind_latched {
        stop_wind(m);
    }
}

fn stop_wind(m: &mut Model) {
    m.tape.wind = None;
    m.tape.wind_latched = false;
    send(m, TapeCmd::Wind(0));
    m.status = format!("Tape at {}", clock(m.tape.live.head));
}

/// SHIFT then REC arms like REC alone, as on the hardware; the reels-still recording is a MENU row.
pub(super) fn rec_still(m: &mut Model) {
    rec(m, true);
}

fn rec(m: &mut Model, shift: bool) {
    if let Err(why) = &m.audio {
        m.status = format!("Cannot record: {why}; {NO_OUTPUT}");
        record::warn(m, "NO SOUND OUTPUT", Some("no sound output is open: MENU, then Settings"));
        return;
    }
    let l = m.tape.live;
    if l.flushing {
        m.status = "The recording is being stored: press REC again in a moment".into();
        return;
    }
    if l.state == COUNT_IN {
        send(m, TapeCmd::Stop);
        m.tape.live.state = STOPPED;
        m.tape.live.armed = None;
        m.tape.watch_off();
        m.status = "Count-in cancelled: nothing will record".into();
        flash(m, "COUNT-IN CANCELLED");
        return;
    }
    if let Some(k) = l.recording {
        send(m, TapeCmd::Arm { track: k, still: false });
        m.tape.live.recording = None;
        m.status = if l.state == PLAYING {
            format!("Recording on track {} ends; the tape plays on", k + 1)
        } else {
            format!("Recording on track {} ends", k + 1)
        };
        flash(m, "RECORDING ENDS");
        return;
    }
    if shift || l.armed.is_none() {
        arm_for(m, shift, false);
        return;
    }
    if super::ease::on(m, super::ease::REC_AGAIN) {
        m.tape.rec_again = true;
        m.status = "REC again: recording starts as you let go of it".into();
        return;
    }
    let t = track(m);
    send(m, TapeCmd::Arm { track: t, still: false });
    m.tape.live.armed = None;
    m.status = "Disarmed: nothing will record".into();
    flash(m, "DISARMED");
}

/// Arms the track picked, or records on it at once while the tape plays. With `heard` the
/// recording takes everything heard, in place of what is on the track.
pub(super) fn arm(m: &mut Model, heard: bool) {
    if let Err(why) = &m.audio {
        m.status = format!("Cannot record: {why}; {NO_OUTPUT}");
        record::warn(m, "NO SOUND OUTPUT", Some("no sound output is open: MENU, then Settings"));
        return;
    }
    arm_for(m, false, heard);
}

fn arm_for(m: &mut Model, still: bool, heard: bool) {
    if let Err(e) = tape::ensure_disk(m) {
        m.status = format!("Cannot record: {e}");
        record::warn(m, "CANNOT RECORD", None);
        return;
    }
    m.tape.failed = None;
    m.tape.resampling = heard;
    send(m, TapeCmd::Heard(heard));
    let l = m.tape.live;
    let t = track(m);
    let quiet = if heard {
        ""
    } else if super::memories::now(m).level <= 0.0 {
        "; the record level is 0, so turn the orange encoder up"
    } else {
        ""
    };
    if still {
        send(m, TapeCmd::Arm { track: t, still: true });
        watch(m, t);
        m.tape.live.recording = Some(t);
        m.tape.live.armed = Some((t, true));
        m.status = format!("Recording track {} with the reels still: turn blue to move the tape{quiet}", t + 1);
        return;
    }
    if l.state == PLAYING {
        send(m, TapeCmd::Arm { track: t, still: false });
        watch(m, t);
        m.tape.live.recording = Some(t);
        m.tape.notes_recorded = 0;
        let over = overdub_note(m, t);
        let what = if heard { "Resampling everything heard onto" } else { "Recording" };
        m.status = format!("{what} track {} from {}{over}{quiet}", t + 1, clock(l.head));
        return;
    }
    send(m, TapeCmd::Arm { track: t, still: false });
    m.tape.live.armed = Some((t, false));
    let start = if m.tape.count_in { "after a count-in of four clicks" } else { "at once" };
    let over = overdub_note(m, t);
    let what = if heard { "resampling" } else { "recording" };
    m.status = format!("Track {} armed: PLAY starts {what} {start}{over}{quiet}", t + 1);
}

fn play(m: &mut Model, shift: bool) {
    if let Err(why) = &m.audio {
        m.status = format!("Cannot play the tape: {why}; {NO_OUTPUT}");
        record::warn(m, "NO SOUND OUTPUT", Some("no sound output is open: MENU, then Settings"));
        return;
    }
    let l = m.tape.live;
    m.tape.rec_again = false;
    if l.rolling() && !shift {
        stop(m);
        return;
    }
    if m.tape.rec_held && !shift && matches!(l.armed, Some((_, false))) && l.state == STOPPED {
        record::record_now(m);
        return;
    }
    m.tape.wind = None;
    m.tape.wind_latched = false;
    record::started(m);
    send(m, TapeCmd::Play { reverse: shift });
    let way = if shift { " backwards" } else { "" };
    match l.armed {
        Some((k, false)) if l.state == STOPPED => {
            watch(m, k);
            if m.tape.count_in {
                m.tape.live.state = COUNT_IN;
                m.status = format!("Counting in, then recording track {}{way}", k + 1);
            } else {
                m.tape.live.state = PLAYING;
                m.tape.live.recording = Some(k);
                m.status = format!("Recording track {}{way}", k + 1);
            }
        }
        _ => {
            m.tape.live.state = PLAYING;
            m.status = format!("Playing{way} from {}", clock(l.head));
            flash(m, format!("PLAYING{}", way.to_uppercase()));
        }
    }
}

fn stop(m: &mut Model) {
    m.tape.stop_down = true;
    m.tape.stop_at = m.now;
    let l = m.tape.live;
    if l.rolling() || l.recording.is_some() || l.armed.is_some() || m.tape.wind.is_some() {
        send(m, TapeCmd::Stop);
        if l.state == COUNT_IN {
            m.tape.watch_off();
        }
        m.tape.wind = None;
        m.tape.wind_latched = false;
        m.tape.live.state = STOPPED;
        m.tape.live.armed = None;
        m.tape.live.flushing |= l.recording.is_some();
        m.tape.live.recording = None;
        m.tape.stop_latched = true;
        m.status = match m.tape.failed.take() {
            Some(why) => why,
            None => format!("Stopped at {}; << now goes to the start", clock(l.head)),
        };
        if l.recording.is_some() {
            m.tape.flash = None;
        } else if l.state == PLAYING {
            flash(m, "STOPPED");
            record::stopped_unrecorded(m);
        } else if l.armed.is_some() && l.state != COUNT_IN {
            flash(m, "DISARMED");
        } else {
            flash(m, "STOPPED");
        }
        return;
    }
    m.tape.stop_latched = true;
    m.status = "STOP: now << goes to the start, >> to the end of the last take".into();
}

fn jump(m: &mut Model, end: bool) {
    m.tape.stop_latched = false;
    let to = if end { m.tape.last_end() } else { 0 } as f64;
    if let Some(l) = link(m) {
        l.seek(to);
    }
    m.tape.live.head = to;
    m.status =
        if end { format!("At the end of the last take, {}", clock(to)) } else { "At the start of the tape".into() };
    flash(m, if end { "AT THE END" } else { "AT THE START" });
}

/// STOP is held, or was just pressed with its setting on: the arrows jump in any mode.
pub(super) fn stop_jump(m: &Model) -> bool {
    m.tape.stop_down
        || m.tape.stop_latched && m.now - m.tape.stop_at < 3.0 && super::ease::on(m, super::ease::STOP_ARROWS)
}

/// << and >> in tape mode: wind while held (a tap keeps winding), jump after STOP; with SHIFT
/// move the loop, or go from beat marker to beat marker.
pub(super) fn arrow(m: &mut Model, dir: i8, shift: bool) {
    let step = shift && m.mode == Mode::Tape;
    if (m.tape.stop_down || m.tape.stop_latched) && !step {
        jump(m, dir > 0);
        return;
    }
    let l = m.tape.live;
    if shift {
        match (l.loop_in, l.loop_out, l.looping) {
            (Some(a), Some(b), true) => {
                let d = dir as i64 * (b - a);
                send(m, TapeCmd::LoopMove(d));
                let cap = m.tape.tape.capacity;
                let d = d.clamp(-a, cap - b);
                m.status = format!("Loop moved to {}-{}", clock((a + d) as f64), clock((b + d) as f64));
            }
            _ => super::grid::jump(m, dir),
        }
        return;
    }
    if l.recording.is_some() {
        m.status = "Rewind and forward wait until the recording stops".into();
        return;
    }
    if m.tape.wind.is_some() {
        stop_wind(m);
        return;
    }
    send(m, TapeCmd::Wind(dir));
    m.tape.wind = Some((dir, m.now));
    m.tape.wind_latched = false;
    m.status = if dir < 0 { "Rewinding" } else { "Winding forward" }.to_string() + " (a tap keeps it going)";
    flash(m, if dir < 0 { "REWIND" } else { "FORWARD" });
}

/// Keys 1-8 in tape mode.
pub(super) fn trick(m: &mut Model, i: usize, shift: bool) {
    if i >= super::memories::FIRST_KEY {
        super::memories::press(m, i - super::memories::FIRST_KEY, shift);
        return;
    }
    if i == 5 && shift {
        super::chop::next(m);
        return;
    }
    trick_press(m, i, shift);
    let l = m.tape.live;
    let word = match i {
        0 => "LOOP IN".into(),
        1 => "LOOP OUT".into(),
        2 if l.looping => "LOOP ON".into(),
        2 => "LOOP OFF".into(),
        3 => if l.brk || m.tape.pressed[3].is_some() { "BREAK" } else { "BREAK OFF" }.to_string(),
        4 => if m.tape.pressed[4].is_some() { "REVERSE" } else { "REVERSE OFF" }.to_string(),
        _ if m.tape.pressed[5].is_some() => format!("CHOP {}", super::chop::name(m)),
        _ => "CHOP OFF".into(),
    };
    flash(m, word);
}

fn trick_press(m: &mut Model, i: usize, shift: bool) {
    let l = m.tape.live;
    let head = l.head;
    match i {
        0 => {
            send(m, TapeCmd::LoopIn);
            m.tape.live.loop_in = Some(head.round() as i64);
            m.status = format!("Loop in at {}; key 2 sets loop out", clock(head));
        }
        1 => {
            send(m, TapeCmd::LoopOut);
            m.tape.live.loop_out = Some(head.round() as i64);
            m.status = match l.loop_in {
                Some(a) if (head - a as f64).abs() >= MIN_LOOP as f64 => {
                    format!("Loop out at {}; key 3 turns the loop on", clock(head))
                }
                Some(_) => "Loop out set, but the loop is shorter than 50 ms; move and set it again".into(),
                None => format!("Loop out at {}; key 1 sets loop in", clock(head)),
            };
        }
        2 if shift => loop_take(m),
        2 => {
            let len = match (l.loop_in, l.loop_out) {
                (Some(a), Some(b)) => (b - a).abs(),
                _ => 0,
            };
            if len < MIN_LOOP {
                m.status = "Set loop in (key 1) and loop out (key 2) first, at least 50 ms apart".into();
                return;
            }
            send(m, TapeCmd::LoopOn(!l.looping));
            m.tape.live.looping = !l.looping;
            m.status = if l.looping { "Loop off".into() } else { "Loop on: the tape plays between the points".into() };
        }
        _ => {
            if *latch(m, i) {
                trick_off(m, i);
                return;
            }
            m.tape.pressed[i] = Some(m.now);
            if i == 3 {
                send(m, TapeCmd::Break(true));
                m.status = "Break: the tape runs on silently, in time (hold, or tap to keep it)".into();
            } else if i == 4 {
                send(m, TapeCmd::Reverse(true));
                m.status = "Reverse: the tape plays the other way (hold, or tap to keep it)".into();
            } else {
                super::chop::on(m);
            }
        }
    }
}

fn loop_take(m: &mut Model) {
    let t = track(m);
    let head = m.tape.head();
    let tr = &m.tape.tape.tracks[t];
    let Some(k) = tr.index_at(head) else {
        m.status = format!("No take under the head on track {} to loop", t + 1);
        return;
    };
    let take = tr.takes[k];
    if take.len < MIN_LOOP {
        m.status = "That take is shorter than 50 ms, too short to loop".into();
        return;
    }
    send(m, TapeCmd::LoopSet { start: take.start, end: take.end() });
    m.tape.live.loop_in = Some(take.start);
    m.tape.live.loop_out = Some(take.end());
    m.tape.live.looping = true;
    m.status =
        format!("Looping the take on track {}: {}-{}", t + 1, clock(take.start as f64), clock(take.end() as f64));
}

fn recording_here(m: &mut Model, t: usize) -> bool {
    if m.tape.live.recording == Some(t) {
        m.status = format!("Track {} is recording: stop first", t + 1);
        return true;
    }
    if m.tape.writing_track() == Some(t) {
        m.status = format!("Track {} is still being stored: try again in a moment", t + 1);
        return true;
    }
    false
}

fn edit(m: &mut Model, c: Control, shift: bool) {
    if m.mode != Mode::Tape {
        m.status = format!("{} works in TAPE mode: press TAPE (F7) first", c.label());
        return;
    }
    let t = track(m);
    let every =
        shift && c != Control::Split || c == Control::Drop && m.tape.tape.lifted().is_some_and(|l| l.several_tracks());
    if let Some(k) = m.tape.live.recording.or(m.tape.writing_track()).filter(|_| every) {
        m.status = format!("Track {} is recording or still being stored: stop first, then a moment", k + 1);
        return;
    }
    if recording_here(m, t) {
        return;
    }
    let head = m.tape.head();
    let n = t + 1;
    let l = m.tape.live;
    let region = match (l.looping, l.loop_in, l.loop_out) {
        (true, Some(a), Some(b)) if c == Control::Lift => Some((a, b)),
        _ => None,
    };
    let sound = m.tape.held.sound.as_ref().map(|s| s.name.clone());
    let merged = (c == Control::Drop && shift).then(|| super::onto_tape::merge_drop(m, t, head));
    let tp = &mut m.tape.tape;
    let (changed, mut text) = match (c, shift) {
        (Control::Lift, _) if region.is_some() => {
            let (a, b) = region.unwrap_or_default();
            let (tracks, which) =
                if shift { (vec![0, 1, 2, 3], "all tracks".to_string()) } else { (vec![t], format!("track {n}")) };
            match tp.lift_region(&tracks, a, b) {
                true => (
                    true,
                    format!("Lifted the loop's {} from {which}; DROP puts it at the head", clock((b - a) as f64)),
                ),
                false => (false, format!("Nothing between the loop points on {which} to lift")),
            }
        }
        (Control::Lift, false) => {
            let len = tp.tracks[t].index_at(head).map(|k| tp.tracks[t].takes[k].len);
            match len {
                Some(len) if tp.lift(t, head) => {
                    (true, format!("Lifted {} from track {n}; DROP puts it at the head", clock(len as f64)))
                }
                _ => (false, format!("No take under the head on track {n} to lift")),
            }
        }
        (Control::Lift, true) => match tp.lift_all(head) {
            0 => (false, "No take under the head on any track to lift".into()),
            k => (true, format!("Lifted the takes under the head on {k} tracks; DROP puts them back on their tracks")),
        },
        (Control::Drop, true) => merged.unwrap_or_default(),
        (Control::Drop, false) => match tp.drop_at(t, head) {
            Some(end) => {
                let l = m.tape.tape.lifted();
                let len = clock(l.map_or(0, |l| l.len) as f64);
                let (what, onto) = match l.map(|l| l.tracks().len()) {
                    Some(k) if k > 1 => (format!("the takes of {k} tracks ({len})"), "their own tracks".to_string()),
                    _ => {
                        let what = sound.map_or(format!("the lifted {len}"), |s| format!("the sound {s}"));
                        (what, format!("track {n}"))
                    }
                };
                m.tape.live.head = end as f64;
                if let Some(l) = link(m) {
                    l.seek(end as f64);
                }
                (true, format!("Dropped {what} on {onto}; the head moved to its end, {}", clock(end as f64)))
            }
            None if m.tape.tape.lifted().is_none() => {
                (false, "Nothing lifted yet: LIFT takes the take under the head".into())
            }
            None => (false, "There is no room to drop here".into()),
        },
        (Control::Split, false) => match tp.split(t, head) {
            true => (true, format!("Split the take on track {n} at {}", clock(head as f64))),
            false => (false, format!("No take under the head on track {n} to split (or at its very start)")),
        },
        (_, true) => match tp.join(t, head) || join_before(tp, t, head) {
            true => (true, format!("Joined the take on track {n} with the next one")),
            false => (false, format!("No take under the head on track {n} with a take after it to join")),
        },
        _ => (false, String::new()),
    };
    if changed && c == Control::Lift {
        super::onto_tape::lifted_here(m);
    }
    if changed && !tracks_changed(m) {
        text = format!("{text}; {}", m.status);
    }
    m.status = text;
    let word = match (c, shift) {
        _ if !changed => "NOTHING DONE",
        (Control::Lift, true) => "LIFTED ALL",
        (Control::Lift, _) => "LIFTED",
        (Control::Drop, true) => "MERGED",
        (Control::Drop, _) => "DROPPED",
        (Control::Split, false) => "SPLIT",
        _ => "JOINED",
    };
    flash(m, word);
}

fn undo(m: &mut Model, redo: bool) {
    if m.tape.live.recording.is_some() || m.tape.writing() {
        m.status = "Undo and redo wait until the recording is stopped and stored".into();
        return;
    }
    let name = if redo { m.tape.redo_name() } else { m.tape.undo_name() };
    let Some(name) = name else {
        m.status = if redo { "Nothing to redo" } else { "Nothing to undo on the tape" }.into();
        return;
    };
    let ok = if redo { m.tape.tape.redo() } else { m.tape.tape.undo() };
    if ok {
        tracks_changed(m);
    }
    m.status = if redo {
        format!("{} redone; Ctrl+Z undoes it again", name.trim_start_matches("Redo "))
    } else {
        format!("{name} done; Ctrl+Shift+Z redoes it")
    };
    flash(m, if redo { "REDONE" } else { "UNDONE" });
}

/// The encoders in tape mode.
pub(super) fn turn(m: &mut Model, i: usize, steps: i32, shift: bool) {
    let span = ZOOMS[m.tape.zoom];
    let step = span * RATE as f64 / 100.0;
    match i {
        0 if shift => {
            let t = track(m);
            if recording_here(m, t) {
                return;
            }
            let head = m.tape.head();
            let moved = m.tape.tape.slide(t, head, (steps as f64 * step) as i64);
            if moved == 0 {
                m.status = format!("No take under the head on track {} to slide, or it meets its neighbour", t + 1);
                return;
            }
            tracks_changed(m);
            m.status = format!("Slid the take on track {} by {:+.2} s", t + 1, moved as f64 / RATE as f64);
        }
        0 => {
            send(m, TapeCmd::Scrub(steps as f64 * step));
            let to = (m.tape.live.head + steps as f64 * step).clamp(0.0, m.tape.tape.capacity as f64);
            m.status = format!("Tape to {}", clock(to));
        }
        1 => loop_point(m, steps as f64 * step, shift),
        2 if m.tempo.leads_tape() => m.status = super::sync::led(m),
        2 => {
            let s = m.tape.speed;
            let next = if shift {
                let up = steps > 0;
                let found = if up {
                    SPEED_STEPS.iter().find(|v| **v > s + 1e-6)
                } else {
                    SPEED_STEPS.iter().rev().find(|v| **v < s - 1e-6)
                };
                found.copied().unwrap_or(s)
            } else {
                (s * 2f64.powf(steps as f64 / 48.0)).clamp(MIN_SPEED, MAX_SPEED)
            };
            if (next - s).abs() < 1e-9 {
                let end = if steps < 0 { "slowest" } else { "fastest" };
                m.status = format!("Speed is at its {end}, {}", percent(s));
                return;
            }
            m.tape.speed = next;
            speed_and_level(m);
            m.status = format!("Speed {}", percent(next));
            flash(m, format!("SPEED {}", percent(next)));
        }
        _ => {
            let d = if shift { 0.01 } else { 0.02 };
            m.tape.level = ((m.tape.level + steps as f32 * d) * 100.0).round().clamp(0.0, 100.0) / 100.0;
            let lv = m.tape.level;
            speed_and_level(m);
            m.status = format!("Record level {:.0}%", lv * 100.0);
            flash(m, format!("REC LEVEL {:.0}%", lv * 100.0));
        }
    }
}

/// Tells the callback the speed and record level, unless the turn is going into a memory.
fn speed_and_level(m: &mut Model) {
    if super::memories::storing(m) {
        return;
    }
    let now = super::memories::now(m);
    send(m, TapeCmd::Speed(now.speed));
    send(m, TapeCmd::Level(now.level));
}

/// The ochre encoder: moves the loop out point, or with SHIFT the loop in point, starting
/// from the head when the point is not set yet.
fn loop_point(m: &mut Model, by: f64, inner: bool) {
    let l = m.tape.live;
    let cap = m.tape.tape.capacity;
    let head = l.head.round() as i64;
    let moved = |p: Option<i64>| (p.unwrap_or(head) + by.round() as i64).clamp(0, cap);
    let (start, end) = if inner { (Some(moved(l.loop_in)), l.loop_out) } else { (l.loop_in, Some(moved(l.loop_out))) };
    send(m, TapeCmd::LoopPoints { start, end });
    m.tape.live.loop_in = start;
    m.tape.live.loop_out = end;
    let (word, at) = if inner { ("loop in", start) } else { ("loop out", end) };
    let at = clock(at.unwrap_or(0) as f64);
    m.status = format!("The {word} point is at {at}; key 3 turns the loop on and off");
    flash(m, format!("{} {at}", word.to_uppercase()));
}

/// A tap on the ochre encoder in tape mode: how much tape the screen shows.
pub(super) fn zoom(m: &mut Model) {
    m.tape.zoom = (m.tape.zoom + 1) % ZOOMS.len();
    m.status = format!("The screen shows {:.0} s of tape; tap again for more or less", ZOOMS[m.tape.zoom]);
}

/// SHIFT then TAPE: the next T key erases its track.
pub(super) fn erase_prompt(m: &mut Model) {
    m.tape.erasing = true;
    m.status = "Erase which track? Press T1-T4; any other key cancels".into();
}

/// T1-T4 in tape mode pick the track REC and the edits work on, or erase it after SHIFT+TAPE.
pub(super) fn t_key(m: &mut Model, i: usize, shift: bool) {
    if m.tape.erasing {
        m.tape.erasing = false;
        if recording_here(m, i) {
            return;
        }
        if m.tape.tape.tracks[i].takes.is_empty() {
            m.status = format!("Track {} is already empty", i + 1);
            return;
        }
        m.tape.tape.erase(i);
        tracks_changed(m);
        m.status = format!("Erased track {}; undo brings it back", i + 1);
        return;
    }
    if shift {
        m.status = format!("SHIFT + T{} does nothing in tape mode", i + 1);
        return;
    }
    m.overlay = None;
    m.pages[Mode::Tape.index()] = i;
    if let Some((_, still)) = m.tape.live.armed
        && m.tape.live.recording.is_none()
    {
        send(m, TapeCmd::Track(i));
        m.tape.live.armed = Some((i, still));
    }
    m.status = format!("Track {}: REC records onto it, LIFT, DROP and SPLIT edit it", i + 1);
    flash(m, format!("TRACK {}", i + 1));
    m.changed();
}

/// Joins the take under `head` with the one before it, when it has none after it.
fn join_before(tp: &mut reel_tape::Tape, t: usize, head: i64) -> bool {
    let tr = &tp.tracks[t];
    match tr.index_at(head) {
        Some(k) if k > 0 => {
            let prev = tr.takes[k - 1].start;
            tp.join(t, prev)
        }
        _ => false,
    }
}

/// Warns that recording on `t` from the head adds to takes already there.
pub(super) fn overdub_note(m: &Model, t: usize) -> &'static str {
    let head = m.tape.head();
    let there = m.tape.tape.tracks[t].takes.iter().any(|k| k.end() > head);
    if there && m.tape.resampling {
        "; it takes the place of what is on this track (undo brings that back)"
    } else if there {
        "; it adds to the takes already on this track (overdub)"
    } else {
        ""
    }
}

/// A tap or drag on the tape picture: that lane's track, the head to that place.
pub(super) fn touch(m: &mut Model, lane: usize, at: f32, first: bool) {
    if m.tape.live.recording.is_some() {
        m.status = "The head stays where it is while recording; STOP first".into();
        return;
    }
    if first || m.tape.touch_from.is_none() {
        m.tape.touch_from = Some(super::tape::view_start(m));
    }
    let to = super::tape::touch_position(m, m.tape.touch_from.unwrap_or(0.0), at);
    m.pages[Mode::Tape.index()] = lane.min(3);
    if let Some(l) = link(m) {
        l.seek(to);
    }
    m.tape.live.head = to;
    m.status = format!("Head to {} on track {}", clock(to), lane.min(3) + 1);
}
