//! Key 6, the chop: while it is on, a short stretch of the tape repeats in time.

use super::model::Model;
use super::record::flash;
use super::tape::send;
use reel_tape::TapeCmd;

/// Beats a stretch lasts, with its name.
pub const NOTES: [(f64, &str); 4] = [(1.0, "1/4"), (0.5, "1/8"), (0.25, "1/16"), (0.125, "1/32")];
const USUAL: usize = 2;

fn chosen(m: &Model) -> usize {
    m.settings.number("tape.chop").map_or(USUAL, |v| (v as usize).min(NOTES.len() - 1))
}

pub fn name(m: &Model) -> &'static str {
    NOTES[chosen(m)].1
}

/// SHIFT and key 6: the next length.
pub(super) fn next(m: &mut Model) {
    let i = (chosen(m) + 1) % NOTES.len();
    m.settings.set("tape.chop", Some(&i.to_string()));
    m.changed();
    send(m, TapeCmd::ChopNote(NOTES[i].0));
    m.status = format!("Chop length {}: hold key 6 to hear it", NOTES[i].1);
    flash(m, format!("CHOP {}", NOTES[i].1));
}

pub(super) fn on(m: &mut Model) {
    send(m, TapeCmd::Chop(true));
    m.status = format!("Chop: {} of the tape repeats in time (hold, or tap to keep it)", name(m));
}

pub(super) fn off(m: &mut Model) {
    send(m, TapeCmd::Chop(false));
    m.status = "Chop off: the tape is heard again, in time".into();
}

/// Tells a newly opened output.
pub(super) fn attach(m: &mut Model) {
    send(m, TapeCmd::ChopNote(NOTES[chosen(m)].0));
    let on = m.tape.chop_latched || m.tape.pressed[5].is_some();
    send(m, TapeCmd::Chop(on));
}
