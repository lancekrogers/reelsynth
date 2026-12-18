//! The drum sampler's second screen: the shaper every hit goes through. T2 again shows the
//! ordinary envelope, which the hits do not use but a follower can listen to.

use super::model::Model;
use super::params::Param;
use super::sampler::Editing;
use super::screens::{Row, Slot};
use super::types::{Hue, Mode};
use reel_core::Sound;
use reel_dsp::Kind;

fn unused(name: &'static str) -> Slot {
    Slot::Dead { name, why: "the drum sampler's hits have none" }
}

/// Whether `page` is this screen for sound `s`.
pub fn here(mode: Mode, page: usize, s: &Sound) -> bool {
    mode.has_sounds() && page == 1 && s.engine == Kind::Drums
}

pub fn row(e: Editing) -> Row {
    let shaper = [0, 1, 2, 3].map(|i| Slot::Param(Param::Engine(i)));
    let envelope = [Param::Attack, Param::Decay, Param::Sustain, Param::Release].map(Slot::Param);
    Row {
        main: if e.envelope { envelope } else { shaper },
        shifted: Some([
            Slot::Param(Param::PlayMode),
            unused("portamento"),
            unused("bend range"),
            Slot::Param(Param::Volume),
        ]),
    }
}

pub fn title(shift: bool, e: Editing) -> &'static str {
    match (shift, e.envelope) {
        (true, _) => "Play mode",
        (false, true) => "Envelope for a follower",
        (false, false) => "Hit shaper",
    }
}

/// What an ordinary envelope or play value does for this engine, for help.
pub fn describe(p: Param) -> Option<&'static str> {
    Some(match p {
        Param::Attack => "how fast the envelope a follower can listen to rises; the hits do not use it",
        Param::Decay => "how fast the follower's envelope falls to the sustain level",
        Param::Sustain => "the follower's envelope while a key is held",
        Param::Release => "how long the follower's envelope takes to end after the key is let go",
        Param::PlayMode => {
            "on legato, a follower's envelope runs on while another key is down; the hits stay as they are"
        }
        Param::Volume => "the kit's level",
        _ => return None,
    })
}

fn shown(m: &Model) -> bool {
    here(m.mode, m.page(), m.sound())
}

fn opened(m: &Model) -> String {
    if m.hit_envelope {
        "Envelope: only a follower modulator hears it, not the hits; T2 again for the hit shaper".into()
    } else {
        "Hit shaper: attack, gain, release, timing; T2 again for the envelope".into()
    }
}

/// T2 pressed, from this screen or another one: true when it took the press.
pub(super) fn press(m: &mut Model) -> bool {
    if !m.mode.has_sounds() || m.sound().engine != Kind::Drums {
        return false;
    }
    m.hit_envelope = m.page() == 1 && !m.hit_envelope;
    m.pages[m.mode.index()] = 1;
    m.status = opened(m);
    m.changed();
    true
}

pub(super) fn coach(m: &Model) -> Option<String> {
    if !shown(m) {
        return None;
    }
    let [blue, ochre, gray, orange] = Hue::ALL.map(|h| h.name());
    Some(if m.shift() {
        format!("SHIFT on: {orange} sets the kit's volume; T1 swaps the engine; SHIFT ends")
    } else if m.hit_envelope {
        "A follower modulator set to envelope hears this; the hits do not: T2 again for their shaper".into()
    } else {
        format!("Every hit: {blue} its start, {ochre} its level, {gray} its tail, {orange} how long the start is")
    })
}
