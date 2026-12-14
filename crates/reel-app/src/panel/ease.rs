//! Additions to the hardware's presses, each a setting. Those that only fill a press the
//! hardware's guide gives no job start on; those that change what a key does start off.

use super::model::Model;

pub struct Ease {
    pub key: &'static str,
    pub label: &'static str,
    pub detail: &'static str,
    pub default: bool,
}

pub const REC_AGAIN: usize = 0;
pub const NOTE_STARTS: usize = 1;

pub const ALL: [Ease; 2] = [
    Ease {
        key: "ease.rec_again",
        label: "REC again records",
        detail: "a second REC while armed starts recording, with the count-in as set",
        default: true,
    },
    Ease {
        key: "ease.note_starts",
        label: "Armed: a key starts recording",
        detail: "while armed and stopped, the first note starts recording at once",
        default: false,
    },
];

pub fn on(m: &Model, i: usize) -> bool {
    let e = &ALL[i];
    match m.settings.get(e.key) {
        Some("on") => true,
        Some("off") => false,
        _ => e.default,
    }
}

pub fn toggle(m: &mut Model, i: usize) {
    let next = !on(m, i);
    m.settings.set(ALL[i].key, Some(if next { "on" } else { "off" }));
    m.status = format!("{}: {}", ALL[i].label, if next { "on" } else { "off" });
}
