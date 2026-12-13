use super::coach;
use super::lists::{self, ListRow};
use super::model::{Model, note_name};
use super::screens::{self, Encoder};
use super::types::{Control, Mode, Overlay};
use reel_core::Sound;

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
    pub audio_ok: bool,
    pub sound: Sound,
    pub picture_page: usize,
    pub time: f64,
}

impl View {
    pub fn of(m: &Model) -> View {
        let shift = m.shift();
        let page = m.page();
        let s = m.sound().clone();
        let encoders = screens::encoders(m.mode, page, &s, shift);
        let list = lists::rows(m).map(|(title, rows)| ListView {
            title,
            rows,
            sel: lists::selected(m).unwrap_or(0),
            menu: matches!(m.overlay, Some(Overlay::Menu { .. })),
        });
        let sounds = m.mode.has_sounds();
        View {
            coach: coach::line(m),
            status: m.status.clone(),
            title: screens::title(m.mode, page, &s, shift),
            sound_name: format!("{} {}: {}", m.sound_mode.label(), m.bank().selected() + 1, s.name),
            mode: m.mode,
            page,
            page_names: m.mode.pages(),
            help: m.help.then(|| encoders.clone().map(|e| e.help)),
            encoders,
            shift: if m.shift_held {
                Light::Lit
            } else if m.shift_latched {
                Light::Armed
            } else {
                Light::Off
            },
            list,
            sound_keys: std::array::from_fn(
                |i| if sounds { m.bank().slot(i).sound.name.clone() } else { String::new() },
            ),
            selected_sound: sounds.then(|| m.bank().selected()),
            base_note: m.base_note(),
            octave_label: note_name(m.base_note()),
            held: m.held_notes(),
            velocity: m.last_note.map(|(n, v)| format!("{} vel {:.0}", note_name(n as i32), v * 100.0)),
            level: m.level,
            audio_ok: m.audio.is_ok(),
            sound: s,
            picture_page: if sounds { page } else { 9 },
            time: m.now,
        }
    }

    /// How a control is lit in this view.
    pub fn light(&self, c: Control) -> Light {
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
