//! What arrives from the MIDI keyboard after its notes have been played: what to show, and the
//! controllers that turn the encoders.

use super::model::{ENCODER_CCS, Model, note_name};
use super::screens::Slot;
use super::takeover::Knob;
use super::types::Mode;
use reel_audio::MidiEvent;

impl Model {
    pub(super) fn midi_event(&mut self, e: MidiEvent) {
        match e {
            MidiEvent::NoteOff { note, .. } if self.seq.entering => super::sequencer::entered(self, note),
            MidiEvent::NoteOn { note, velocity, .. } => {
                if !super::com::controlling(self) {
                    super::record::note(self);
                }
                super::sequencer::played(self, note);
                self.played = true;
                self.last_note = Some((note, velocity as f32 / 127.0));
                self.status = match &self.audio {
                    Ok(_) => format!("MIDI {} at velocity {:.0}", note_name(note as i32), velocity as f32 / 1.27),
                    Err(why) => format!("No sound: {why}. MENU, then Settings, chooses an output"),
                };
                if let Some(s) = super::com::played(self, note, velocity as f32 / 127.0) {
                    self.status = s;
                }
            }
            MidiEvent::ControlChange { controller: n @ 1..=4, value, .. } => {
                if n == 1 {
                    self.mod_wheel = value as f32 / 127.0;
                }
                super::controllers::moved(self, n as usize - 1, value);
            }
            MidiEvent::ControlChange { controller, value, .. } => {
                if let Some(i) = ENCODER_CCS.iter().position(|c| *c == controller) {
                    self.knob(i, value as f32 / 127.0);
                } else {
                    super::controllers::change(self, controller, value);
                }
            }
            _ => {}
        }
    }

    fn knob(&mut self, i: usize, to: f32) {
        if self.intake.screen {
            return;
        }
        let target = (self.mode, self.page(), self.shift());
        if self.knob_target != Some(target) {
            self.knobs = [Knob::default(); 4];
            self.knob_target = Some(target);
        }
        let mode = self.takeover();
        if self.mode == Mode::Mixer {
            let shift = self.shift();
            if let Some(now) = super::mixer::position(self, i, shift)
                && let Some(v) = self.knobs[i].moved(mode, now, to)
            {
                super::memories::turned(self, |m| super::mixer::set_position(m, i, v, shift));
            }
            return;
        }
        let Slot::Param(p) = self.encoder_slot(i) else { return };
        let now = p.position(self.sound());
        if let Some(v) = self.knobs[i].moved(mode, now, to) {
            self.bank_mut().edit(|s| p.set_position(s, v));
            let s = self.sound();
            self.status = format!("{} {}", p.name(s), p.text(s));
            self.send_sound();
            self.changed();
        }
    }
}
