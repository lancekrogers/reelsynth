use super::lists::{self, ListRow};
use super::model::Model;
use super::types::{Action, Chooser, Control, Mode, Source};

/// Everything the panel can do, as the MENU sheet lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    PlayNote,
    Mode(Mode),
    Page(usize),
    Sound(usize),
    OctaveDown,
    OctaveUp,
    ShiftLatch,
    EngineChooser,
    PlayModeRow,
    EffectChooser,
    ModulatorChooser,
    EffectToggle,
    ModulatorToggle,
    SoundChooser,
    Save,
    Revert,
    Randomise,
    Help,
    Settings,
    TapeErase,
    SoundPath,
}

impl Cmd {
    pub fn all() -> Vec<Cmd> {
        let mut v = vec![Cmd::PlayNote];
        v.extend(Mode::ALL.map(Cmd::Mode));
        v.extend((0..4).map(Cmd::Page));
        v.extend((0..8).map(Cmd::Sound));
        v.extend([
            Cmd::OctaveDown,
            Cmd::OctaveUp,
            Cmd::ShiftLatch,
            Cmd::EngineChooser,
            Cmd::PlayModeRow,
            Cmd::EffectChooser,
            Cmd::ModulatorChooser,
            Cmd::EffectToggle,
            Cmd::ModulatorToggle,
            Cmd::SoundChooser,
            Cmd::Save,
            Cmd::Revert,
            Cmd::Randomise,
            Cmd::Help,
            Cmd::Settings,
            Cmd::TapeErase,
            Cmd::SoundPath,
        ]);
        v
    }
}

/// The MENU entries for the current mode: what each does in plain words, and the press, key and
/// touch that do it.
pub fn entries(m: &Model) -> Vec<(Cmd, ListRow)> {
    let mut out = Vec::new();
    let head = |out: &mut Vec<(Cmd, ListRow)>, t: &str| out.push((Cmd::Help, ListRow::heading(t)));
    let sounds = m.mode.has_sounds();
    if m.audio.is_err() {
        head(&mut out, "No sound output yet");
        out.push((Cmd::Settings, row("Settings: choose a sound output", "MENU only")));
    } else {
        head(&mut out, "Setup");
        out.push((Cmd::Settings, row("Settings: sound output, MIDI, input, velocity", "MENU only")));
    }
    if sounds {
        head(&mut out, "Sounds");
        let n = m.bank().selected() + 1;
        let key = if m.sound_mode == Mode::Drum { "F6" } else { "F5" };
        let mode = m.sound_mode.label();
        out.push((Cmd::Revert, row("Undo changes since the last save", &format!("SHIFT then {mode}, or Shift+{key}"))));
        out.push((Cmd::Save, row("Save this sound", &format!("hold key {n} for 2 s"))));
        out.push((Cmd::SoundChooser, row(&format!("Load another sound into {n}"), &format!("SHIFT then {n}"))));
        out.push((Cmd::Randomise, row("Random engine, effect and modulator values", "MENU only")));
    }
    head(&mut out, "Play");
    out.push((Cmd::PlayNote, row("Play a note", "tap the keyboard strip, or keys A to K")));
    out.push((Cmd::OctaveDown, row("Keyboard an octave down", "OCT -, or Z or Left")));
    out.push((Cmd::OctaveUp, row("Keyboard an octave up", "OCT +, or X or Right")));
    if sounds {
        head(&mut out, "Shape this sound");
        for (i, page) in m.mode.pages().iter().enumerate() {
            out.push((Cmd::Page(i), row(&format!("Show the {page}"), &format!("T{}, or F{}", i + 1, i + 1))));
        }
        out.push((Cmd::EngineChooser, row("Change the engine, keep the rest", "SHIFT then T1, or Shift+F1")));
        out.push((Cmd::PlayModeRow, row("Play mode, glide, bend, volume", "SHIFT then T2, or Shift+F2")));
        out.push((Cmd::EffectChooser, row("Choose the effect", "SHIFT then T3, or Shift+F3")));
        out.push((Cmd::EffectToggle, row("Turn the effect on or off", "T3 on the effect screen")));
        out.push((Cmd::ModulatorChooser, row("Choose the modulator", "SHIFT then T4, or Shift+F4")));
        out.push((Cmd::ModulatorToggle, row("Turn the modulator on or off", "T4 on the modulator screen")));
        head(&mut out, "Pick a sound");
        for i in 0..8 {
            let name = &m.bank().slot(i).sound.name;
            out.push((Cmd::Sound(i), row(&format!("Play sound {}: {name}", i + 1), &format!("key {}", i + 1))));
        }
    } else {
        head(&mut out, if m.mode == Mode::Tape { "Tape" } else { "Mixer" });
        for (i, page) in m.mode.pages().iter().enumerate() {
            out.push((Cmd::Page(i), row(&format!("Show {page}"), &format!("T{}, or F{}", i + 1, i + 1))));
        }
        out.push((Cmd::TapeErase, row("Erase a track", "SHIFT then TAPE, or Shift+F7")));
        out.push((Cmd::SoundPath, row("Show the sound path", "SHIFT then MIXER, or Shift+F8")));
    }
    head(&mut out, "Modes");
    for (k, mode) in Mode::ALL.into_iter().enumerate() {
        let what = format!("{} mode", mode.label());
        out.push((Cmd::Mode(mode), row(&what, &format!("{}, or F{}", mode.label(), k + 5))));
    }
    head(&mut out, "Help");
    out.push((Cmd::ShiftLatch, row("Latch SHIFT for the next control", "tap SHIFT, or tap Shift")));
    out.push((Cmd::Help, row("Show what each encoder does", "hold ? or tap it, or the ` key")));
    out
}

fn row(label: &str, detail: &str) -> ListRow {
    ListRow { label: label.into(), detail: detail.into(), ..ListRow::default() }
}

/// Does what a MENU entry says, by the same presses a hand would make.
pub fn run(m: &mut Model, cmd: Cmd) {
    m.overlay = None;
    let press = |m: &mut Model, c: Control| {
        m.act(Action::Press(c));
        m.act(Action::Release(c));
    };
    let shifted = |m: &mut Model, c: Control| {
        m.shift_latched = true;
        press(m, c);
    };
    match cmd {
        Cmd::PlayNote => {
            m.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
            m.act(Action::KeyUp { source: Source::Mouse });
            if m.audio.is_ok() {
                m.status = format!("{}; now tap the keyboard strip or press A to K", m.status);
            }
        }
        Cmd::Mode(mode) => press(m, Control::Mode(mode)),
        Cmd::Page(i) => {
            if m.page() != i {
                press(m, Control::T(i));
            } else {
                m.status = format!("This is the {} screen", m.mode.pages()[i]);
            }
        }
        Cmd::Sound(i) => press(m, Control::Sound(i)),
        Cmd::OctaveDown => press(m, Control::OctaveDown),
        Cmd::OctaveUp => press(m, Control::OctaveUp),
        Cmd::ShiftLatch => {
            m.shift_latched = true;
            m.status = "SHIFT latched for the next control".into();
        }
        Cmd::EngineChooser => shifted(m, Control::T(0)),
        Cmd::PlayModeRow => shifted(m, Control::T(1)),
        Cmd::EffectChooser => shifted(m, Control::T(2)),
        Cmd::ModulatorChooser => shifted(m, Control::T(3)),
        Cmd::EffectToggle => toggle(m, 2),
        Cmd::ModulatorToggle => toggle(m, 3),
        Cmd::SoundChooser => {
            let slot = m.bank().selected();
            lists::open_chooser(m, Chooser::Sound { slot });
        }
        Cmd::Save => {
            let i = m.bank().selected();
            lists::save_sound(m, i);
        }
        Cmd::Revert => shifted(m, Control::Mode(m.sound_mode)),
        Cmd::Randomise => lists::randomise(m),
        Cmd::Help => press(m, Control::Help),
        Cmd::Settings => super::settings_page::open(m),
        Cmd::TapeErase => shifted(m, Control::Mode(Mode::Tape)),
        Cmd::SoundPath => shifted(m, Control::Mode(Mode::Mixer)),
    }
}

fn toggle(m: &mut Model, page: usize) {
    if m.page() != page {
        m.act(Action::Press(Control::T(page)));
        m.act(Action::Release(Control::T(page)));
    }
    m.act(Action::Press(Control::T(page)));
    m.act(Action::Release(Control::T(page)));
}
