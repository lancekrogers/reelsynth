use super::lists;
use super::params::{Param, engine_label};
use super::screens::{self, Slot};
use super::takeover::{Knob, Takeover};
use super::tape::{self, TapeState};
use super::tape_keys;
use super::types::{Action, Chooser, Control, Mode, Overlay, Source};
use crate::dirs::Dirs;
use crate::host::{DeviceLists, Host};
use crate::settings::Settings;
use reel_audio::OutputInfo;
use reel_core::{Command, Sound, Sounds};

/// How a touch or click on a key sets its velocity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchVelocity {
    /// Every touch plays at full velocity.
    Full,
    /// Higher on the key is louder; never below `SOFTEST`.
    Position,
}

/// The quietest velocity a touch can play in position mode.
pub const SOFTEST: f32 = 0.25;
/// A sound key held this long saves the sound.
pub const SAVE_HOLD: f64 = 2.0;
/// Settings and the sounds are written this long after the last change.
pub const SAVE_DELAY: f64 = 1.0;
/// MIDI controllers that drive the four encoders of the screen shown.
pub const ENCODER_CCS: [u8; 4] = [46, 47, 48, 49];
pub const OCTAVES: std::ops::RangeInclusive<i32> = -4..=4;

/// The instrument's surface as state plus commands. The window only draws its view and feeds
/// it actions.
pub struct Model {
    pub mode: Mode,
    /// Synth or drum: whose sound the keys play in tape and mixer mode too.
    pub sound_mode: Mode,
    pub pages: [usize; 4],
    pub sounds: Sounds,
    pub octave: i32,
    pub shift_held: bool,
    pub shift_latched: bool,
    pub(super) shift_used: bool,
    latched_at_press: bool,
    pub help: bool,
    help_pressed: Option<f64>,
    pub overlay: Option<Overlay>,
    pub status: String,
    pub turned: Vec<(Mode, usize, usize)>,
    pub played: bool,
    pub last_note: Option<(u8, f32)>,
    held: Vec<(Source, u8)>,
    pub settings: Settings,
    pub audio: Result<OutputInfo, String>,
    /// The MIDI input: None off, else its name or why it is not open.
    pub midi: Option<Result<String, String>>,
    /// When the MIDI inputs were last looked at, to follow the keyboard being plugged in.
    pub(super) midi_looked: Option<f64>,
    /// The channel last said to be kept out, and when, so a run of notes says it once.
    pub(super) midi_told: Option<(u8, f64)>,
    pub(super) host: Box<dyn Host>,
    pub now: f64,
    changed_at: Option<f64>,
    pub dirs: Option<Dirs>,
    /// The highlight of the open list was put there by a hand, not by opening the list.
    pub(super) list_touched: bool,
    pub(super) devices: DeviceLists,
    pub(super) knobs: [Knob; 4],
    pub(super) knob_target: Option<(Mode, usize, bool)>,
    sound_key: Option<(usize, f64)>,
    pub mod_wheel: f32,
    /// Where MIDI controllers 1 to 4 stand, once each has moved.
    pub controllers: [Option<u8>; 4],
    pub level: f32,
    /// The newest output frames, for the stereo picture.
    pub scope: Box<[reel_dsp::Frame; reel_audio::SCOPE_FRAMES]>,
    pub save_error: Option<String>,
    pub tape: TapeState,
    pub learn: super::learn::Learn,
    pub naming: Option<super::naming::Naming>,
    /// Recordings loaded for the samplers, by file name, at the output's rate.
    pub(super) samples: std::collections::HashMap<String, std::sync::Arc<reel_dsp::sample::Sample>>,
    pub(super) sent_sample: Option<String>,
    /// A recording a sound names that could not be read, and why.
    pub(super) unreadable: Option<(String, String)>,
    pub(super) sent_sample_to: Option<u32>,
    pub(super) sent_slices: [Option<reel_dsp::sampler::DrumSlice>; reel_dsp::sampler::SLICES],
    /// The drum slice the slice screen edits.
    pub slice: usize,
    /// A lifted drum slice, for DROP.
    pub clip: Option<reel_dsp::sampler::DrumSlice>,
    pub(super) sent_tones: [Option<reel_dsp::two_tone::Tone>; reel_dsp::sampler::SLICES],
    /// A lifted sound of one key, for DROP.
    pub tone_clip: Option<reel_dsp::two_tone::Tone>,
    pub(super) sound_list: super::sound_list::SoundList,
    /// The sampler point the picture is zoomed on; for drums also 0, the pitch turned finely.
    pub zoom: Option<usize>,
    /// The drum sampler's second screen shows the envelope a follower hears, not the shaper.
    pub hit_envelope: bool,
    pub sampling: Option<super::sampling::Sampling>,
    pub intake: super::intake::Intake,
    pub tempo: super::tempo::Tempo,
    /// The MIDI output notes go on to, if one is chosen.
    pub midi_out: Option<Result<String, String>>,
    pub seq: super::sequencer::SeqState,
    pub mixer: super::mixer::MixState,
    pub memories: super::memories::Memories,
    pub com: super::com::State,
    pub mixdown: super::mixdown::MixdownState,
    pub export: Option<super::export::ExportDialog>,
    /// The files the last export wrote.
    pub last_export: Vec<std::path::PathBuf>,
    pub(super) tablet: super::tablet::Tablet,
}

impl Model {
    /// A fresh panel over `host`, without stored settings, and no output opened yet.
    pub fn new(host: Box<dyn Host>) -> Model {
        Model {
            mode: Mode::Synth,
            sound_mode: Mode::Synth,
            pages: [0; 4],
            sounds: Sounds::default(),
            octave: 0,
            shift_held: false,
            shift_latched: false,
            shift_used: false,
            latched_at_press: false,
            help: false,
            help_pressed: None,
            overlay: None,
            status: String::new(),
            turned: Vec::new(),
            played: false,
            last_note: None,
            held: Vec::new(),
            settings: Settings::default(),
            audio: Err("no output opened yet".into()),
            midi: None,
            midi_looked: None,
            midi_told: None,
            host,
            now: 0.0,
            changed_at: None,
            dirs: None,
            list_touched: false,
            devices: DeviceLists::default(),
            knobs: [Knob::default(); 4],
            knob_target: None,
            sound_key: None,
            mod_wheel: 0.0,
            controllers: [None; 4],
            level: 0.0,
            scope: Box::new([[0.0; 2]; reel_audio::SCOPE_FRAMES]),
            save_error: None,
            tape: TapeState::default(),
            learn: Default::default(),
            naming: None,
            samples: Default::default(),
            sent_sample: None,
            unreadable: None,
            sent_sample_to: None,
            sent_slices: [None; reel_dsp::sampler::SLICES],
            slice: 0,
            clip: None,
            sent_tones: [None; reel_dsp::sampler::SLICES],
            tone_clip: None,
            sound_list: Default::default(),
            zoom: None,
            hit_envelope: false,
            sampling: None,
            intake: Default::default(),
            tempo: Default::default(),
            midi_out: None,
            seq: Default::default(),
            mixer: Default::default(),
            memories: Default::default(),
            com: Default::default(),
            mixdown: Default::default(),
            export: None,
            last_export: Vec::new(),
            tablet: Default::default(),
        }
    }

    pub fn shift(&self) -> bool {
        self.shift_held || self.shift_latched
    }

    /// A held SHIFT did something: letting go of it does not latch it.
    pub(super) fn mark_shift_used(&mut self) {
        self.shift_used |= self.shift_held;
    }

    pub fn page(&self) -> usize {
        self.pages[self.mode.index()]
    }

    pub fn bank(&self) -> &reel_core::Bank {
        if self.sound_mode == Mode::Drum { &self.sounds.drum } else { &self.sounds.synth }
    }

    pub(super) fn bank_mut(&mut self) -> &mut reel_core::Bank {
        if self.sound_mode == Mode::Drum { &mut self.sounds.drum } else { &mut self.sounds.synth }
    }

    /// The sound the keys play.
    pub fn sound(&self) -> &Sound {
        self.bank().sound()
    }

    /// Which key's values the encoders turn, for an engine that keeps some for each.
    pub(super) fn editing(&self) -> super::sampler::Editing {
        super::sampler::Editing { key: self.slice, fine: self.zoom == Some(0), envelope: self.hit_envelope }
    }

    /// The MIDI note at the left of the keyboard strip.
    pub fn base_note(&self) -> i32 {
        60 + 12 * self.octave
    }

    pub fn touch_velocity(&self) -> TouchVelocity {
        match self.settings.get("touch.velocity") {
            Some("position") => TouchVelocity::Position,
            _ => TouchVelocity::Full,
        }
    }

    pub fn key_velocity(&self) -> f32 {
        self.settings.number("keys.velocity").map_or(1.0, |v| (v as f32 / 100.0).clamp(0.1, 1.0))
    }

    /// The look chosen in settings, or the default one.
    pub fn skin(&self) -> super::types::Skin {
        self.settings.get("panel.skin").and_then(super::types::Skin::from_id).unwrap_or(super::types::Skin::DEFAULT)
    }

    pub fn takeover(&self) -> Takeover {
        self.settings.get("takeover").and_then(Takeover::from_name).unwrap_or(Takeover::Scaled)
    }

    pub(super) fn changed(&mut self) {
        self.changed_at = Some(self.now);
    }

    pub(super) fn send(&mut self, cmd: Command) -> bool {
        self.host.send(cmd)
    }

    /// Tells the instrument which sound the keys play now.
    pub(super) fn send_sound(&mut self) {
        let cmd = self.sound().command();
        self.send(cmd);
        super::intake::settle(self);
        super::sampler::sync(self);
        super::two_tone::sync(self);
    }

    pub fn act(&mut self, action: Action) {
        super::types::hardware_names(self.skin() != super::types::Skin::Studio);
        if super::learn::before(self, &action) {
            return;
        }
        match action.clone() {
            Action::Press(c) => self.press(c),
            Action::Release(c) => self.release(c),
            Action::Turn { encoder: super::types::VOLUME, steps } => super::hardware::volume(self, steps),
            Action::Turn { encoder, steps } => self.turn(encoder.min(3), steps),
            Action::KeyDown { key, source, position } => self.key_down(key, source, position),
            Action::KeyUp { source } => self.key_up(source),
            Action::KeySlide { key, source, position } => {
                self.key_up(source);
                self.key_down(key, source, position);
            }
            Action::Row(r) => lists::row(self, r),
            Action::TapeTouch { lane, at, first } => tape_keys::touch(self, lane, at, first),
            Action::SeqTap(i) => super::sequencer::grid_tap(self, i),
            Action::Type(c) => super::naming::typed(self, c),
            Action::Tick(now) => self.tick(now),
            Action::Learn(_) => {}
        }
        super::learn::after(self, &action);
        if self.overlay.is_some() {
            super::sequencer::end_entry(self);
        }
        super::midi_set::apply(self);
    }

    fn press(&mut self, c: Control) {
        if c == Control::Shift {
            self.shift_held = true;
            self.shift_used = false;
            self.latched_at_press = self.shift_latched;
            return;
        }
        if self.naming.is_some() {
            match c {
                Control::Menu | Control::Back => super::naming::typed(self, super::naming::CANCEL),
                _ => self.status = "Finish the name first: Done keeps it, Cancel leaves it".into(),
            }
            return;
        }
        if c == Control::Help && self.shift() {
            if self.shift_held {
                self.shift_used = true;
            }
            self.shift_latched = false;
            lists::toggle_menu(self);
            return;
        }
        if c == Control::Help {
            if self.help {
                self.help = false;
                self.help_pressed = None;
            } else {
                self.help = true;
                self.help_pressed = Some(self.now);
            }
            return;
        }
        let shift = self.shift();
        if self.shift_held {
            self.shift_used = true;
        }
        self.shift_latched = false;
        if super::hardware::combo_arrow(self, c) {
            return;
        }
        if self.tape.erasing && !matches!(c, Control::T(_)) {
            self.tape.erasing = false;
            self.status = "Erase cancelled".into();
            if c == Control::Back {
                return;
            }
        }
        super::intake::leave(self, c);
        match c {
            Control::Mode(Mode::Tape) if !shift && self.mode == Mode::Tape && self.overlay.is_none() => {
                self.tape.combo_held = true;
                super::hardware::tape_again(self);
            }
            Control::Mode(Mode::Tape) if !shift => {
                self.tape.combo_held = true;
                self.mode_key(Mode::Tape, false);
            }
            Control::Mode(m) => self.mode_key(m, shift),
            Control::Output => super::hardware::output(self, shift),
            Control::T(i) => self.t_key(i.min(3), shift),
            Control::Sound(i) if matches!(self.mode, Mode::Tape | Mode::Mixer) && self.overlay.is_none() => {
                tape_keys::trick(self, i.min(7), shift)
            }
            Control::Sound(i) => self.sound_key_down(i.min(7), shift),
            Control::OctaveDown | Control::OctaveUp if super::com::controlling(self) => {
                self.octave_by(if c == Control::OctaveUp { 1 } else { -1 })
            }
            Control::OctaveDown | Control::OctaveUp if self.tempo.screen && self.overlay.is_none() => {
                super::sync::nudge(self, if c == Control::OctaveUp { 1 } else { -1 }, shift)
            }
            Control::OctaveDown | Control::OctaveUp if super::sequencer::arrow(self, c == Control::OctaveUp, shift) => {
            }
            Control::OctaveDown if self.mode == Mode::Tape || tape_keys::stop_jump(self) => {
                tape_keys::arrow(self, -1, shift)
            }
            Control::OctaveUp if self.mode == Mode::Tape || tape_keys::stop_jump(self) => {
                tape_keys::arrow(self, 1, shift)
            }
            Control::OctaveDown => self.octave_by(-1),
            Control::OctaveUp => self.octave_by(1),
            Control::Encoder(super::types::VOLUME) => {
                self.status = format!("Volume {:.0}: turn the knob; 80 is as mixed", self.mixer.mix.volume)
            }
            Control::Encoder(i) => lists::encoder_press(self, i, shift),
            Control::Menu => lists::toggle_menu(self),
            Control::Back => lists::back(self),
            Control::Lift | Control::Drop if super::folders::lift_drop(self, c == Control::Lift) => {}
            Control::Lift | Control::Drop if super::sampler::lift_drop(self, c == Control::Lift) => {}
            Control::Lift | Control::Drop if super::two_tone::lift_drop(self, c == Control::Lift) => {}
            Control::Lift | Control::Drop if super::onto_tape::in_sound_mode(self, c == Control::Lift) => {}
            Control::Sample if super::intake::press(self, shift) => {}
            Control::Sample if matches!(self.overlay, Some(Overlay::Files { .. })) => {
                super::sampling::close(self);
                super::sampling::open(self, 0);
            }
            Control::Sample if self.sampling.is_some() => super::sampling::close(self),
            Control::Sample => super::sampling::open(self, if shift { 2 } else { 0 }),
            Control::Tempo => super::tempo::press(self),
            Control::Seq if matches!(self.overlay, Some(Overlay::Choose { what: Chooser::Sequencer, .. })) => {
                lists::row(self, super::types::RowAction::Activate)
            }
            Control::Seq => super::sequencer::press(self, shift),
            Control::Rec
            | Control::Play
            | Control::Stop
            | Control::Lift
            | Control::Drop
            | Control::Split
            | Control::ToStart
            | Control::ToEnd
            | Control::Undo
            | Control::Redo => tape_keys::press(self, c, shift),
            Control::Shift | Control::Help => {}
        }
    }

    fn release(&mut self, c: Control) {
        match c {
            Control::Shift if self.shift_held && super::sequencer::shift_released(self, self.shift_used) => {
                self.shift_held = false;
            }
            Control::Shift if self.shift_held => {
                self.shift_held = false;
                if !self.shift_used {
                    self.shift_latched = !self.latched_at_press;
                    self.status = if self.shift_latched {
                        super::coach::shift_status(self).into()
                    } else {
                        "SHIFT released".into()
                    };
                }
            }
            Control::Help => {
                if self.help_pressed.is_some_and(|t| self.now - t > 0.5) {
                    self.help = false;
                }
                self.help_pressed = None;
            }
            Control::Sound(i) if self.sound_key.is_some_and(|(k, _)| k == i) => self.sound_key = None,
            Control::Mode(Mode::Tape) => self.tape.combo_held = false,
            _ => tape_keys::release(self, c),
        }
    }

    fn mode_key(&mut self, m: Mode, shift: bool) {
        if shift {
            match m {
                Mode::Synth | Mode::Drum => self.revert(m),
                Mode::Tape => super::browser::open(self),
                Mode::Mixer => super::mixer::open_path(self),
            }
            return;
        }
        self.overlay = None;
        if self.sampling.is_some() {
            super::sampling::close(self);
        }
        super::sequencer::close_screens(self);
        self.mixer.path = false;
        self.mode = m;
        if m.has_sounds() && self.sound_mode != m {
            self.sound_mode = m;
            self.send_sound();
            super::sequencer::send_phrase(self);
        }
        self.status = match m {
            Mode::Synth | Mode::Drum => format!("{} mode: {}; keys 1-8 pick a sound", m.label(), self.sound().name),
            Mode::Tape => format!(
                "Tape mode, track {}: REC arms, PLAY plays; the keys play {}",
                tape::track(self) + 1,
                self.sound().name
            ),
            Mode::Mixer => "Mixer mode: blue to orange set tracks 1 to 4; keys 1-8 are the tape's tricks".into(),
        };
        self.changed();
    }

    pub(super) fn revert(&mut self, m: Mode) {
        let was = self.sound_mode;
        self.sound_mode = m;
        let i = self.bank().selected();
        let _ = self.bank_mut().revert(i);
        self.sound_mode = was;
        if m == self.sound_mode {
            self.send_sound();
        }
        let bank = if m == Mode::Drum { &self.sounds.drum } else { &self.sounds.synth };
        self.status = format!("Reverted {} sound {} to its last save: {}", m.name(), i + 1, bank.sound().name);
        self.changed();
    }

    fn t_key(&mut self, i: usize, shift: bool) {
        if super::folders::t_key(self, i, shift) || lists::t_confirms(self, i) || super::com::t_key(self, i) {
            return;
        }
        if self.mode == Mode::Tape || self.tape.erasing {
            tape_keys::t_key(self, i, shift);
            return;
        }
        if self.mode == Mode::Mixer {
            super::mixer::t_key(self, i, shift);
            return;
        }
        if shift && !(i == 1 && super::intake::has_tuner(self)) {
            match i {
                0 => lists::open_chooser(self, Chooser::Engine),
                1 => {
                    self.pages[self.mode.index()] = 1;
                    self.shift_latched = true;
                    self.status = "Play mode: SHIFT stays latched; tap SHIFT to go back".into();
                }
                2 => lists::open_chooser(self, Chooser::Effect),
                _ => lists::open_chooser(self, Chooser::Modulator),
            }
            return;
        }
        self.overlay = None;
        if i == 1 && super::hits::press(self) {
            return;
        }
        if self.page() == i {
            match i {
                2 => self.toggle_module(true),
                3 => self.toggle_module(false),
                _ => self.status = format!("This is the {} screen", super::intake::pages(self)[i]),
            }
            return;
        }
        self.pages[self.mode.index()] = i;
        let s = self.sound();
        self.status = match i {
            0 => format!("{} engine of {}", engine_label(s.engine), s.name),
            1 => super::intake::second_page(self),
            2 => format!("Effect: press T3 again to turn it {}", if s.effect.on { "off" } else { "on" }),
            _ => format!("Modulator: press T4 again to turn it {}", if s.modulator.on { "off" } else { "on" }),
        };
        self.changed();
    }

    pub(super) fn toggle_module(&mut self, effect: bool) {
        let mut on = false;
        self.bank_mut().edit(|s| {
            if effect {
                s.effect.on = !s.effect.on;
                on = s.effect.on;
            } else {
                s.modulator.on = !s.modulator.on;
                on = s.modulator.on;
            }
        });
        let s = self.sound();
        let what = if effect {
            format!("{} effect", super::params::effect_label(s.effect.kind))
        } else {
            format!("{} modulator", super::params::modulator_label(s.modulator.kind))
        };
        self.status = if on { format!("{what} on: play a key to hear it") } else { format!("{what} off") };
        self.send_sound();
        self.changed();
    }

    fn sound_key_down(&mut self, i: usize, shift: bool) {
        if lists::sound_key_confirms(self, i) {
            return;
        }
        if shift {
            super::sound_list::open(self, i);
            return;
        }
        self.overlay = None;
        self.bank_mut().select(i);
        self.send_sound();
        self.sound_key = Some((i, self.now));
        self.status = format!("Sound {}: {} (hold the key 2 s to save it)", i + 1, self.sound().name);
        self.changed();
    }

    pub(super) fn octave_by(&mut self, d: i32) {
        let next = self.octave + d;
        if !OCTAVES.contains(&next) {
            self.status = format!("The keyboard is already at its {} octave", if d < 0 { "lowest" } else { "highest" });
            return;
        }
        self.octave = next;
        self.status = format!("Keyboard starts at {}", note_name(self.base_note()));
        self.changed();
    }

    /// The parameter encoder `i` changes now, or why it changes nothing.
    pub fn encoder_slot(&self, i: usize) -> Slot {
        let r = screens::row_for(self.mode, self.page(), self.sound(), self.editing());
        match (r.shifted, self.shift()) {
            (Some(sh), true) => sh[i].clone(),
            _ => r.main[i].clone(),
        }
    }

    fn turn(&mut self, i: usize, steps: i32) {
        if steps == 0 || self.naming.is_some() {
            return;
        }
        if lists::turn(self, i, steps) {
            return;
        }
        if super::com::turn(self, i, steps) || super::intake::turn(self, i, steps) {
            return;
        }
        if self.sampling.is_some() {
            super::sampling::turn(self, i, steps);
            return;
        }
        if self.tempo.screen || self.seq.screen && !self.seq.entering {
            let shift = self.shift();
            if self.shift_held {
                self.shift_used = true;
            }
            if self.tempo.screen {
                self.shift_latched = false;
                super::tempo::turn(self, i, steps, shift);
            } else {
                super::sequencer::turn(self, i, steps, shift);
            }
            return;
        }
        if matches!(self.mode, Mode::Tape | Mode::Mixer) {
            let shift = self.shift();
            if self.shift_held {
                self.shift_used = true;
            }
            if self.mode == Mode::Tape || !matches!(self.page(), 0 | 3) {
                self.shift_latched = false;
            }
            super::memories::turned(self, |m| match m.mode {
                Mode::Tape => tape_keys::turn(m, i, steps, shift),
                _ => super::mixer::turn(m, i, steps, shift),
            });
            return;
        }
        let fine = self.shift()
            && screens::row_for(self.mode, self.page(), self.sound(), self.editing()).shifted.is_none()
            || super::sampler::zoomed(self);
        if self.shift_held {
            self.shift_used = true;
        }
        match self.encoder_slot(i) {
            Slot::Dead { name, why } => self.status = format!("{name}: {why}"),
            Slot::Param(p) => self.turn_param(i, p, steps, fine),
        }
    }

    fn turn_param(&mut self, i: usize, p: Param, steps: i32, fine: bool) {
        let mut moved = false;
        self.bank_mut().edit(|s| moved = p.turn(s, steps, fine));
        let s = self.sound();
        let (name, text) = (p.name(s), p.text(s));
        if !moved {
            let end = if steps < 0 { "lowest" } else { "highest" };
            self.status = format!("{name} is already at its {end} ({text})");
            return;
        }
        self.status = format!("{name} {text}{}", super::screens::off_note(s, p));
        let key = (self.mode, self.page(), i);
        if !self.turned.contains(&key) {
            self.turned.push(key);
        }
        self.send_sound();
        self.changed();
    }

    fn velocity(&self, source: Source, position: Option<f32>) -> f32 {
        match source {
            Source::Key(_) => self.key_velocity(),
            Source::Midi => 1.0,
            Source::Touch(_) | Source::Mouse => match (self.touch_velocity(), position) {
                (TouchVelocity::Position, Some(p)) if p.is_finite() => 1.0 - (1.0 - SOFTEST) * p.clamp(0.0, 1.0),
                _ => 1.0,
            },
        }
    }

    fn key_down(&mut self, key: i32, source: Source, position: Option<f32>) {
        if self.held.iter().any(|(s, _)| *s == source) {
            return;
        }
        let note = (self.base_note() + key).clamp(0, 127) as u8;
        if super::sequencer::key(self, note) {
            return;
        }
        super::sampler::key(self, note);
        if self.sampling.as_ref().is_some_and(|s| s.holder.is_none()) {
            let mute = super::sampling::key_down(self);
            if let Some(s) = self.sampling.as_mut().filter(|s| s.recording) {
                s.holder = Some(source);
            }
            if mute {
                self.held.push((source, note));
                return;
            }
        }
        if !super::com::controlling(self) {
            super::record::note(self);
        }
        let velocity = self.velocity(source, position);
        let sounded = self.send(Command::NoteOn { note, velocity });
        self.held.push((source, note));
        self.played = true;
        self.last_note = Some((note, velocity));
        self.status = match &self.audio {
            Ok(_) if sounded => format!("{} at velocity {:.0}", note_name(note as i32), velocity * 100.0),
            Ok(_) => "No sound: the audio queue is full".into(),
            Err(why) => format!("No sound: {why}. MENU, then Settings, chooses an output"),
        };
        if let Some(s) = super::com::played(self, note, velocity) {
            self.status = s;
        }
    }

    fn key_up(&mut self, source: Source) {
        if let Some(s) = self.sampling.as_mut()
            && s.holder == Some(source)
        {
            s.holder = None;
            super::sampling::key_up(self);
        }
        if let Some(i) = self.held.iter().position(|(s, _)| *s == source) {
            let (_, note) = self.held.remove(i);
            if !self.held.iter().any(|(_, n)| *n == note) {
                self.send(Command::NoteOff { note });
            }
            if self.seq.entering {
                super::sequencer::entered(self, note);
            }
        }
    }

    /// Notes held now, for lighting keys.
    pub fn held_notes(&self) -> Vec<u8> {
        self.held.iter().map(|(_, n)| *n).collect()
    }

    /// Lets go of every held note (the window lost focus).
    pub fn release_all(&mut self) {
        for (_, note) in std::mem::take(&mut self.held) {
            self.send(Command::NoteOff { note });
        }
        self.shift_held = false;
        self.tape.combo_held = false;
        super::sequencer::end_entry(self);
        tape_keys::release_all(self);
        super::memories::release_all(self);
        if let Some(s) = self.sampling.as_mut().filter(|s| s.holder.is_some()) {
            s.holder = None;
            super::sampling::key_up(self);
        }
    }

    fn tick(&mut self, now: f64) {
        self.now = now;
        if let Some((i, t)) = self.sound_key
            && now - t >= SAVE_HOLD
        {
            self.sound_key = None;
            lists::save_sound(self, i);
        }
        for e in self.host.take_midi() {
            self.midi_event(e);
        }
        if let Some(c) = self.host.take_ignored() {
            super::settings_page::tell_ignored(self, c);
        }
        super::settings_page::follow_midi(self);
        super::tablet::tick(self);
        super::com::tick(self);
        tape::tick(self);
        super::mixer::tick(self);
        super::mixdown::tick(self);
        super::sampling::pump(self);
        super::intake::pump(self);
        self.level = self.host.peak().max(self.level * 0.8);
        if self.sound().engine.stereo() {
            self.host.scope(&mut self.scope);
        }
        if self.changed_at.is_some_and(|t| now - t >= SAVE_DELAY) {
            self.save_now();
        }
    }

    /// Writes settings and sounds now if anything changed.
    pub fn save_now(&mut self) {
        self.changed_at = None;
        if let Some(dirs) = self.dirs.clone() {
            self.save_error = crate::session::save(self, &dirs).err();
            if let Some(e) = &self.save_error {
                self.status = format!("Not saved: {e}");
            }
        }
    }
}

pub fn note_name(note: i32) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[note.rem_euclid(12) as usize], note.div_euclid(12) - 1)
}
