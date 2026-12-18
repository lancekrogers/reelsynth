//! The two-tone drums on the panel: the encoders of the key picked, copying its sound with LIFT
//! and DROP, and keeping the instrument's keys in step with the sound.

use super::model::Model;
use super::params::{Param, seconds};
use super::sampler::{Editing, key_name};
use super::screens::{Row, Slot};
use reel_core::{Command, Sound};
use reel_dsp::sampler::SLICES;
use reel_dsp::two_tone::{Fall, TONE_PITCHES, TONE_WAVES, Tones, tone_cutoff, tone_hz, tone_note};

/// The first oscillator's values, then with SHIFT the second's and the filter.
pub fn row(e: Editing) -> Row {
    let tone = |f: usize| Slot::Param(Param::Tone(f, e.key));
    Row { main: [0, 1, 2, 3].map(tone), shifted: Some([4, 5, 6, 7].map(tone)) }
}

pub fn name(s: &Sound, field: usize) -> &'static str {
    if field < 4 { s.engine.param_names()[field] } else { s.engine.shift_names().map_or("-", |n| n[field.min(7) - 4]) }
}

pub fn value(tones: &mut Tones, field: usize, key: usize) -> &mut f32 {
    let t = &mut tones[key.min(SLICES - 1)];
    if field < 4 { &mut t.main[field] } else { &mut t.shifted[field.min(7) - 4] }
}

/// The named states of a stepped value.
pub fn steps(field: usize) -> Option<&'static [&'static str]> {
    (field % 4 == 1).then_some(&TONE_WAVES)
}

/// How many steps a value takes whose names are made as they are shown.
pub fn count(field: usize) -> Option<usize> {
    field.is_multiple_of(4).then_some(TONE_PITCHES)
}

fn hertz(hz: f64) -> String {
    if hz < 1000.0 { format!("{hz:.0} Hz") } else { format!("{:.1} kHz", hz / 1000.0) }
}

/// A value in the unit it is heard in, where it has one.
pub fn text(field: usize, v: f32) -> Option<String> {
    Some(match field {
        0 | 4 => format!("{} {}", super::model::note_name(tone_note(v).round() as i32), hertz(tone_hz(v))),
        2 | 6 => match Fall::of(v) {
            f if f.seconds <= 0.0 => "off".into(),
            f if f.drop <= 0.0 => format!("fall {}", seconds(f.seconds as f32)),
            f => format!("drop {}", seconds(f.seconds as f32)),
        },
        7 => hertz(tone_cutoff(v)),
        _ => return None,
    })
}

pub fn describe(field: usize) -> &'static str {
    match field {
        0 => "this key's pitch",
        1 => "the first oscillator's wave; noise gets brighter with its pitch",
        2 => "how long it falls: longest in the middle, and past it the pitch drops too, as a kick's does",
        3 => "how far the second oscillator shakes the first one's pitch: rough, then metal",
        4 => "the second oscillator's pitch",
        5 => "the second oscillator's wave; noise gets brighter with its pitch",
        6 => "how long the second oscillator falls; off at nothing, and then it shakes nothing either",
        _ => "where the filter on both oscillators starts cutting the highs",
    }
}

fn shown(m: &Model) -> bool {
    m.mode.has_sounds() && m.sound().engine.keyed() && m.page() == 0
}

/// Sends the instrument the keys' sounds where they changed.
pub(super) fn sync(m: &mut Model) {
    if !m.sound().engine.keyed() {
        return;
    }
    for (i, t) in m.sound().tones.into_iter().enumerate() {
        if m.sent_tones[i] != Some(t) && m.host.send(Command::Tone(i as u8, t)) {
            m.sent_tones[i] = Some(t);
        }
    }
}

/// LIFT and DROP on this engine's screen copy the key's sound: true when handled.
pub(super) fn lift_drop(m: &mut Model, lift: bool) -> bool {
    if !shown(m) || !lift && super::onto_tape::waits(m) {
        return false;
    }
    let k = m.slice;
    let name = key_name(m, k);
    if lift {
        m.clip = None;
        m.tone_clip = Some(m.sound().tones[k]);
        m.status = format!("Sound of {name} lifted: tap another key, then DROP");
        return true;
    }
    let Some(clip) = m.tone_clip else {
        m.status = "Nothing lifted yet: pick a key, LIFT, pick another key, then DROP".into();
        return true;
    };
    m.bank_mut().edit(|s| s.tones[k] = clip);
    m.status = format!("Sound dropped onto {name}: tap it to hear it");
    m.send_sound();
    m.changed();
    true
}

pub(super) fn coach(m: &Model) -> Option<String> {
    (shown(m) && m.played && !m.shift()).then(|| {
        let name = key_name(m, m.slice);
        format!("Editing {name}: tap a key to pick its sound; SHIFT turns its second oscillator; LIFT then DROP copies")
    })
}
