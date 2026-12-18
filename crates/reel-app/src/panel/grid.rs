//! The tape's beat grid: markers at the tempo set, a bar apart or finer, drawn on the tape and
//! jumped between with SHIFT and the arrows. The metronome clicks and the chop repeats on the
//! same lines.

use super::model::Model;
use super::record::flash;
use super::tape::{clock, link};
use reel_core::clock::tape_beat;
use reel_tape::RATE;
use reel_tape::live::{COUNT_IN, PLAYING};

/// Beats between markers, widest first, with their names.
pub const STEPS: [(f64, &str); 4] = [(4.0, "1 bar"), (2.0, "1/2"), (1.0, "1/4"), (0.5, "1/8")];
const BAR: f64 = 4.0;
/// Going back while the tape rolls, a marker passed this many seconds ago counts as the one
/// under the head.
const JUST_PASSED: f64 = 0.3;
/// The most lines drawn across the picture; finer ones are left out.
const MOST: f64 = 64.0;

fn chosen(m: &Model) -> usize {
    m.settings.number("tape.grid").map_or(0, |v| (v as usize).min(STEPS.len() - 1))
}

pub fn name(m: &Model) -> &'static str {
    STEPS[chosen(m)].1
}

/// Tape frames between markers; none while the tempo comes from a MIDI clock, which has no
/// place on the tape.
pub fn step(m: &Model) -> Option<f64> {
    (!m.tempo.midi_clock()).then(|| tape_beat(m.tempo.bpm) * STEPS[chosen(m)].0)
}

const NO_GRID: &str = "The tempo comes from the MIDI clock, so the tape has no beat markers";

/// SHIFT and STOP: the next finer grid, then bars again.
pub(super) fn next(m: &mut Model) {
    let i = (chosen(m) + 1) % STEPS.len();
    m.settings.set("tape.grid", Some(&i.to_string()));
    m.changed();
    let word = STEPS[i].1;
    m.status = match step(m) {
        Some(_) => format!("Tape grid {word} at {:.1} BPM: SHIFT then << or >> jumps between markers", m.tempo.bpm),
        None => format!("Tape grid {word}. {NO_GRID}"),
    };
    flash(m, format!("GRID {}", word.to_uppercase()));
}

/// SHIFT and an arrow while nothing loops: the head to the next marker that way.
pub(super) fn jump(m: &mut Model, dir: i8) {
    let l = m.tape.live;
    if l.recording.is_some() || l.state == COUNT_IN || l.flushing {
        m.status = "Jumping between markers waits until the recording stops".into();
        return;
    }
    let Some(step) = step(m) else {
        m.status = NO_GRID.into();
        return;
    };
    let cap = m.tape.tape.capacity as f64;
    let at = l.head / step;
    let k = if dir > 0 {
        (at + 1e-6).floor() + 1.0
    } else {
        let back = l.state == PLAYING && l.motion > 0.0;
        let slack = if back { JUST_PASSED * RATE as f64 * l.motion / step } else { 0.0 };
        (at - 1e-6 - slack.min(0.5)).ceil() - 1.0
    };
    let to = (k.max(0.0) * step).min(cap);
    m.tape.stop_latched = false;
    if let Some(l) = link(m) {
        l.seek(to);
    }
    m.tape.live.head = to;
    let place = if to >= cap { "the end of the tape".into() } else { place(k.max(0.0) * STEPS[chosen(m)].0) };
    m.status = format!("To {place}, {}", clock(to));
    flash(m, place.to_uppercase());
}

/// A marker in words: its bar and, off the bar, its beat.
fn place(beats: f64) -> String {
    let bar = (beats / BAR).floor();
    match beats - bar * BAR {
        b if b < 1e-6 => format!("bar {}", bar + 1.0),
        b => format!("bar {}, beat {}", bar + 1.0, b + 1.0),
    }
}

/// The markers from `start` over `span` frames as fractions of it, each with whether a bar
/// starts there. When they would lie too close, only bars are left, then none.
pub(super) fn marks(m: &Model, start: f64, span: f64) -> Vec<(f32, bool)> {
    let Some(step) = step(m) else { return Vec::new() };
    let bar = tape_beat(m.tempo.bpm) * BAR;
    let every = if span / step <= MOST { step } else { bar };
    if span / every > MOST {
        return Vec::new();
    }
    let first = (start / every).ceil() as i64;
    let per_bar = (bar / every).round() as i64;
    (first..)
        .map(|k| (k as f64 * every, k % per_bar == 0))
        .take_while(|(p, _)| *p < start + span)
        .map(|(p, b)| (((p - start) / span) as f32, b))
        .collect()
}
