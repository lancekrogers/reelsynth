use super::lists::{self, ListRow};
use super::model::Model;
use super::types::{Action, Control, Mode, Source};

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
    SoundFolders,
    Save,
    SaveNamed,
    Revert,
    Randomise,
    Help,
    Settings,
    Com(super::com::Page),
    TapeErase,
    SoundPath,
    Tape(Control),
    RecStill,
    PlayBackwards,
    CountIn,
    Rewind,
    Forward,
    Join,
    Slide,
    LoopTake,
    MoveLoop,
    Tapes,
    LiftAll,
    MergeDrop,
    Resample,
    Grid,
    MarkerBack,
    MarkerOn,
    ChopLength,
    ClearMemory(usize),
    SeqChooser,
    Tempo,
    /// Click sync off, while it is on.
    ClickOff,
    Sample,
    /// The sound input of an engine that works on it.
    Input,
    Mute(usize),
    EqBand(usize),
    Mixdowns,
    BounceExport,
    ExportTracks,
    RenameExport,
    MasterEffectChooser,
    MasterEffectToggle,
    Learn,
}

const TAPE_CONTROLS: [Control; 18] = [
    Control::Rec,
    Control::Play,
    Control::Stop,
    Control::ToStart,
    Control::ToEnd,
    Control::Undo,
    Control::Redo,
    Control::Lift,
    Control::Drop,
    Control::Split,
    Control::Sound(0),
    Control::Sound(1),
    Control::Sound(2),
    Control::Sound(3),
    Control::Sound(4),
    Control::Sound(5),
    Control::Sound(6),
    Control::Sound(7),
];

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
            Cmd::SoundFolders,
            Cmd::Save,
            Cmd::SaveNamed,
            Cmd::Revert,
            Cmd::Randomise,
            Cmd::Help,
            Cmd::Settings,
            Cmd::Com(super::com::Page::System),
            Cmd::Com(super::com::Page::Control),
            Cmd::Com(super::com::Page::Devices),
            Cmd::TapeErase,
            Cmd::SoundPath,
            Cmd::RecStill,
            Cmd::PlayBackwards,
            Cmd::CountIn,
            Cmd::Rewind,
            Cmd::Forward,
            Cmd::Join,
            Cmd::Slide,
            Cmd::LoopTake,
            Cmd::MoveLoop,
            Cmd::Tapes,
            Cmd::LiftAll,
            Cmd::MergeDrop,
            Cmd::Resample,
            Cmd::Grid,
            Cmd::MarkerBack,
            Cmd::MarkerOn,
            Cmd::ChopLength,
            Cmd::ClearMemory(0),
            Cmd::ClearMemory(1),
            Cmd::SeqChooser,
            Cmd::Tempo,
            Cmd::Sample,
            Cmd::Input,
            Cmd::MasterEffectChooser,
            Cmd::MasterEffectToggle,
            Cmd::Mixdowns,
            Cmd::BounceExport,
            Cmd::ExportTracks,
            Cmd::RenameExport,
        ]);
        v.extend((0..4).map(Cmd::Mute));
        v.extend((0..3).map(Cmd::EqBand));
        v.extend(TAPE_CONTROLS.map(Cmd::Tape));
        v
    }
}

/// The MENU entries for the current mode: what each does in plain words, and the press, key and
/// touch that do it.
pub fn entries(m: &Model) -> Vec<(Cmd, ListRow)> {
    let mut out = Vec::new();
    let head = |out: &mut Vec<(Cmd, ListRow)>, t: &str| out.push((Cmd::Help, ListRow::heading(t)));
    let sounds = m.mode.has_sounds();
    let output_key = m.skin() != super::types::Skin::Studio;
    let mixdowns_key = if output_key { "the output key, or \\" } else { "MENU only" };
    let settings_key = "MENU only";
    let com_key = |t: usize| {
        if output_key { format!("SHIFT, the output key, T{t}") } else { format!("Shift+\\ then T{t}") }
    };
    let done = super::learn::done(m).len();
    let learn = format!("Lessons: play, record, edit, mix ({done} of {} done)", super::learn::LESSONS.len());
    if m.audio.is_err() {
        head(&mut out, "Learn; no sound output yet");
        out.push((Cmd::Learn, row(&learn, "F12")));
        out.push((Cmd::Settings, row("Settings: choose a sound output", settings_key)));
    } else {
        head(&mut out, "Learn and set up");
        out.push((Cmd::Learn, row(&learn, "F12")));
        out.push((Cmd::Settings, row("Settings: sound output, MIDI, input, velocity", settings_key)));
    }
    head(&mut out, "Mix down and export");
    out.push((Cmd::BounceExport, row("Mix down the tape and export it", "a WAV file, MENU only")));
    out.push((Cmd::Mixdowns, row("Mixdowns: record what you hear, play, export", mixdowns_key)));
    out.push((Cmd::ExportTracks, row("Export the four tracks as WAV files", "MENU only")));
    match m.last_export.as_slice() {
        [one] => {
            let name = one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            out.push((Cmd::RenameExport, row(&format!("Rename the last export ({name})"), "MENU only")));
        }
        _ => out.push((Cmd::RenameExport, row("Rename the last export", "after exporting one file"))),
    }
    if sounds {
        head(&mut out, "Sounds");
        let n = m.bank().selected() + 1;
        let key = if m.sound_mode == Mode::Drum { "F6" } else { "F5" };
        let mode = m.sound_mode.label();
        out.push((Cmd::Revert, row("Undo changes since the last save", &format!("SHIFT then {mode}, or Shift+{key}"))));
        out.push((Cmd::Save, row("Save this sound", &format!("hold key {n} for 2 s"))));
        out.push((Cmd::SaveNamed, row("Name and save this sound", "MENU, then type")));
        out.push((Cmd::SoundChooser, row(&format!("Load another sound into {n}"), &format!("SHIFT then {n}"))));
        let keys = format!("SHIFT then {n}, then T1 to T4");
        out.push((Cmd::SoundFolders, row("Folders of sounds: make, copy into, rename, delete", &keys)));
        out.push((Cmd::Randomise, row("Random engine, effect and modulator values", "MENU only")));
    }
    if m.mode == Mode::Tape {
        tape_entries(m, &mut out);
    }
    head(&mut out, "Play");
    out.push((Cmd::PlayNote, row("Play a note", "tap the keyboard strip, or keys A to K")));
    out.push((
        Cmd::SeqChooser,
        row("Sequencer: note loop, grid, arpeggiator and others", "SHIFT then SEQ, or Shift+F11"),
    ));
    out.push((Cmd::Tempo, row("Tempo, sync, nudge and metronome", "TEMPO, or F10")));
    if m.tempo.click() {
        out.push((Cmd::ClickOff, row("Leave click sync: sound on both sides again", "TEMPO, then a tap on sync")));
    }
    if m.sound().engine.takes_input() {
        out.push((Cmd::Input, row("Sound input: choose it, turn it on", "SAMPLE, or F9")));
        out.push((Cmd::Sample, row("Make this sound a sampler and sample into it", "MENU only")));
    } else {
        if super::intake::uses(m) {
            out.push((Cmd::Input, row("Sound input to follow: choose it, turn it on", "SHIFT then SAMPLE")));
        }
        out.push((Cmd::Sample, row("Sample a sound into this one", "SAMPLE, or F9")));
    }
    if m.mode != Mode::Tape {
        out.push((Cmd::OctaveDown, row("Keyboard an octave down", "OCT -, or Z or Left")));
        out.push((Cmd::OctaveUp, row("Keyboard an octave up", "OCT +, or X or Right")));
        head(&mut out, "Record onto the tape");
        out.push((Cmd::Tape(Control::Rec), row("Arm the tape's track to record", "REC, or R")));
        out.push((Cmd::Tape(Control::Play), row("Play the tape (again: stop)", "PLAY, or Space")));
        out.push((Cmd::Tape(Control::Stop), row("Stop the tape", "STOP")));
    }
    if sounds {
        head(&mut out, "Shape this sound");
        for (i, page) in super::intake::pages(m).iter().enumerate() {
            out.push((Cmd::Page(i), row(&format!("Show the {page}"), &format!("T{}, or F{}", i + 1, i + 1))));
        }
        out.push((Cmd::EngineChooser, row("Change the engine, keep the rest", "SHIFT then T1, or Shift+F1")));
        if !super::intake::has_tuner(m) {
            out.push((Cmd::PlayModeRow, row("Play mode, glide, bend, volume", "SHIFT then T2, or Shift+F2")));
        }
        out.push((Cmd::EffectChooser, row("Choose the effect", "SHIFT then T3, or Shift+F3")));
        out.push((Cmd::EffectToggle, row("Turn the effect on or off", "T3 on the effect screen")));
        out.push((Cmd::ModulatorChooser, row("Choose the modulator", "SHIFT then T4, or Shift+F4")));
        out.push((Cmd::ModulatorToggle, row("Turn the modulator on or off", "T4 on the modulator screen")));
        head(&mut out, "Pick a sound");
        for i in 0..8 {
            let name = &m.bank().slot(i).sound.name;
            out.push((Cmd::Sound(i), row(&format!("Play sound {}: {name}", i + 1), &format!("key {}", i + 1))));
        }
    } else if m.mode == Mode::Mixer {
        head(&mut out, "Mixer");
        for (i, page) in m.mode.pages().iter().enumerate() {
            out.push((Cmd::Page(i), row(&format!("Show {page}"), &format!("T{}, or F{}", i + 1, i + 1))));
        }
        for t in 0..4 {
            let muted = m.mixer.mix.tracks[t].mute;
            let what = if muted { "Hear track {} again" } else { "Mute track {}" }.replace("{}", &(t + 1).to_string());
            let label = format!("{what} ({})", super::mixer::track_label(m, t));
            out.push((Cmd::Mute(t), row(&label, &format!("SHIFT then T{} on the mixer page", t + 1))));
        }
        for (b, band) in ["low", "mid", "high"].iter().enumerate() {
            let on = m.mixer.mix.eq.on[b];
            let label = format!("Turn the EQ {band} band {}", if on { "off" } else { "on" });
            out.push((Cmd::EqBand(b), row(&label, &format!("SHIFT then T{} on the EQ page", b + 1))));
        }
        out.push((Cmd::MasterEffectChooser, row("Choose the master effect", "SHIFT then T3 on its page")));
        let fx = if m.mixer.mix.fx.on { "off" } else { "on" };
        out.push((Cmd::MasterEffectToggle, row(&format!("Turn the master effect {fx}"), "T3 on its page")));
        trick_entries(m, &mut out);
        out.push((Cmd::SoundPath, row("Show the sound path", "SHIFT then MIXER, or Shift+F8")));
        out.push((Cmd::OctaveDown, row("Keyboard an octave down", "OCT -, or Z or Left")));
        out.push((Cmd::OctaveUp, row("Keyboard an octave up", "OCT +, or X or Right")));
    }
    head(&mut out, "MIDI and system");
    let com = [
        (super::com::Page::System, "System: keyboard, MIDI, monitor, channels out"),
        (super::com::Page::Control, "Play other instruments over MIDI (controller)"),
        (super::com::Page::Devices, "MIDI devices: which play here, which are played"),
    ];
    for (i, (page, label)) in com.into_iter().enumerate() {
        out.push((Cmd::Com(page), row(label, &com_key(i + 1))));
    }
    head(&mut out, "Modes");
    for (k, mode) in Mode::ALL.into_iter().enumerate() {
        let what = format!("{} mode", mode.label());
        out.push((Cmd::Mode(mode), row(&what, &format!("{}, or F{}", mode.label(), k + 5))));
    }
    head(&mut out, "Help");
    out.push((Cmd::ShiftLatch, row("Latch SHIFT for the next control", "tap SHIFT, or tap Shift")));
    out.push((Cmd::Help, row("Show what each encoder does", "hold ? or tap it, or the ` key")));
    if super::tablet::is(m) {
        for (cmd, r) in out.iter_mut().filter(|(_, r)| !r.heading) {
            r.detail = super::tablet::menu_detail(*cmd, &r.detail);
        }
    } else if output_key {
        for (_, r) in &mut out {
            r.detail = alt_keys(&r.detail);
        }
    }
    out
}

/// Names Alt and the number row, laid out like the panel's row, for the function keys a laptop
/// often keeps for media.
fn alt_keys(detail: &str) -> String {
    let mut out = String::new();
    let mut rest = detail;
    while let Some(i) = rest.find('F') {
        let (before, from) = rest.split_at(i);
        out.push_str(before);
        let digits: String = from[1..].chars().take_while(char::is_ascii_digit).collect();
        let word = !before.ends_with(|c: char| c.is_alphanumeric());
        let alt = match digits.parse::<u32>().ok().filter(|_| word) {
            Some(n @ 1..=4) => Some(n + 4),
            Some(n @ 5..=8) => Some(n - 4),
            Some(11) => Some(9),
            _ => None,
        };
        match alt {
            Some(n) => out.push_str(&format!("Alt+{n}")),
            None => out.push_str(&from[..1 + digits.len()]),
        }
        rest = &from[1 + digits.len()..];
    }
    out.push_str(rest);
    out
}

fn row(label: &str, detail: &str) -> ListRow {
    ListRow { label: label.into(), detail: detail.into(), ..ListRow::default() }
}

/// Does what a MENU entry says, by the same presses a hand would make.
pub fn run(m: &mut Model, cmd: Cmd) {
    m.overlay = None;
    if !matches!(cmd, Cmd::Settings | Cmd::Help | Cmd::ShiftLatch) {
        m.com.on.page = None;
    }
    let arrows = [Cmd::OctaveDown, Cmd::OctaveUp, Cmd::Rewind, Cmd::Forward, Cmd::MoveLoop];
    if arrows.contains(&cmd) || matches!(cmd, Cmd::MarkerBack | Cmd::MarkerOn) {
        m.tempo.screen = false;
    }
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
                m.status = format!("This is the {} screen", super::intake::pages(m)[i]);
            }
        }
        Cmd::Sound(i) => press(m, Control::Sound(i)),
        Cmd::OctaveDown => press(m, Control::OctaveDown),
        Cmd::OctaveUp => press(m, Control::OctaveUp),
        Cmd::ShiftLatch => {
            m.shift_latched = true;
            m.status = super::coach::shift_status(m).into();
        }
        Cmd::EngineChooser => shifted(m, Control::T(0)),
        Cmd::PlayModeRow => shifted(m, Control::T(1)),
        Cmd::EffectChooser => shifted(m, Control::T(2)),
        Cmd::ModulatorChooser => shifted(m, Control::T(3)),
        Cmd::EffectToggle => toggle(m, 2),
        Cmd::ModulatorToggle => toggle(m, 3),
        Cmd::SoundChooser => {
            let slot = m.bank().selected();
            super::sound_list::open(m, slot);
        }
        Cmd::SoundFolders => {
            let slot = m.bank().selected();
            super::sound_list::open_folders(m, slot);
        }
        Cmd::Save => {
            let i = m.bank().selected();
            lists::save_sound(m, i);
        }
        Cmd::SaveNamed => {
            let slot = m.bank().selected();
            let mode = m.sound_mode;
            super::naming::start(m, super::naming::NameTarget::Sound { mode, slot });
        }
        Cmd::Revert => shifted(m, Control::Mode(m.sound_mode)),
        Cmd::Randomise => lists::randomise(m),
        Cmd::SeqChooser => lists::open_chooser(m, super::types::Chooser::Sequencer),
        Cmd::Tempo => super::tempo::press(m),
        Cmd::ClickOff => super::sync::leave(m),
        Cmd::Sample => super::sampling::open(m, 0),
        Cmd::Input => super::intake::open_screen(m),
        Cmd::Help => press(m, Control::Help),
        Cmd::Settings => super::settings_page::open(m),
        Cmd::Com(page) => super::com::open(m, page),
        Cmd::Learn => super::learn::nav(m, super::learn::Nav::List),
        Cmd::TapeErase => super::tape_keys::erase_prompt(m),
        Cmd::SoundPath => shifted(m, Control::Mode(Mode::Mixer)),
        Cmd::Tape(c) => press(m, c),
        Cmd::RecStill => super::tape_keys::rec_still(m),
        Cmd::PlayBackwards => shifted(m, Control::Play),
        Cmd::CountIn => {
            m.tape.count_in = !m.tape.count_in;
            let beats = super::tape::beats(m);
            super::tape::send(m, reel_tape::TapeCmd::CountIn { beats, bpm: m.tempo.bpm as f32 });
            m.status = format!("Count-in before recording {}", if m.tape.count_in { "on" } else { "off" });
        }
        Cmd::Rewind => press(m, Control::OctaveDown),
        Cmd::Forward => press(m, Control::OctaveUp),
        Cmd::Join => shifted(m, Control::Split),
        Cmd::Slide => m.status = "Hold SHIFT and turn the blue encoder to slide the take under the head".into(),
        Cmd::LoopTake => shifted(m, Control::Sound(2)),
        Cmd::MoveLoop => shifted(m, Control::OctaveUp),
        Cmd::Tapes => super::browser::open(m),
        Cmd::LiftAll => shifted(m, Control::Lift),
        Cmd::MergeDrop => shifted(m, Control::Drop),
        Cmd::Resample => super::onto_tape::resample(m),
        Cmd::Grid => shifted(m, Control::Stop),
        Cmd::MarkerBack => shifted(m, Control::OctaveDown),
        Cmd::MarkerOn => shifted(m, Control::OctaveUp),
        Cmd::ChopLength => shifted(m, Control::Sound(5)),
        Cmd::ClearMemory(i) => shifted(m, Control::Sound(super::memories::FIRST_KEY + i)),
        Cmd::Mixdowns => super::mixdown::open(m),
        Cmd::BounceExport => super::export::open(m, super::export::What::Bounce),
        Cmd::ExportTracks => super::export::open(m, super::export::What::Tracks),
        Cmd::RenameExport if m.last_export.len() == 1 => {
            super::naming::start(m, super::naming::NameTarget::RenameExport)
        }
        Cmd::RenameExport => m.status = "Export a single file first; then it can be renamed here".into(),
        Cmd::Mute(t) => mixer_page(m, 0, Some(t)),
        Cmd::EqBand(b) => mixer_page(m, 1, Some(b)),
        Cmd::MasterEffectChooser => mixer_page(m, 2, Some(2)),
        Cmd::MasterEffectToggle => mixer_page(m, 2, None),
    }
}

fn tape_entries(m: &Model, out: &mut Vec<(Cmd, ListRow)>) {
    let t = super::tape::track(m) + 1;
    let h = |out: &mut Vec<(Cmd, ListRow)>, text: &str| out.push((Cmd::Help, ListRow::heading(text)));
    h(out, "Record and play");
    out.push((Cmd::Tape(Control::Rec), row(&format!("Arm track {t} to record (again: disarm)"), "REC, or R")));
    out.push((Cmd::Tape(Control::Play), row("Play the tape (again: stop)", "PLAY, or Space")));
    out.push((Cmd::Tape(Control::Stop), row("Stop the tape", "STOP")));
    let undo = m.tape.undo_name().unwrap_or_else(|| "Undo (nothing to undo yet)".into());
    out.push((Cmd::Tape(Control::Undo), row(&undo, "TAPE then <<, or Ctrl+Z")));
    let redo = m.tape.redo_name().unwrap_or_else(|| "Redo (nothing to redo)".into());
    out.push((Cmd::Tape(Control::Redo), row(&redo, "TAPE then >>, or Ctrl+Shift+Z")));
    out.push((Cmd::Resample, row(&format!("Resample everything heard onto track {t}"), "MENU only, then PLAY")));
    out.push((Cmd::RecStill, row("Record with the reels still, moved by blue", "MENU only")));
    out.push((Cmd::PlayBackwards, row("Play the tape backwards", "SHIFT then PLAY")));
    let count = if m.tape.count_in { "on" } else { "off" };
    out.push((Cmd::CountIn, row(&format!("Count-in before recording ({count})"), "MENU only")));
    h(out, "Move on the tape");
    out.push((Cmd::Rewind, row("Rewind (tap to keep going)", "<< REW, or Left or Z")));
    out.push((Cmd::Forward, row("Wind forward (tap to keep going)", "FWD >>, or Right or X")));
    out.push((Cmd::Tape(Control::ToStart), row("Go to the start", "STOP then <<, or Home")));
    out.push((Cmd::Tape(Control::ToEnd), row("Go to the end of the last take", "STOP then >>, or End")));
    let grid = super::grid::name(m);
    out.push((Cmd::MarkerBack, row("Back to the beat marker before", "SHIFT then << (loop off)")));
    out.push((Cmd::MarkerOn, row("On to the next beat marker", "SHIFT then >> (loop off)")));
    out.push((Cmd::Grid, row(&format!("Beat markers: {grid} apart; finer"), "SHIFT then STOP")));
    h(out, &format!("Edit track {t}"));
    for (i, page) in m.mode.pages().iter().enumerate() {
        out.push((Cmd::Page(i), row(&format!("Work on {page}"), &format!("T{}, or F{}", i + 1, i + 1))));
    }
    let looped = m.tape.live.looping && m.tape.live.loop_in.is_some() && m.tape.live.loop_out.is_some();
    let lift = if looped { "Lift what is between the loop points" } else { "Lift the take under the head" };
    out.push((Cmd::Tape(Control::Lift), row(lift, "LIFT, or 9")));
    let all = if looped {
        "Lift between the loop points on all tracks"
    } else {
        "Lift the takes under the head on all tracks"
    };
    out.push((Cmd::LiftAll, row(all, "SHIFT then LIFT")));
    let what = super::onto_tape::words(m);
    out.push((Cmd::Tape(Control::Drop), row(&format!("Drop at the head ({what})"), "DROP, or 0")));
    out.push((Cmd::MergeDrop, row(&format!("Drop all that is lifted merged onto track {t}"), "SHIFT then DROP")));
    out.push((Cmd::Tape(Control::Split), row("Split the take at the head", "SPLIT, or -")));
    out.push((Cmd::Join, row("Join the take with the next one", "SHIFT then SPLIT")));
    out.push((Cmd::Slide, row("Slide the take under the head", "SHIFT and turn blue")));
    out.push((Cmd::TapeErase, row("Erase a track", "MENU only")));
    out.push((Cmd::Tapes, row("Tapes: load, new, rename, erase; style", "SHIFT then TAPE")));
    h(out, "Loop and tricks");
    out.push((Cmd::Tape(Control::Sound(0)), row("Set loop in at the head", "key 1")));
    out.push((Cmd::Tape(Control::Sound(1)), row("Set loop out at the head", "key 2")));
    out.push((Cmd::Tape(Control::Sound(2)), row("Loop on or off", "key 3")));
    out.push((Cmd::LoopTake, row("Loop the take under the head", "SHIFT then 3")));
    out.push((Cmd::MoveLoop, row("Move the loop ahead by its length", "SHIFT then << or >>")));
    out.push((Cmd::Tape(Control::Sound(3)), row("Break: silence the tape, keep time", "hold key 4, or tap it")));
    out.push((Cmd::Tape(Control::Sound(4)), row("Reverse while held", "hold key 5, or tap it")));
    trick_entries(m, out);
}

/// The chop and the memories, which tape and mixer mode share.
fn trick_entries(m: &Model, out: &mut Vec<(Cmd, ListRow)>) {
    let chop = format!("Chop: repeat {} of the tape in time", super::chop::name(m));
    out.push((Cmd::Tape(Control::Sound(5)), row(&chop, "hold key 6, or tap it")));
    out.push((Cmd::ChopLength, row("Change the chop's length", "SHIFT then 6")));
    for i in 0..super::memories::COUNT {
        let (n, key) = (i + 1, super::memories::FIRST_KEY + i);
        let what = format!("Memory {n}: {}", super::memories::contents(m, i));
        out.push((Cmd::Tape(Control::Sound(key)), row(&what, &format!("hold key {}, or tap it", key + 1))));
        out.push((Cmd::ClearMemory(i), row(&format!("Clear memory {n}"), &format!("SHIFT then {}", key + 1))));
    }
}

/// Goes to mixer `page`, then presses SHIFT + T(`shifted`), or T3 again for the effect.
fn mixer_page(m: &mut Model, page: usize, shifted: Option<usize>) {
    if m.mode != Mode::Mixer {
        m.act(Action::Press(Control::Mode(Mode::Mixer)));
        m.act(Action::Release(Control::Mode(Mode::Mixer)));
    }
    if m.page() != page || m.mixer.path {
        m.act(Action::Press(Control::T(page)));
        m.act(Action::Release(Control::T(page)));
    }
    let t = match shifted {
        Some(i) => {
            m.shift_latched = true;
            i
        }
        None => 2,
    };
    m.act(Action::Press(Control::T(t)));
    m.act(Action::Release(Control::T(t)));
}

fn toggle(m: &mut Model, page: usize) {
    if m.page() != page {
        m.act(Action::Press(Control::T(page)));
        m.act(Action::Release(Control::T(page)));
    }
    m.act(Action::Press(Control::T(page)));
    m.act(Action::Release(Control::T(page)));
}
