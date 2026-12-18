//! What goes onto the tape besides the keys: everything heard, resampled onto a track; what is
//! lifted, merged into one take; and a sound, kept as data and recalled from it. Also what is
//! lifted going the other way, into a sampler.

use super::model::Model;
use super::record::{flash, warn};
use super::sampling;
use super::tape::{self, clock, link, send, tracks_changed};
use reel_core::{Sound, on_tape};
use reel_tape::live::PLAYING;
use reel_tape::{ChunkId, RATE, TapeCmd};

/// The sound the lift buffer holds, looked up once for each thing lifted.
#[derive(Clone, Debug, Default)]
pub struct Held {
    of: Option<(Option<String>, ChunkId)>,
    pub(super) sound: Option<Box<Sound>>,
}

/// Looks again when something else was lifted or another tape is loaded.
pub(super) fn look(m: &mut Model) {
    let of = m.tape.tape.lifted().map(|l| (m.tape.id.clone(), l.parts[0].take.chunk));
    if of == m.tape.held.of {
        return;
    }
    let one = m.tape.tape.lifted().is_some_and(|l| !l.several_tracks() && l.len <= 2 * on_tape::MOST_FRAMES as i64);
    let frames = if one { m.tape.tape.lifted_sum(usize::MAX).ok().flatten() } else { None };
    m.tape.held = Held { of, sound: frames.and_then(|f| on_tape::from_frames(&f)).map(Box::new) };
}

/// What the lift buffer holds, in words.
pub fn words(m: &Model) -> String {
    match m.tape.held.sound.as_ref().filter(|_| m.tape.tape.lifted().is_some()) {
        Some(s) => format!("lifted: the sound {}", s.name),
        None => tape::lifted_words(&m.tape.tape),
    }
}

/// LIFT or DROP in synth and drum mode. True when it was one.
pub(super) fn in_sound_mode(m: &mut Model, lift: bool) -> bool {
    if !m.mode.has_sounds() {
        return false;
    }
    if lift {
        lift_sound(m);
    } else {
        drop_into_sound(m);
    }
    true
}

/// Whether a drop in synth or drum mode takes from the tape's lift buffer: a slice or a key's
/// sound lifted since then goes first.
pub(super) fn waits(m: &Model) -> bool {
    m.clip.is_none() && m.tone_clip.is_none() && m.tape.tape.lifted().is_some()
}

/// The tape's lift buffer holds the last thing lifted.
pub(super) fn lifted_here(m: &mut Model) {
    m.clip = None;
    m.tone_clip = None;
    look(m);
}

fn lift_sound(m: &mut Model) {
    if let Err(e) = tape::ensure_disk(m) {
        m.status = format!("Cannot keep the sound on tape: {e}");
        warn(m, "SOUND NOT LIFTED", None);
        return;
    }
    let was = m.tape.tape.lifted().map(|_| words(m));
    let sound = m.sound().clamped();
    let frames = on_tape::to_frames(&sound);
    if let Err(e) = m.tape.tape.hold(tape::track(m), &frames) {
        m.status = format!("The sound was not lifted; what was lifted before is still there: {e}");
        warn(m, "SOUND NOT LIFTED", None);
        return;
    }
    let saved = tracks_changed(m);
    let unsaved = if saved { String::new() } else { format!("; {}", m.status) };
    lifted_here(m);
    let instead = was.map_or(String::new(), |w| format!(" (in place of {})", w.trim_start_matches("lifted: ")));
    let file = if sound.sample.is_some() { "; its recording stays a file in the samples folder" } else { "" };
    m.status = format!(
        "Sound {} lifted{instead}: DROP in TAPE mode keeps it on tape, {} long{file}{unsaved}",
        sound.name,
        clock(frames.len() as f64)
    );
    flash(m, "SOUND LIFTED");
}

fn drop_into_sound(m: &mut Model) {
    look(m);
    if m.tape.tape.lifted().is_none() {
        m.status = "Nothing lifted yet: LIFT takes this sound, or in TAPE mode the take under the head".into();
        return;
    }
    let slot = m.bank().selected() + 1;
    if let Some(sound) = m.tape.held.sound.clone() {
        let name = sound.name.clone();
        let was = m.sound().name.clone();
        m.bank_mut().edit(|s| *s = *sound);
        m.zoom = None;
        m.slice = 0;
        m.send_sound();
        m.changed();
        let mode = m.sound_mode.label();
        m.status = format!("Sound {slot} is {name}, from the tape, in place of {was}; SHIFT then {mode} reverts it");
        flash(m, "SOUND RECALLED");
        return;
    }
    if !m.sound().engine.samples() {
        m.status = format!(
            "What is lifted is a recording ({}): pick a sampler first, or SAMPLE (F9) makes sound {slot} one",
            words(m).trim_start_matches("lifted: ")
        );
        return;
    }
    let whole = m.tape.tape.lifted().map_or(0, |l| l.len);
    let most = (sampling::max_seconds(m.sound().engine) * RATE as f32) as usize;
    let frames = match m.tape.tape.lifted_sum(most) {
        Ok(f) => f.unwrap_or_default(),
        Err(e) => {
            m.status = format!("Nothing was dropped; it is still lifted: {e}");
            return;
        }
    };
    let kept = frames.len();
    let rate = m.host.output_rate().unwrap_or(RATE as u32) as f32;
    let sample = reel_dsp::sample::Sample::new(frames, RATE as f32).at_rate(rate);
    if let Err(e) = sampling::keep(m, sample) {
        m.status = format!("Nothing was dropped; it is still lifted: {e}");
        return;
    }
    let cut = if (kept as i64) < whole {
        format!("; only its first {} fit of {}", clock(kept as f64), clock(whole as f64))
    } else {
        String::new()
    };
    m.status = format!("Dropped the lifted {} into sound {slot}: play the keys{cut}", clock(kept as f64));
    flash(m, "DROPPED INTO THE SAMPLER");
}

/// SHIFT and DROP on the tape: every part lifted goes onto the track picked as one take, with
/// what lies there. The edit's status, and whether the tape changed.
pub(super) fn merge_drop(m: &mut Model, t: usize, head: i64) -> (bool, String) {
    let parts = m.tape.tape.lifted().map_or(0, |l| l.parts.len());
    match m.tape.tape.merge_drop_at(t, head) {
        Ok(Some(end)) => {
            m.tape.live.head = end as f64;
            if let Some(l) = link(m) {
                l.seek(end as f64);
            }
            let what = if parts == 1 { "the lifted take".into() } else { format!("{parts} lifted takes") };
            let at = clock(end as f64);
            (true, format!("Merged {what} onto track {} as one; the head moved to its end, {at}", t + 1))
        }
        Ok(None) if parts == 0 => (false, "Nothing lifted yet: LIFT takes the take under the head".into()),
        Ok(None) => (false, "There is no room to drop here".into()),
        Err(e) => (false, format!("Nothing was dropped and the tape is as it was: {e}")),
    }
}

/// Arms the track picked to take everything heard, or starts at once while the tape plays.
pub(super) fn resample(m: &mut Model) {
    let l = m.tape.live;
    if l.recording.is_some() || l.rolling() && l.state != PLAYING || l.flushing || m.tape.writing() {
        m.status = "Resampling waits until the recording is stopped and stored".into();
        return;
    }
    if l.armed.is_some() {
        send(m, TapeCmd::Stop);
        m.tape.live.armed = None;
    }
    super::tape_keys::arm(m, true);
}
