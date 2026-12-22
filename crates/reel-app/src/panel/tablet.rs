//! What differs on a tablet: files come from and go to other apps through the system, the first
//! input and keyboard are used unasked, sound rests while the app is out of sight, and no words
//! name a computer's keys.

use super::export::free_path;
use super::menu::Cmd;
use super::model::Model;
use crate::settings::Settings;
use crate::system::{Record, System};
use reel_audio::DeviceEntry;
use reel_tape::live::STOPPED;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;

/// Between two tries to open a sound output that went away.
const RETRY: f64 = 1.0;
/// Where the data folder was when the settings were last kept.
const HOME: &str = "session.home";

/// The sound input when the person chose none: with nothing kept, a tablet uses the first.
pub(super) const NO_INPUT: &str = "off";

#[derive(Default)]
pub struct Tablet {
    /// The microphone was needed and the person has not answered yet.
    asking: bool,
    tried: Option<f64>,
}

pub fn system(m: &Model) -> Option<Rc<dyn System>> {
    m.host.system()
}

pub fn is(m: &Model) -> bool {
    system(m).is_some()
}

/// iOS moves an app's folder when it is updated: paths kept in the settings follow it.
pub(crate) fn moved_home(s: &mut Settings, data: &Path) {
    let now = data.to_string_lossy().into_owned();
    if let Some(old) = s.get(HOME).map(str::to_string).filter(|old| *old != now) {
        s.rebase(Path::new(&old), data);
    }
    s.set(HOME, Some(&now));
}

/// The sound input to open, with its name: the one chosen, and on a tablet the first there is
/// when none is chosen or the chosen one is gone.
pub(super) fn input(m: &Model) -> Option<(String, String)> {
    let chosen = m.settings.get("input.device").map(str::to_string);
    let Some(sys) = system(m) else {
        return chosen.map(|id| {
            let known = m.devices.inputs.iter().find(|d| d.id == id).map(|d| d.label.clone());
            let label = known.or_else(|| m.settings.get("input.label").map(str::to_string));
            (id.clone(), label.unwrap_or(id))
        });
    };
    if chosen.as_deref() == Some(NO_INPUT) {
        return None;
    }
    let all = sys.inputs();
    let named = |d: &DeviceEntry| (d.id.clone(), d.label.clone());
    let label = m.settings.get("input.label");
    all.iter()
        .find(|d| Some(d.id.as_str()) == chosen.as_deref())
        .or_else(|| all.iter().find(|d| Some(d.label.as_str()) == label))
        .or_else(|| all.first())
        .map(named)
}

/// The sound output to open: on a tablet the chosen one is known by its name too, since its id
/// changes each time it is plugged in, and while it is gone the tablet's own plays.
pub(super) fn output(m: &mut Model) -> Option<String> {
    let chosen = m.settings.get("output.device").map(str::to_string)?;
    if !is(m) {
        return Some(chosen);
    }
    m.devices = m.host.list();
    let label = m.settings.get("output.label");
    let all = &m.devices.outputs;
    let found = all.iter().find(|d| d.id == chosen).or_else(|| all.iter().find(|d| Some(d.label.as_str()) == label));
    let id = found.map(|d| d.id.clone())?;
    m.settings.set("output.device", Some(&id));
    Some(id)
}

/// Why the microphone cannot be used, if it cannot; with `ask` the system asks the person if it
/// still can.
pub(crate) fn refused(sys: &dyn System, ask: bool) -> Option<String> {
    match sys.may_record(ask) {
        Record::Allowed => None,
        Record::Asking => Some("Allow the microphone when the tablet asks".into()),
        Record::Refused => Some(format!("The microphone is off for this app: turn it on in {}", sys.where_to_allow())),
    }
}

/// An input was just opened, or not: whether to look for the person's answer.
pub(super) fn input_tried(m: &mut Model) {
    m.tablet.asking = system(m).is_some_and(|s| s.may_record(false) == Record::Asking);
}

/// The person has not allowed the microphone: only a press of theirs may ask again.
pub(super) fn not_allowed(m: &Model) -> bool {
    system(m).is_some_and(|s| s.may_record(false) != Record::Allowed)
}

/// The first keyboard plugged in plays unasked, until the person chooses.
pub(super) fn first_keyboard(m: &mut Model) {
    if !is(m) || m.settings.get("midi.input").is_some_and(|_| m.settings.get("midi.auto").is_none()) {
        return;
    }
    let Ok(list) = m.host.list_midi() else { return };
    let ours = m.settings.get("midi.input").map(str::to_string);
    if list.iter().any(|d| Some(&d.id) == ours.as_ref()) {
        return;
    }
    // iOS always lists its MIDI over the network, plugged in or not.
    let Some(d) = list.iter().find(|d| !d.label.starts_with("Network Session")).cloned() else { return };
    super::settings_page::choose_midi(m, Some((d.id, d.label)));
    m.settings.set("midi.auto", Some("on"));
    if let Some(Ok(name)) = &m.midi {
        m.status = format!("MIDI keyboard: {name}; play it");
    }
    m.changed();
}

pub(super) fn tick(m: &mut Model) {
    let Some(sys) = system(m) else { return };
    if m.tablet.asking && sys.may_record(false) != Record::Asking {
        m.tablet.asking = false;
        match refused(&*sys, false) {
            None => {
                super::sampling::reopen(m);
                super::intake::answered(m);
            }
            Some(why) => {
                if let Some(s) = m.sampling.as_mut().filter(|s| s.source == 0) {
                    s.open = Err(why.clone());
                }
                if m.intake.trouble.is_some() {
                    m.intake.trouble = Some(why.clone());
                }
                m.status = why;
            }
        }
        if let Some(s) = m.sampling.as_ref().filter(|s| s.source == 0) {
            m.status = s.open.as_ref().err().cloned().unwrap_or("Hold a key to record, let go to stop".into());
        }
    }
    let picked = sys.picked();
    if !picked.is_empty() {
        take(m, &picked);
    }
    recover(m);
}

/// Opens the sound output again when the system took it away, as Android does when headphones
/// come or go.
fn recover(m: &mut Model) {
    if m.audio.is_ok() && !m.host.output_lost() {
        m.tablet.tried = None;
        return;
    }
    if m.tablet.tried.is_some_and(|t| (0.0..RETRY).contains(&(m.now - t))) {
        return;
    }
    m.tablet.tried = Some(m.now);
    super::tape::keep_head(m);
    let was = m.audio.as_ref().err().cloned();
    super::settings_page::apply_output(m);
    match &m.audio {
        Ok(i) => m.status = format!("Sound output: {}", i.device),
        Err(e) if was.as_ref() != Some(e) => m.status = format!("No sound: {e}"),
        Err(_) => {}
    }
}

fn imports(m: &Model) -> Option<PathBuf> {
    m.dirs.as_ref().map(|d| d.data.join("imports"))
}

/// Keeps the files picked in the imports folder and shows them.
fn take(m: &mut Model, picked: &[PathBuf]) {
    let Some(folder) = imports(m) else { return };
    let mut kept = Vec::new();
    let mut trouble = None;
    for from in picked {
        let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "sound.wav".into());
        let done = if name.to_ascii_lowercase().ends_with(".wav") {
            let to = free_path(&folder, &name);
            std::fs::create_dir_all(&folder)
                .and_then(|()| std::fs::copy(from, &to))
                .and_then(|_| std::fs::OpenOptions::new().append(true).open(&to)?.sync_all())
                .inspect_err(|_| {
                    let _ = std::fs::remove_file(&to);
                })
                .map(|_| to.clone())
                .map_err(|e| format!("{name} was not copied: {e}"))
        } else {
            Err(format!("{name} is not a WAV file, and only those can be used"))
        };
        let _ = std::fs::remove_file(from);
        match done {
            Ok(p) => kept.push(p),
            Err(e) => trouble = Some(e),
        }
    }
    if !kept.is_empty() && m.sampling.as_ref().is_some_and(|s| s.source == super::sampling::FILES) {
        super::sampling::show_folder(m, folder);
    }
    m.status = match (trouble, kept.as_slice()) {
        (Some(e), _) => e,
        (None, [one]) => {
            let name = one.file_name().unwrap_or_default().to_string_lossy();
            format!("{name} is in imports now: tap it to hear it, again to load it")
        }
        (None, many) => format!("{} files are in imports now: tap one to hear it", many.len()),
    };
}

pub(super) fn pick(m: &mut Model) {
    let Some(sys) = system(m) else { return };
    m.status = match sys.pick_audio() {
        Ok(()) => "Choose WAV files; copies come into the imports folder".into(),
        Err(e) => format!("The files could not be shown: {e}"),
    };
}

pub(super) fn share(m: &mut Model, files: &[PathBuf]) {
    let Some(sys) = system(m) else { return };
    m.status = match sys.share(files) {
        Ok(()) => "Choose where it goes; the file here stays".into(),
        Err(e) => format!("Not sent: {e}"),
    };
}

/// A path as shown: on a tablet from the app's own folder, the only one a person can see.
pub(super) fn shown(m: &Model, p: &Path) -> String {
    let own = m.dirs.as_ref().filter(|_| is(m)).and_then(|d| p.strip_prefix(&d.data).ok());
    match own {
        Some(rest) => Path::new(crate::dirs::APP).join(rest).display().to_string(),
        None => super::export::pretty(p),
    }
}

/// The tape, a mixdown, a sequencer or sampling is at work.
pub fn busy(m: &Model) -> bool {
    let tape = m.host.tape().is_some_and(|l| {
        let s = &l.status;
        s.state() != STOPPED || s.recording().is_some() || s.flushing()
    });
    let seq = m.host.seq_shared().is_some_and(|s| s.playing.load(Relaxed));
    let sampling = m.sampling.as_ref().is_some_and(|s| s.recording);
    tape || seq || sampling || m.mixdown.recording || m.mixdown.playing || m.mixdown.storing
}

/// The system is taking the screen away and may end the app without another word: what is held
/// is let go, and everything is kept now.
pub fn hide(m: &mut Model) {
    m.release_all();
    super::tape::keep_head(m);
    m.save_now();
}

/// Out of sight with nothing at work: the microphone and the sound output close, and with them
/// everything that would keep waking the tablet.
pub fn rest(m: &mut Model) {
    m.host.close_input();
    m.host.close_output();
}

/// On the screen again.
pub fn wake(m: &mut Model) -> Result<(), String> {
    super::settings_page::apply_output(m);
    m.audio.as_ref().map(|_| ()).map_err(String::clone)
}

/// What a MENU row says for the hand: the press on the panel, without the computer's key.
pub(super) fn menu_detail(cmd: Cmd, detail: &str) -> String {
    match cmd {
        Cmd::Learn => "MENU only".into(),
        _ if detail.starts_with("Shift+") => "MENU only".into(),
        _ => detail.split_once(", or ").map_or(detail, |(press, _)| press).into(),
    }
}

const WORDS: [(&str, &str); 16] = [
    (" (or A to K)", ""),
    (" (or R)", ""),
    (" (or Space)", ""),
    (" (or Esc)", ""),
    (" or Esc", ""),
    (" (or F12)", ""),
    (" (F7)", ""),
    (" (F9)", ""),
    (" or press A to K", ""),
    (" or the computer's keys", ""),
    (" or Enter", ""),
    ("; Ctrl+Z undoes it again", ""),
    ("; Ctrl+Shift+Z redoes it", ""),
    ("on this computer", "on this tablet"),
    ("Touch and click", "Touch"),
    ("touch and click", "touch"),
];

/// `text` without the computer's keys in it.
pub(super) fn words(text: String) -> String {
    WORDS.iter().fold(text, |t, (from, to)| if t.contains(from) { t.replace(from, to) } else { t })
}
