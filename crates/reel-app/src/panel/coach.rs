use super::lists;
use super::model::Model;
use super::params::engine_label;
use super::screens::Slot;
use super::settings_page::{self, Row};
use super::types::{Chooser, Hue, Overlay};

/// What a SHIFT just tapped does on the screen shown: a turn uses it up on the tape, the tempo
/// and the mixer's middle pages, and leaves it on everywhere else.
pub fn shift_status(m: &Model) -> &'static str {
    let turns_keep_it = match super::com::shown(m) {
        Some(_) => super::com::controlling(m),
        None => {
            m.seq.screen
                || m.mode.has_sounds() && !m.tempo.screen && m.sampling.is_none()
                || m.mode == super::types::Mode::Mixer && !m.tempo.screen && matches!(m.page(), 0 | 3)
        }
    };
    if super::sound_list::slot(m).is_some() {
        "SHIFT is on: T1 makes a new folder"
    } else if turns_keep_it && m.overlay.is_none() {
        "SHIFT stays on while you turn: tap it again to end it"
    } else {
        "SHIFT is on for the next control only"
    }
}

/// The next useful step in plain words, worked out from the state alone.
pub fn line(m: &Model) -> String {
    if m.help {
        return "Help: press any control to see what it does; ? closes".into();
    }
    if let Some(line) = super::learn::coach(m) {
        return line;
    }
    if m.naming.is_some() {
        return "Type the name on the keys below or the computer's keys, then Done".into();
    }
    if let Some(o) = m.overlay {
        return overlay(m, o);
    }
    if let Some(line) = super::com::coach(m) {
        return line;
    }
    if let Some(line) = super::sampling::coach(m) {
        return line;
    }
    if m.intake.screen
        && let Some(line) = super::intake::coach(m)
    {
        return line;
    }
    if let Some(line) = super::tempo::coach(m).or_else(|| super::sequencer::coach(m)) {
        return line;
    }
    if m.audio.is_err() {
        return "No sound output: tap MENU, then Settings, to choose one".into();
    }
    if m.shift_latched {
        if let Some(line) = super::hits::coach(m) {
            return line;
        }
        if m.mode.has_sounds() && m.page() == 1 && !super::intake::has_tuner(m) {
            return "SHIFT on: encoders set play mode; T1 swaps the engine; SHIFT ends".into();
        }
        if m.mode.has_sounds() && m.page() == 0 && m.sound().engine == reel_dsp::Kind::Drums {
            return "SHIFT on: encoders turn the second row, tap pan or fade to switch it; 1-8 list kits, SAMPLE a file".into();
        }
        if m.mode.has_sounds() && m.page() == 0 && m.sound().engine.shift_names().is_some() {
            return "SHIFT on: encoders turn the second row; T1 swaps the engine; SHIFT ends".into();
        }
        if m.mode.has_sounds() && m.page() == 3 && super::modulators::shift_row(m.sound().modulator.kind).is_some() {
            return "SHIFT on: encoders turn the second row; T4 picks another modulator; SHIFT ends".into();
        }
        if m.mode.has_sounds() {
            return "SHIFT on: T1 engine, T3 effect, T4 modulator, 1-8 load, SAMPLE a file".into();
        }
        return "SHIFT is latched: the next key does its shifted job".into();
    }
    if let Some(line) = super::tape::coach(m) {
        return line;
    }
    if let Some(line) = super::mixer::coach(m) {
        return line;
    }
    if let Some(line) = super::sampler::coach(m) {
        return line;
    }
    if let Some(line) = super::hits::coach(m) {
        return line;
    }
    if let Some(line) = super::two_tone::coach(m) {
        return line;
    }
    if let Some(line) = super::intake::coach(m) {
        return line;
    }
    if let Some(line) = super::modulators::unheard(m) {
        return line;
    }
    let name = &m.sound().name;
    if !m.played {
        return format!("Press a key on the keyboard strip (or A to K) to play {name}");
    }
    let page = m.page();
    let s = m.sound();
    if page == 2 && !s.effect.on {
        let name = super::params::effect_label(s.effect.kind);
        return format!("Tap T3 again to switch the {name} effect on; SHIFT then T3 picks another");
    }
    if page == 3 && !s.modulator.on {
        let name = super::params::modulator_label(s.modulator.kind);
        return format!("Tap T4 again to switch the {name} modulator on; SHIFT then T4 picks another");
    }
    let tour = page == 0 || !(0..4).any(|i| m.turned.contains(&(m.mode, page, i)));
    for (i, hue) in Hue::ALL.iter().enumerate().filter(|_| tour) {
        if m.turned.contains(&(m.mode, page, i)) {
            continue;
        }
        if let Slot::Param(p) = m.encoder_slot(i) {
            let s = m.sound();
            let what = match page {
                0 => format!("{} {}", engine_label(s.engine), p.name(s)),
                3 if s.modulator.kind == reel_core::ModKind::MidiControllers => format!("what {} moves", p.name(s)),
                _ => p.name(s).into(),
            };
            let tap = if page == 2 && i == 0 && s.effect.kind == reel_core::EffectKind::Delay {
                if super::modules::delay_synced(s) { "; tap it for free time" } else { "; tap it to follow the tempo" }
            } else {
                ""
            };
            return format!("Turn the {} encoder to change {what}{tap}", hue.name());
        }
    }
    match page {
        0 if s.engine.shift_names().is_some() => {
            "Hold SHIFT and turn for the second layer and the filter; T2 is the envelope".into()
        }
        0 if super::intake::has_tuner(m) => {
            "T2 is the tuner, T3 the effect, T4 the modulator; SAMPLE turns the input off".into()
        }
        0 => "T2 is the envelope, T3 the effect, T4 the modulator; keys 1-8 pick sounds".into(),
        1 => "SHIFT then T1 changes the engine; keys 1-8 pick sounds".into(),
        2 if s.effect.kind == reel_core::EffectKind::Delay && super::modules::delay_synced(s) => {
            "Tap the blue encoder for free time; T4 is the modulator, SHIFT then T3 another effect".into()
        }
        2 if s.effect.kind == reel_core::EffectKind::Delay => {
            "Tap the blue encoder to follow the tempo; T4 is the modulator, SHIFT then T3 another effect".into()
        }
        2 => "Play a key to hear the effect; T4 is the modulator, SHIFT then T3 another effect".into(),
        _ => super::modulators::coach(m),
    }
}

fn overlay(m: &Model, o: Overlay) -> String {
    match o {
        Overlay::Menu { .. } => "Tap a task to do it; Close or Esc shuts this list".into(),
        Overlay::Tapes { .. } => "Tap a tape to load it, or a style to hear it; Close shuts this list".into(),
        Overlay::Mixdown { .. } if m.mixdown.asking => "Record over the kept mixdown? Tap Yes or No".into(),
        Overlay::Mixdown { .. } if m.mixdown.recording => {
            "Recording: Stop recording ends it, or Close and play on".into()
        }
        Overlay::Mixdown { .. } if m.mixdown.storing => "Storing the mixdown; a moment".into(),
        Overlay::Mixdown { .. } if super::mixdown::stored(m, m.mixdown.slot).is_some() => {
            "Play it back, export it, or Close; Record starts a new one".into()
        }
        Overlay::Mixdown { .. } => "Tap Record, then play the tape or the keys; come back here to stop".into(),
        Overlay::Export { .. } if m.export.as_ref().is_some_and(|d| !d.done.is_empty()) => {
            "Done: the file is where the path says; Close, or Rename it".into()
        }
        Overlay::Export { .. } => "Open a folder or go up, then tap Export here; the name can be changed".into(),
        Overlay::Lessons { .. } => "Tap a lesson to start it on a practice tape; your own work waits".into(),
        Overlay::Files { .. } => "Tap a file to hear it, tap it again to load it; folders open with one tap".into(),
        Overlay::Choose { what, .. } => {
            let key = lists::confirm_key(what);
            match what {
                Chooser::Kit { slot } | Chooser::Sound { slot } => super::folders::coach(m, slot),
                _ => format!("Tap a row twice, or turn the blue encoder and press {key}"),
            }
        }
        Overlay::Settings { sel } => {
            let rows = settings_page::rows(m);
            let Some((row, r)) = rows.get(sel) else { return "Tap a row, then tap it again to choose it".into() };
            match row {
                Row::Output(_) if m.audio.is_err() && r.mark => {
                    "Tap an output, then tap it again to play through it".into()
                }
                Row::Output(_) if m.audio.is_err() => format!("Tap {} again to play through it", short(&r.label)),
                Row::Output(_) | Row::Midi(_) | Row::Input(_) if r.mark => {
                    "In use now; Close shuts settings, then play a key".into()
                }
                Row::Output(_) | Row::Midi(_) | Row::Input(_) => format!("Tap {} again to choose it", short(&r.label)),
                Row::Buffer
                | Row::InputChannels
                | Row::MidiChannel
                | Row::KeyVelocity
                | Row::TouchVelocity
                | Row::Takeover
                | Row::Item(_)
                | Row::Ease(_) => {
                    format!("Left and Right, or a tap, change {}", r.label.to_lowercase())
                }
                _ => "Tap a row, then tap it again to choose it".into(),
            }
        }
    }
}

fn short(s: &str) -> String {
    if s.chars().count() > 28 { format!("{}...", s.chars().take(25).collect::<String>()) } else { s.into() }
}
