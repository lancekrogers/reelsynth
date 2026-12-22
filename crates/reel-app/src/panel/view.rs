use super::coach;
use super::lists::{self, ListRow};
use super::model::{Model, note_name};
use super::screens::{self, Encoder};
use super::tape::{self, TapeView};
use super::types::{Control, Mode, Overlay};
use reel_core::Sound;

/// What keys 1-8 do in tape mode.
pub const TRICKS: [&str; 8] = ["loop in", "loop out", "loop", "break", "reverse", "chop", "memory 1", "memory 2"];

/// How a key or button is lit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Off,
    /// In effect (the mode, the page, the chosen sound).
    Lit,
    /// Waiting for the next press (SHIFT latched).
    Armed,
    /// Does nothing useful here yet.
    Dim,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListView {
    pub title: String,
    pub rows: Vec<ListRow>,
    pub sel: usize,
    pub menu: bool,
}

/// Everything the window draws, taken from the model.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub coach: String,
    pub status: String,
    pub title: String,
    pub sound_name: String,
    pub mode: Mode,
    pub page: usize,
    pub page_names: [&'static str; 4],
    pub encoders: [Encoder; 4],
    pub shift: Light,
    pub help: Option<[String; 4]>,
    pub list: Option<ListView>,
    pub sound_keys: [String; 8],
    pub selected_sound: Option<usize>,
    pub base_note: i32,
    pub octave_label: String,
    pub held: Vec<u8>,
    pub velocity: Option<String>,
    pub level: f32,
    /// The newest output frames while a stereo engine is shown; empty otherwise.
    pub scope: Vec<reel_dsp::Frame>,
    pub audio_ok: bool,
    /// The number this machine's bit patterns are drawn from.
    pub machine: u64,
    pub sound: Sound,
    pub picture_page: usize,
    /// The drum sampler's hit shaper is on screen.
    pub shaping: bool,
    pub time: f64,
    /// Tape position, state, speed and loop, shown in every mode.
    pub readout: String,
    pub tape: Option<TapeView>,
    pub lights: Vec<(Control, Light)>,
    pub oct_labels: [String; 2],
    /// A name is being typed: keys type letters instead of playing.
    pub typing: bool,
    pub naming: Option<super::naming::Naming>,
    pub wave: Option<super::wave::WaveView>,
    /// The key whose sound is edited, where every key has one, and its name.
    pub key: Option<(usize, String)>,
    /// The system settings, controller or devices on screen.
    pub com: Option<super::com::ComView>,
    pub seq: Option<super::sequencer::SeqView>,
    pub tempo: Option<super::tempo::TempoView>,
    /// Click sync splits the output, and this screen is not the one that ends it.
    pub split: bool,
    pub input: Option<super::intake::InputView>,
    /// What drives the modulator now.
    pub modulator: super::modulators::ModLive,
    pub mixer: Option<super::mixer::MixerView>,
    /// The volume knob, 0 to 1.
    pub volume: f32,
    /// TAPE was pressed in tape mode: the arrows undo and redo.
    pub tape_combo: bool,
    /// Large words over the display about the tape.
    pub banner: Option<super::record::Banner>,
    /// Keys whose press is the next step, drawn pulsing.
    pub pulse: Vec<Control>,
    /// What the keys do while the list of sounds is open.
    pub folders: Option<super::folders::FoldersView>,
    /// Buttons for the list of sounds, where it covers the keys.
    pub list_keys: Vec<super::folders::ListKey>,
    /// LEARN's buttons: the offer on the display, or the lesson's beside the coach line.
    pub learn: Vec<(super::learn::Nav, &'static str)>,
}

impl View {
    /// The coach line as a layout shows it: where the list of sounds hides the status, how its
    /// last job ended, and where it hides the keys, what its buttons do.
    pub fn coach_for(&self, shows_status: bool, shows_keys: bool) -> &str {
        match self.folders.as_ref().filter(|f| f.hints[0] == self.coach) {
            Some(f) if !shows_status && f.said.is_some() => f.said.as_deref().unwrap_or_default(),
            Some(f) if !shows_keys => &f.hints[1],
            _ => &self.coach,
        }
    }

    pub fn of(m: &Model) -> View {
        super::types::hardware_names(m.skin() != super::types::Skin::Studio);
        let shift = m.shift();
        let page = m.page();
        let s = m.sound().clone();
        let screen = super::folders::encoders(m)
            .or_else(|| super::com::encoders(m, shift))
            .or_else(|| super::sampling::encoders(m))
            .or_else(|| super::intake::encoders(m))
            .or_else(|| super::tempo::encoders(m))
            .or_else(|| super::sequencer::encoders(m, shift))
            .or_else(|| super::mixer::encoders(m, shift));
        let encoders = match screen {
            Some(e) => e,
            None if m.mode == Mode::Tape => tape::encoders(m, shift),
            None => screens::encoders(m.mode, page, &s, shift, m.editing()),
        };
        let list = lists::rows(m).map(|(title, rows)| ListView {
            title: super::learn::coach(m).unwrap_or(title),
            rows,
            sel: lists::selected(m).unwrap_or(0),
            menu: matches!(m.overlay, Some(Overlay::Menu { .. })),
        });
        let sounds = m.mode.has_sounds();
        let s_keyed = s.engine.keyed();
        let com = super::com::view(m);
        let mut v = View {
            volume: m.mixer.mix.volume / reel_dsp::mix::MAX_LEVEL,
            tape_combo: m.tape.combo,
            banner: card(m).or_else(|| super::record::banner(m)),
            pulse: if m.learn.run.is_some() { super::learn::outlined(m) } else { super::record::pulsing(m) },
            learn: super::learn::buttons(m),
            folders: super::folders::view(m),
            list_keys: super::folders::keys(m),
            coach: coach::line(m),
            status: m.status.clone(),
            title: if m.sampling.is_some() && m.overlay.is_none() {
                format!("Sampling into the {}", super::params::engine_label(s.engine).to_lowercase())
            } else if let Some(t) = super::folders::title(m)
                .or_else(|| super::com::title(m))
                .or_else(|| super::intake::title(m))
                .or_else(|| super::tempo::title(m))
                .or_else(|| super::sequencer::title(m))
                .or_else(|| super::mixer::title(m))
            {
                t
            } else {
                screens::title(m.mode, page, &s, shift, m.editing())
            },
            sound_name: format!(
                "{} {}: {}{}",
                m.sound_mode.label(),
                m.bank().selected() + 1,
                s.name,
                if m.bank().slot(m.bank().selected()).changed() { " (edited)" } else { "" }
            ),
            mode: m.mode,
            page,
            page_names: if super::sound_list::slot(m).is_some() {
                super::folders::T_NAMES
            } else if com.is_some() {
                super::com::PAGES
            } else {
                super::intake::pages(m)
            },
            help: m.help.then(|| encoders.clone().map(|e| e.help)),
            encoders,
            shift: if m.shift_held {
                Light::Lit
            } else if m.shift_latched || m.seq.entry_latched {
                Light::Armed
            } else {
                Light::Off
            },
            list,
            sound_keys: std::array::from_fn(|i| {
                if sounds {
                    m.bank().slot(i).sound.name.clone()
                } else if matches!(m.mode, Mode::Tape | Mode::Mixer) {
                    TRICKS[i].into()
                } else {
                    String::new()
                }
            }),
            selected_sound: sounds.then(|| m.bank().selected()),
            base_note: m.base_note(),
            octave_label: note_name(m.base_note()),
            held: m.held_notes(),
            velocity: m.last_note.map(|(n, v)| format!("{} vel {:.0}", note_name(n as i32), v * 100.0)),
            level: m.level,
            scope: if s.engine.stereo() { m.scope.to_vec() } else { Vec::new() },
            audio_ok: m.audio.is_ok(),
            machine: m.host.machine(),
            shaping: super::hits::here(m.mode, page, &s) && !m.hit_envelope,
            sound: s,
            picture_page: if sounds { page } else { 9 },
            time: m.now,
            readout: tape::readout(m),
            tape: (m.mode == Mode::Tape).then(|| tape::picture(m)),
            lights: tape_lights(m),
            oct_labels: if let Some(l) = super::tempo::arrow_labels(m).or_else(|| super::sequencer::arrow_labels(m)) {
                l
            } else if m.mode == Mode::Tape && !super::com::controlling(m) {
                ["<< REW".into(), "FWD >>".into()]
            } else {
                ["OCT -".into(), "OCT +".into()]
            },
            typing: m.naming.is_some(),
            naming: m.naming.clone(),
            wave: super::wave::of(m),
            key: (sounds && s_keyed).then(|| (m.slice, super::sampler::key_name(m, m.slice))),
            com,
            seq: super::sequencer::view(m),
            tempo: super::tempo::view(m),
            split: m.tempo.click() && !m.tempo.screen,
            input: super::intake::view(m),
            modulator: super::modulators::live(m),
            mixer: super::mixer::view(m),
        };
        if super::tablet::is(m) {
            v.without_computer_keys();
        }
        v
    }

    fn without_computer_keys(&mut self) {
        let clean = |t: &mut String| *t = super::tablet::words(std::mem::take(t));
        clean(&mut self.coach);
        clean(&mut self.status);
        if let Some(l) = self.list.as_mut() {
            clean(&mut l.title);
            for r in &mut l.rows {
                clean(&mut r.label);
                clean(&mut r.detail);
            }
        }
        if let Some(b) = self.banner.as_mut() {
            clean(&mut b.title);
            clean(&mut b.sub);
        }
    }

    /// How a control is lit in this view.
    pub fn light(&self, c: Control) -> Light {
        if let Some((_, l)) = self.lights.iter().find(|(k, _)| *k == c) {
            return *l;
        }
        match c {
            Control::Mode(m) if m == self.mode => Light::Lit,
            Control::T(i) if i == self.page => Light::Lit,
            Control::Sound(i) if self.selected_sound == Some(i) => Light::Lit,
            Control::Sound(_) if self.selected_sound.is_none() => Light::Dim,
            Control::Shift => self.shift,
            Control::Help if self.help.is_some() => Light::Lit,
            Control::Menu if self.list.as_ref().is_some_and(|l| l.menu) => Light::Lit,
            _ => Light::Off,
        }
    }
}

/// How the transport, edit and trick keys are lit.
fn tape_lights(m: &Model) -> Vec<(Control, Light)> {
    let t = &m.tape;
    let l = &t.live;
    let on = |b: bool| if b { Light::Lit } else { Light::Off };
    let mut v = super::folders::lights(m);
    v.extend(super::com::lights(m));
    v.extend([
        (
            Control::Rec,
            if l.recording.is_some() {
                Light::Lit
            } else if l.armed.is_some() {
                Light::Armed
            } else {
                Light::Off
            },
        ),
        (Control::Play, on(l.rolling())),
        (Control::Stop, if t.stop_latched { Light::Armed } else { Light::Off }),
    ]);
    let tape_mode = m.mode == Mode::Tape;
    for c in [Control::Lift, Control::Drop, Control::Split] {
        v.push((c, if tape_mode || m.mode.has_sounds() && c != Control::Split { Light::Off } else { Light::Dim }));
    }
    v.push((Control::Sample, if m.intake.screen { Light::Armed } else { on(m.sampling.is_some() || m.intake.on) }));
    v.push((Control::Tempo, if m.tempo.click() { Light::Armed } else { on(m.tempo.screen) }));
    v.push((Control::Seq, if m.seq.entering { Light::Armed } else { on(m.seq.on) }));
    if tape_mode || m.mode == Mode::Mixer {
        v.push((Control::Sound(2), on(l.looping)));
        v.push((Control::Sound(3), if t.brk_latched { Light::Armed } else { on(l.brk) }));
        v.push((Control::Sound(4), if t.rev_latched { Light::Armed } else { on(l.trick_reverse) }));
        for i in [0, 1] {
            v.push((Control::Sound(i), Light::Off));
        }
        v.push((Control::Sound(5), if t.chop_latched { Light::Armed } else { on(l.chop) }));
        for i in 0..super::memories::COUNT {
            v.push((Control::Sound(super::memories::FIRST_KEY + i), super::memories::light(m, i)));
        }
    }
    if tape_mode {
        v.push((Control::T(tape::track(m)), Light::Lit));
    }
    v
}

/// What help said about the last control pressed, or what a press off the lesson's step was.
fn card(m: &Model) -> Option<super::record::Banner> {
    let (title, sub) = m.learn.card.clone().or_else(|| super::learn::note(m))?;
    Some(super::record::Banner { title, sub, tone: super::record::Tone::Info, big: true, slim: false })
}
