//! MIDI controllers beyond the four encoders: the envelope (the drum sampler's hit shaper), effect and modulator of the sound
//! playing, the master effect, which of synth or drum the keys play, and the four the MIDI
//! controller modulator listens to.

use super::model::Model;
use super::params::Param;
use super::types::Mode;
use reel_core::{Command, ModKind};
use reel_dsp::Kind;

/// Controller numbers, each a row of four.
pub const ENVELOPE_CCS: u8 = 50;
pub const EFFECT_CCS: u8 = 54;
pub const MODULATOR_CCS: u8 = 58;
pub const MASTER_EFFECT_CCS: u8 = 70;
/// Below 64 the keys play the synth sound, from 64 the drum sound.
pub const SYNTH_OR_DRUM_CC: u8 = 93;

/// What a controller sets, if anything.
pub fn target(controller: u8) -> Option<Target> {
    let row = |first: u8| (first..first + 4).contains(&controller).then(|| (controller - first) as usize);
    if let Some(i) = row(ENVELOPE_CCS) {
        return Some(Target::Sound([Param::Attack, Param::Decay, Param::Sustain, Param::Release][i]));
    }
    if let Some(i) = row(EFFECT_CCS) {
        return Some(Target::Sound(Param::Effect(i)));
    }
    if let Some(i) = row(MODULATOR_CCS) {
        return Some(Target::Sound(Param::Modulator(i)));
    }
    if let Some(i) = row(MASTER_EFFECT_CCS) {
        return Some(Target::MasterEffect(i));
    }
    (controller == SYNTH_OR_DRUM_CC).then_some(Target::SynthOrDrum)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Sound(Param),
    MasterEffect(usize),
    SynthOrDrum,
}

/// A controller moved to `value` (0 to 127).
pub fn change(m: &mut Model, controller: u8, value: u8) {
    let v = value.min(127) as f32 / 127.0;
    let shaper = m.sound().engine == Kind::Drums && (ENVELOPE_CCS..ENVELOPE_CCS + 4).contains(&controller);
    let to = if shaper {
        Some(Target::Sound(Param::Engine((controller - ENVELOPE_CCS) as usize)))
    } else {
        target(controller)
    };
    match to {
        Some(Target::Sound(p)) => {
            m.bank_mut().edit(|s| p.set_position(s, v));
            let s = m.sound();
            m.status = format!("{} {} (MIDI)", p.name(s), p.text(s));
            m.send_sound();
            m.changed();
        }
        Some(Target::MasterEffect(i)) => {
            let mut s = super::mixer::fx_sound(m);
            let p = Param::Effect(i);
            p.set_position(&mut s, v);
            m.mixer.mix.fx = s.effect;
            m.status = format!("Master {} {} (MIDI)", p.name(&s), p.text(&s));
            super::mixer::stored(m);
        }
        Some(Target::SynthOrDrum) => {
            let want = if value < 64 { Mode::Synth } else { Mode::Drum };
            if m.sound_mode != want {
                m.sound_mode = want;
                if m.mode.has_sounds() {
                    m.mode = want;
                }
                m.send_sound();
                super::sequencer::send_phrase(m);
                m.status = format!("The keys play the {} sound: {} (MIDI)", want.name(), m.sound().name);
                m.changed();
            }
        }
        None => {}
    }
}

/// Controller 1 to 4 (as 0 to 3) moved; the instrument has already heard it.
pub fn moved(m: &mut Model, i: usize, value: u8) {
    m.controllers[i] = Some(value.min(127));
    let s = m.sound();
    if s.modulator.on && s.modulator.kind == ModKind::MidiControllers {
        let p = Param::Modulator(i);
        m.status = format!("{} at {:.0} %: {}", p.name(s), value as f32 / 1.27, p.text(s));
    }
}

/// Tells an output just opened where the controllers stand.
pub fn resend(m: &mut Model) {
    for (i, value) in m.controllers.into_iter().enumerate() {
        if let Some(value) = value {
            m.send(Command::Controller { number: i as u8 + 1, value });
        }
    }
}
