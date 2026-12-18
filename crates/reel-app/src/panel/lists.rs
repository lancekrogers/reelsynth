use super::browser;
use super::menu;
use super::model::Model;
use super::params::{effect_label, engine_label, modulator_label};
use super::settings_page;
use super::types::{Chooser, Overlay, RowAction};
use reel_core::{Bank, EffectKind, ModKind, Module, Presets, Sound, Stamp};
use reel_dsp::Kind;
use std::path::PathBuf;

/// A row of a list on screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListRow {
    pub label: String,
    /// Drawn at the right: a value, or the keys that do the same.
    pub detail: String,
    pub heading: bool,
    /// In use now.
    pub mark: bool,
    /// Shown, but cannot be used (a missing device).
    pub dim: bool,
    /// Left/Right change its value.
    pub value: bool,
    /// One of several to choose from: drawn with a mark that fills when in use.
    pub choice: bool,
    /// A heading that may need up to three lines, such as a file's full path.
    pub tall: bool,
}

impl ListRow {
    pub fn heading(label: &str) -> ListRow {
        ListRow { label: label.into(), heading: true, ..ListRow::default() }
    }

    pub fn tall(label: &str) -> ListRow {
        ListRow { tall: true, ..ListRow::heading(label) }
    }
}

/// A whole sound the sound chooser offers.
#[derive(Clone, Debug)]
pub struct Choice {
    pub label: String,
    pub sound: Option<Sound>,
    pub file: Option<PathBuf>,
}

/// The list shown over the screen: its title and rows.
pub fn rows(m: &Model) -> Option<(String, Vec<ListRow>)> {
    match m.overlay? {
        Overlay::Menu { .. } => Some(("MENU".into(), menu::entries(m).into_iter().map(|(_, r)| r).collect())),
        Overlay::Settings { .. } => {
            Some(("Settings".into(), settings_page::rows(m).into_iter().map(|(_, r)| r).collect()))
        }
        Overlay::Choose { what, .. } => Some(chooser_rows(m, what)),
        Overlay::Tapes { .. } => Some(("Tapes".into(), browser::entries(m).into_iter().map(|(_, r)| r).collect())),
        Overlay::Files { .. } => Some(("Load a WAV file".into(), super::sampling::file_rows(m))),
        Overlay::Mixdown { .. } => {
            Some(("Mixdowns".into(), super::mixdown::entries(m).into_iter().map(|(_, r)| r).collect()))
        }
        Overlay::Export { .. } => {
            Some(("Export".into(), super::export::entries(m).into_iter().map(|(_, r)| r).collect()))
        }
        Overlay::Lessons { .. } => Some(("LEARN".into(), super::learn::rows(m))),
    }
}

fn chooser_rows(m: &Model, what: Chooser) -> (String, Vec<ListRow>) {
    let s = m.sound();
    let pick = |label: &str, mark: bool| ListRow { label: label.into(), mark, choice: true, ..ListRow::default() };
    match what {
        Chooser::Engine => (
            "Engine (keeps the effect and modulator)".into(),
            Kind::ALL.map(|k| pick(engine_label(k), k == s.engine)).to_vec(),
        ),
        Chooser::Effect if m.mode == super::types::Mode::Mixer => {
            let kind = m.mixer.mix.fx.kind;
            ("Master effect".into(), EffectKind::ALL.map(|k| pick(effect_label(k), k == kind)).to_vec())
        }
        Chooser::Effect => {
            ("Effect".into(), EffectKind::ALL.map(|k| pick(effect_label(k), k == s.effect.kind)).to_vec())
        }
        Chooser::Modulator => {
            ("Modulator".into(), ModKind::ALL.map(|k| pick(modulator_label(k), k == s.modulator.kind)).to_vec())
        }
        Chooser::Sequencer => {
            let kind = super::sequencer::phrase(m).kind;
            let rows = super::sequencer::CHOICES.iter().map(|(k, label)| pick(label, *k == kind)).collect();
            ("Sequencer (plays the sound selected)".into(), rows)
        }
        Chooser::Kit { slot } => super::kits::rows(m, slot),
        Chooser::Sound { slot } => (
            format!("Whole sound for key {}", slot + 1),
            m.choices
                .iter()
                .map(|c| match &c.sound {
                    Some(snd) => {
                        let current = m.bank().slot(slot).sound.name == snd.name;
                        ListRow { label: c.label.clone(), mark: current, choice: true, ..ListRow::default() }
                    }
                    None => ListRow::heading(&c.label),
                })
                .collect(),
        ),
    }
}

pub fn selected(m: &Model) -> Option<usize> {
    match m.overlay? {
        Overlay::Menu { sel }
        | Overlay::Settings { sel }
        | Overlay::Choose { sel, .. }
        | Overlay::Tapes { sel }
        | Overlay::Mixdown { sel }
        | Overlay::Export { sel }
        | Overlay::Lessons { sel }
        | Overlay::Files { sel } => Some(sel),
    }
}

fn set_selected(m: &mut Model, i: usize) {
    if let Some(
        Overlay::Menu { sel }
        | Overlay::Settings { sel }
        | Overlay::Choose { sel, .. }
        | Overlay::Tapes { sel }
        | Overlay::Mixdown { sel }
        | Overlay::Export { sel }
        | Overlay::Lessons { sel }
        | Overlay::Files { sel },
    ) = m.overlay.as_mut()
    {
        *sel = i;
    }
}

/// The first row at or after `from` (in the direction `dir`) that is not a heading.
fn usable(list: &[ListRow], from: i64, dir: i64) -> Option<usize> {
    let mut i = from;
    while i >= 0 && (i as usize) < list.len() {
        if !list[i as usize].heading {
            return Some(i as usize);
        }
        i += dir;
    }
    None
}

pub fn toggle_menu(m: &mut Model) {
    if let Some(o) = m.overlay.take() {
        m.status = match o {
            Overlay::Menu { .. } => "MENU closed".into(),
            Overlay::Settings { .. } => "Settings closed".into(),
            Overlay::Choose { .. } => "Closed; nothing changed".into(),
            Overlay::Tapes { .. } => "Tapes closed".into(),
            Overlay::Mixdown { .. } => "Mixdowns closed".into(),
            Overlay::Lessons { .. } => "Lessons closed".into(),
            Overlay::Export { .. } => match m.export.take() {
                Some(d) if !d.done.is_empty() => "Export closed; MENU, then Rename the last export renames it".into(),
                _ => "Nothing exported".into(),
            },
            Overlay::Files { .. } => {
                super::sampling::close(m);
                "Files closed".into()
            }
        };
        m.naming = None;
        m.tape.erase_tape = None;
        return;
    }
    m.help = false;
    m.overlay = Some(Overlay::Menu { sel: 0 });
    let first = rows(m).and_then(|(_, r)| usable(&r, 0, 1)).unwrap_or(0);
    set_selected(m, first);
    m.status = "MENU: tap a task to do it".into();
}

pub fn open_chooser(m: &mut Model, what: Chooser) {
    if let Chooser::Sound { .. } = what {
        m.choices = sound_choices(m);
    }
    m.help = false;
    m.overlay = Some(Overlay::Choose { what, sel: 0 });
    m.list_touched = false;
    let list = rows(m).map(|(_, r)| r).unwrap_or_default();
    let sel = list.iter().position(|r| r.mark).or_else(|| usable(&list, 0, 1)).unwrap_or(0);
    set_selected(m, sel);
    let confirm = confirm_key(what);
    m.status = format!("Turn the blue encoder or tap a row, then press {confirm} to use it");
}

/// The list SHIFT and a sound key open: kits by engine in drum mode, whole sounds otherwise.
pub(super) fn open_sounds(m: &mut Model, slot: usize) {
    if m.sound_mode == super::types::Mode::Drum {
        super::kits::open(m, slot);
    } else {
        open_chooser(m, Chooser::Sound { slot });
    }
}

pub fn confirm_key(what: Chooser) -> String {
    match what {
        Chooser::Engine => "T1".into(),
        Chooser::Effect => "T3".into(),
        Chooser::Modulator => "T4".into(),
        Chooser::Sequencer => "SEQ".into(),
        Chooser::Sound { slot } | Chooser::Kit { slot } => format!("key {}", slot + 1),
    }
}

fn sound_choices(m: &Model) -> Vec<Choice> {
    let mut out = vec![Choice { label: "Starting sounds".into(), sound: None, file: None }];
    for bank in [Bank::synth(), Bank::drum()] {
        for slot in bank.slots() {
            out.push(Choice { label: slot.sound.name.clone(), sound: Some(slot.sound.clone()), file: None });
        }
    }
    let saved = m.dirs.as_ref().and_then(|d| Presets::open(&d.sounds()).ok()).and_then(|p| p.list().ok());
    if let Some((ok, _bad)) = saved
        && !ok.is_empty()
    {
        out.push(Choice { label: "Saved sounds".into(), sound: None, file: None });
        for (path, s) in ok {
            out.push(Choice { label: s.name.clone(), sound: Some(s), file: Some(path) });
        }
    }
    out
}

/// T1, T3 or T4 confirms the engine, effect or modulator chooser.
pub fn t_confirms(m: &mut Model, i: usize) -> bool {
    match m.overlay {
        Some(Overlay::Mixdown { .. }) => super::mixdown::t_key(m, i),
        Some(Overlay::Choose { what: Chooser::Engine, .. }) if i == 0 => confirm(m),
        Some(Overlay::Choose { what: Chooser::Effect, .. }) if i == 2 => confirm(m),
        Some(Overlay::Choose { what: Chooser::Modulator, .. }) if i == 3 => confirm(m),
        _ => return false,
    }
    true
}

/// The same sound key again confirms the sound chooser.
pub fn sound_key_confirms(m: &mut Model, i: usize) -> bool {
    if let Some(Overlay::Choose { what: Chooser::Sound { slot } | Chooser::Kit { slot }, .. }) = m.overlay
        && slot == i
    {
        confirm(m);
        return true;
    }
    false
}

/// Another screen is over the sound's own, so the encoders are not its values.
fn covered(m: &Model) -> bool {
    super::com::shown(m).is_some()
        || m.tempo.screen
        || m.intake.screen
        || m.sampling.is_some()
        || m.seq.screen && !m.seq.entering
}

/// Pressing an encoder confirms a chooser or uses the highlighted row of a list; on an engine's
/// screen it names the value the encoder turns, with a latched SHIFT left on, and on a
/// modulator's it steps its shape or the value it moves.
pub fn encoder_press(m: &mut Model, i: usize, shift: bool) {
    let covered = covered(m);
    if m.overlay.is_some() {
        row(m, RowAction::Activate);
    } else if super::com::tap(m, i) || super::tempo::tap_encoder(m, i) {
    } else if i == 1 && m.mode == super::types::Mode::Tape {
        super::tape_keys::zoom(m);
    } else if super::sequencer::tap(m, i) || !covered && super::sampler::tap(m, i, shift) {
    } else if !covered && i == 0 && m.mode.has_sounds() && m.page() == 2 && m.sound().effect.kind == EffectKind::Delay {
        let mut synced = false;
        m.bank_mut().edit(|s| {
            s.effect.shifted[0] = if s.effect.shifted[0] >= 0.5 { 0.0 } else { 1.0 };
            synced = s.effect.shifted[0] >= 0.5;
        });
        let t = super::params::Param::Effect(0).text(m.sound());
        m.status = if synced {
            format!("Delay time follows the tempo: {t}; tap the encoder again for free time")
        } else {
            format!("Delay time is free: {t}; tap the encoder again to follow the tempo")
        };
        m.send_sound();
        m.changed();
    } else if !covered && super::modulators::tap(m, i, shift) {
    } else if i < 4 && m.mode.has_sounds() && m.page() == 0 && !m.sound().engine.samples() {
        m.shift_latched = shift && !m.shift_held;
        if let super::screens::Slot::Param(p) = m.encoder_slot(i) {
            let (s, what) = (m.sound(), super::screens::describe(p, m.sound()));
            m.status = format!("{}: {}; {what}", p.name(s), p.text(s));
        }
    } else {
        m.status = format!(
            "Pressing the {} encoder confirms a choice in a list; there is nothing to confirm here",
            super::types::Hue::ALL[i.min(3)].name()
        );
    }
}

/// An encoder turned over a list: the blue one moves the highlight, the green one changes a
/// value. False when no list is open.
pub fn turn(m: &mut Model, i: usize, steps: i32) -> bool {
    if m.overlay.is_none() {
        return false;
    }
    if super::kits::turn(m, i, steps) {
        return true;
    }
    match i {
        0 => row(m, RowAction::Move(steps)),
        1 if matches!(m.overlay, Some(Overlay::Settings { .. })) => row(m, RowAction::Change(steps.signum())),
        _ => m.status = "The blue encoder moves through the list".into(),
    }
    true
}

pub fn row(m: &mut Model, action: RowAction) {
    if super::kits::action(m, action) {
        return;
    }
    let Some((_, list)) = rows(m) else {
        m.status = "No list is open".into();
        return;
    };
    let sel = selected(m).unwrap_or(0);
    match action {
        RowAction::Move(d) => {
            let dir = d.signum() as i64;
            let mut at = sel as i64;
            for _ in 0..d.unsigned_abs() {
                match usable(&list, at + dir, dir) {
                    Some(n) => at = n as i64,
                    None => break,
                }
            }
            set_selected(m, at as usize);
            m.list_touched = true;
        }
        RowAction::Tap(i) if i < list.len() && !list[i].heading => {
            let menu = matches!(
                m.overlay,
                Some(
                    Overlay::Menu { .. }
                        | Overlay::Tapes { .. }
                        | Overlay::Lessons { .. }
                        | Overlay::Files { .. }
                        | Overlay::Mixdown { .. }
                        | Overlay::Export { .. }
                )
            );
            if menu || i == sel && m.list_touched {
                set_selected(m, i);
                use_row(m, i, list[i].value);
            } else {
                set_selected(m, i);
                m.list_touched = true;
                m.status = format!("{}: tap again to use it", list[i].label);
            }
        }
        RowAction::Tap(_) => {}
        RowAction::Change(d) => match m.overlay {
            Some(Overlay::Settings { .. }) => settings_page::change(m, sel, d),
            _ => m.status = "Left and Right change values on the settings page; here Up and Down move".into(),
        },
        RowAction::Activate => use_row(m, sel, false),
    }
}

fn use_row(m: &mut Model, i: usize, value: bool) {
    match m.overlay {
        Some(Overlay::Menu { .. }) => {
            if let Some((cmd, r)) = menu::entries(m).get(i).cloned()
                && !r.heading
            {
                menu::run(m, cmd);
            }
        }
        Some(Overlay::Settings { .. }) if value => settings_page::change(m, i, 1),
        Some(Overlay::Settings { .. }) => settings_page::activate(m, i),
        Some(Overlay::Choose { .. }) => confirm(m),
        Some(Overlay::Tapes { .. }) => {
            if let Some((item, _)) = browser::entries(m).get(i).cloned() {
                browser::run(m, item);
            }
        }
        Some(Overlay::Files { .. }) => super::sampling::file_row(m, i),
        Some(Overlay::Lessons { .. }) => super::learn::row(m, i),
        Some(Overlay::Mixdown { .. }) => {
            if let Some((item, _)) = super::mixdown::entries(m).get(i).cloned() {
                super::mixdown::run(m, item);
            }
        }
        Some(Overlay::Export { .. }) => {
            if let Some((item, _)) = super::export::entries(m).get(i).cloned() {
                super::export::run(m, item);
            }
        }
        None => {}
    }
}

fn confirm(m: &mut Model) {
    let Some(Overlay::Choose { what, sel }) = m.overlay else { return };
    if let Chooser::Kit { .. } = what {
        return super::kits::confirm(m);
    }
    m.overlay = None;
    let slot = m.bank().selected();
    match what {
        Chooser::Sequencer => {
            let choices = super::sequencer::CHOICES;
            let (kind, _) = choices[sel.min(choices.len() - 1)];
            super::sequencer::choose(m, kind);
            return;
        }
        Chooser::Effect if m.mode == super::types::Mode::Mixer => {
            super::mixer::choose_effect(m, EffectKind::ALL[sel.min(EffectKind::ALL.len() - 1)]);
            return;
        }
        Chooser::Engine => {
            let kind = Kind::ALL[sel.min(Kind::ALL.len() - 1)];
            let _ = m.bank_mut().swap_engine(slot, kind);
            let kept = if kind.keyed() {
                "its hits ring out; effect and modulator kept"
            } else {
                "envelope, effect and modulator kept"
            };
            m.status = format!("Engine: {}; {kept}", engine_label(kind));
            m.pages[m.mode.index()] = 0;
            let mode = m.mode;
            m.turned.retain(|(md, page, _)| !(*md == mode && *page == 0));
        }
        Chooser::Effect => {
            let kind = EffectKind::ALL[sel.min(EffectKind::ALL.len() - 1)];
            m.bank_mut().edit(|s| {
                s.effect = if s.effect.kind == kind {
                    Module { on: true, ..s.effect }
                } else {
                    Module { on: true, ..Module::off(kind) }
                }
            });
            m.status = format!("Effect: {} on; play a key to hear it", effect_label(kind));
            m.pages[m.mode.index()] = 2;
        }
        Chooser::Modulator => {
            let kind = ModKind::ALL[sel.min(ModKind::ALL.len() - 1)];
            m.bank_mut().edit(|s| {
                s.modulator = if s.modulator.kind == kind {
                    Module { on: true, ..s.modulator }
                } else {
                    Module { on: true, ..Module::off(kind) }
                }
            });
            let hear = if kind == ModKind::MidiControllers { "move a controller" } else { "play a key" };
            m.status = format!("Modulator: {} on; {hear} to hear it", modulator_label(kind));
            m.pages[m.mode.index()] = 3;
        }
        Chooser::Kit { .. } => {}
        Chooser::Sound { slot } => {
            let Some(c) = m.choices.get(sel).cloned() else { return };
            let Some(sound) = c.sound else { return };
            let name = sound.name.clone();
            let _ = m.bank_mut().load(slot, sound, c.file);
            m.bank_mut().select(slot);
            m.status = format!("Loaded {name} into key {}", slot + 1);
        }
    }
    m.send_sound();
    m.changed();
}

pub fn randomise(m: &mut Model) {
    let i = m.bank().selected();
    let seed = (m.now * 1000.0) as u64 ^ (i as u64) << 32 ^ 0x5eed;
    let _ = m.bank_mut().randomise(i, seed);
    m.send_sound();
    m.status = "Random engine, effect and modulator values; envelope kept (SHIFT + mode key undoes)".into();
    m.changed();
}

/// Saves the sound in slot `i` of the bank playing now, named from the date and time.
pub fn save_sound(m: &mut Model, i: usize) {
    let Some(dirs) = m.dirs.clone() else {
        m.status = "Cannot save: no folder for sounds is set".into();
        return;
    };
    let result = Presets::open(&dirs.sounds()).and_then(|p| m.bank_mut().save(i, &p, None, Stamp::now_utc()));
    m.status = match result {
        Ok(_) => format!("Saved sound {} as {}", i + 1, m.bank().slot(i).sound.name),
        Err(e) => format!("Cannot save: {e}"),
    };
    m.changed();
}

/// BACK closes what is open: help, a list, the sound path, sampling, or a SHIFT latch.
pub(super) fn back(m: &mut Model) {
    if m.help {
        m.help = false;
    } else if m.overlay.is_none() && (super::com::back(m) || super::sequencer::back(m) || super::intake::back(m)) {
    } else if m.overlay.is_none() && m.mixer.path {
        m.mixer.path = false;
        m.status = "Sound path closed".into();
    } else if matches!(m.overlay, Some(Overlay::Files { .. })) || m.overlay.is_none() && m.sampling.is_some() {
        m.overlay = None;
        super::sampling::close(m);
    } else if m.overlay.take().is_some() {
        m.status = "Closed".into();
    } else if m.shift_latched {
        m.shift_latched = false;
        m.status = "SHIFT released".into();
    } else {
        m.status = "Nothing is open to close".into();
    }
}
