//! Sampling: record into the sampler from the chosen input or from the output, or load a WAV
//! file through a list of big rows with a preview. The input is open only while this screen is.

use super::lists::ListRow;
use super::model::Model;
use super::params::{centre, state};
use super::screens::Encoder;
use super::types::{Hue, Mode, Overlay};
use reel_core::{Command, Stamp};
use reel_dsp::sample::{DRUM_SECONDS, SYNTH_SECONDS, Sample, hits};
use reel_dsp::sampler::{DrumSlice, SLICES};
use reel_dsp::{Frame, Kind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The source that is a file.
pub(super) const FILES: usize = 2;
pub const SOURCES: [&str; 3] = ["sound input", "the output", "a WAV file"];
/// The shortest take kept, in seconds.
const SHORTEST: f32 = 0.01;

/// The sampling screen's state.
pub struct Sampling {
    pub source: usize,
    pub threshold: f32,
    pub gain: f32,
    /// The open source's rate, or why it is not open.
    pub open: Result<u32, String>,
    pub label: String,
    pub recording: bool,
    pub started: bool,
    pub take: Vec<Frame>,
    raw_peak: f32,
    pub meter: f32,
    scratch: Vec<Frame>,
    /// The folder the file list shows, and its WAV files and folders with their sizes.
    pub folder: Option<PathBuf>,
    pub files: Vec<(PathBuf, bool, String)>,
    previewing: Option<PathBuf>,
    /// The key or finger holding a take.
    pub holder: Option<super::types::Source>,
    /// The sound the slot held before sampling made it a sampler, put back if nothing is
    /// sampled into it.
    before: Option<(Mode, usize, reel_core::Sound)>,
}

impl Sampling {
    fn threshold_level(&self) -> f32 {
        if self.threshold <= 0.0 { 0.0 } else { reel_dsp::fx::db(-60.0 + 54.0 * self.threshold) }
    }

    /// The threshold's level as the meter shows it.
    pub fn threshold_shown(&self) -> f32 {
        self.threshold_level()
    }

    fn gain_level(&self) -> f32 {
        reel_dsp::fx::db((self.gain - 0.5) * 36.0)
    }
}

pub(super) fn max_seconds(kind: Kind) -> f32 {
    if kind == Kind::Drums { DRUM_SECONDS } else { SYNTH_SECONDS }
}

/// Opens the sampling screen. A sound that is not a sampler becomes one (the synth sampler in
/// synth mode, the drum sampler in drum mode); MENU's undo brings the old sound back.
pub fn open(m: &mut Model, source: usize) {
    if !m.mode.has_sounds() {
        m.mode = m.sound_mode;
    }
    let mut note = String::new();
    let mut before = None;
    if !m.sound().engine.samples() {
        before = Some((m.sound_mode, m.bank().selected(), m.sound().clone()));
        let kind = if m.sound_mode == Mode::Drum { Kind::Drums } else { Kind::Sampler };
        let slot = m.bank().selected();
        let _ = m.bank_mut().swap_engine(slot, kind);
        let name = if kind == Kind::Drums { "drum kit" } else { "sampler" };
        m.bank_mut().edit(|s| s.name = name.into());
        note = format!("Sound {} is now a {}. ", slot + 1, super::params::engine_label(kind).to_lowercase());
        m.send_sound();
        m.changed();
    }
    m.overlay = None;
    m.com.on.page = None;
    m.help = false;
    m.pages[m.mode.index()] = 0;
    m.sampling = Some(Sampling {
        source: source.min(2),
        threshold: 0.0,
        gain: 0.5,
        open: Err(String::new()),
        label: String::new(),
        recording: false,
        started: false,
        take: Vec::new(),
        raw_peak: 0.0,
        meter: 0.0,
        scratch: Vec::new(),
        folder: None,
        files: Vec::new(),
        previewing: None,
        holder: None,
        before,
    });
    open_source(m);
    let s = m.sampling.as_ref().map_or(Ok(0), |s| s.open.clone());
    m.status = match s {
        Ok(_) => format!("{note}Hold a key to record, let go to stop"),
        Err(why) => format!("{note}{why}"),
    };
}

pub fn close(m: &mut Model) {
    stop_preview(m);
    if matches!(m.overlay, Some(Overlay::Files { .. })) {
        m.overlay = None;
    }
    m.host.close_input();
    m.host.set_tapping(false);
    let before = m.sampling.take().and_then(|s| s.before);
    m.status = "Sampling closed".into();
    if let Some((mode, slot, sound)) = before
        && m.sound_mode == mode
        && m.bank().selected() == slot
        && m.sound().engine.samples()
        && m.sound().sample.is_none()
    {
        let name = sound.name.clone();
        m.bank_mut().edit(|s| *s = sound);
        m.send_sound();
        m.changed();
        m.status = format!("Sampling closed; nothing was sampled, so sound {} is {name} again", slot + 1);
    }
}

fn open_source(m: &mut Model) {
    m.host.close_input();
    m.host.set_tapping(false);
    let Some(source) = m.sampling.as_ref().map(|s| s.source) else { return };
    let (open, label) = match source {
        0 => match super::tablet::input(m) {
            None => (Err("No sound input is chosen: MENU, then Settings, Sound input".to_string()), String::new()),
            Some((id, label)) => {
                let first = m.settings.number("input.first").unwrap_or(1.0) as u16;
                let tablet = super::tablet::is(m);
                let said = |e| if tablet { e } else { format!("{label}: {e}; nothing else is used") };
                let r = m.host.open_input(&id, first).map_err(said);
                super::tablet::input_tried(m);
                (r, label)
            }
        },
        1 => match m.host.output_rate() {
            Some(rate) => {
                m.host.set_tapping(true);
                (Ok(rate), "the output".to_string())
            }
            None => (Err("Recording the output needs a sound output: MENU, then Settings".to_string()), String::new()),
        },
        _ => {
            list_files(m, None);
            (Err("Pick a WAV file in the list: one tap plays it, a second loads it".to_string()), String::new())
        }
    };
    if let Some(s) = m.sampling.as_mut() {
        s.open = open;
        s.label = label;
        s.take.clear();
        s.recording = false;
    }
}

/// Reads what arrived from the source: the meter, and the take while a key is held.
pub fn pump(m: &mut Model) {
    let Some(source) = m.sampling.as_ref().map(|s| s.source) else { return };
    if !m.sound().engine.samples() {
        close(m);
        m.status = "Sampling closed: this sound is not a sampler. SAMPLE makes it one".into();
        return;
    }
    let mut got = m.sampling.as_mut().map(|s| std::mem::take(&mut s.scratch)).unwrap_or_default();
    got.clear();
    match source {
        0 => m.host.read_input(&mut got),
        1 => m.host.read_tap(&mut got),
        _ => {}
    }
    let kind = m.sound().engine;
    let Some(s) = m.sampling.as_mut() else { return };
    let gain = s.gain_level();
    let threshold = s.threshold_level();
    let mut peak = 0.0f32;
    for f in &got {
        let level = f[0].abs().max(f[1].abs());
        peak = peak.max(level);
        if !s.recording {
            continue;
        }
        if !s.started && level >= threshold && (threshold == 0.0 || level > 0.0) {
            s.started = true;
        }
        if s.started {
            s.raw_peak = s.raw_peak.max(level);
            s.take.push(if gain == 1.0 { *f } else { [f[0] * gain, f[1] * gain] });
        }
    }
    s.meter = (peak * gain).max(s.meter * 0.7);
    s.scratch = got;
    let rate = s.open.clone().unwrap_or(48_000) as f32;
    if s.recording && s.take.len() as f32 >= max_seconds(kind) * rate {
        finish(m);
        m.status = format!("{} The longest take is {:.0} s.", m.status, max_seconds(kind));
    }
}

/// A key held on the sampling screen starts a take; true when the key should not also play.
pub fn key_down(m: &mut Model) -> bool {
    pump(m);
    let Some(s) = m.sampling.as_mut() else { return false };
    if s.source == 2 {
        m.status = "Pick a WAV file in the list; SAMPLE records from the input instead".into();
        return true;
    }
    if let Err(why) = &s.open {
        m.status = format!("Nothing can be recorded: {why}");
        return true;
    }
    s.recording = true;
    s.started = s.threshold <= 0.0;
    s.take.clear();
    s.raw_peak = 0.0;
    m.status = if s.started {
        "Recording: let go of the key to stop".into()
    } else {
        "Waiting for sound louder than the threshold: let go of the key to stop".into()
    };
    s.source == 0
}

/// The key that started a take is let go: the take is kept, or the panel says why not.
pub fn key_up(m: &mut Model) {
    if m.sampling.as_ref().is_some_and(|s| s.recording) {
        pump(m);
        finish(m);
    }
}

fn finish(m: &mut Model) {
    let Some(s) = m.sampling.as_mut() else { return };
    s.recording = false;
    let rate = s.open.clone().unwrap_or(48_000);
    let take = std::mem::take(&mut s.take);
    let (started, raw_peak, source) = (s.started, s.raw_peak, s.source);
    let trouble = m.host.input_trouble();
    if !started {
        m.status = format!(
            "Nothing was louder than the threshold: turn the {} encoder down and try again",
            super::types::Hue::Green.name()
        );
        return;
    }
    if (take.len() as f32) < SHORTEST * rate as f32 {
        m.status = "The take was too short: hold the key a little longer".into();
        return;
    }
    if let Some(t) = trouble.as_ref().filter(|t| t.contains("stopped")) {
        m.status = format!("Nothing kept: {t}. Check the input in Settings");
        return;
    }
    if raw_peak == 0.0 {
        m.status = if source == 0 {
            "Recorded only silence: the input's level is zero. Check its channels in Settings and that it is \
             allowed to record"
                .into()
        } else {
            "Recorded only silence: play while you hold the key, the keys or the tape make the output".into()
        };
        return;
    }
    let kind = m.sound().engine;
    let out_rate = m.host.output_rate().unwrap_or(rate) as f32;
    let sample = Sample::new(take, rate as f32).truncated(max_seconds(kind)).at_rate(out_rate);
    let seconds = sample.seconds();
    match keep(m, sample) {
        Ok(_) => {
            m.sampling = None;
            m.host.close_input();
            m.host.set_tapping(false);
            let lost = trouble.map(|t| format!(" ({t})")).unwrap_or_default();
            m.status = match kind {
                Kind::Drums => {
                    let n = m.sound().slices.iter().filter(|s| s.end > s.start).count().max(1);
                    let keys = super::sampler::key_name(m, 0) + " to " + &super::sampler::key_name(m, n - 1);
                    format!("Recorded {seconds:.2} s{lost}: one hit per key, {keys}; tap them to hear")
                }
                _ => format!("Recorded {seconds:.2} s{lost}: play the keys; the encoders trim it"),
            };
        }
        Err(e) => m.status = format!("The take could not be kept: {e}"),
    }
}

/// Writes `sample` to the samples folder and makes it the sound's recording.
pub(super) fn keep(m: &mut Model, sample: Sample) -> Result<(), String> {
    let folder = super::sampler::folder(m).ok_or("no folder for samples is set")?;
    std::fs::create_dir_all(&folder).map_err(|e| format!("making {}: {e}", folder.display()))?;
    let base = Stamp::now_utc().name().replace([' ', ':'], "-");
    let name = (0..1000)
        .map(|k| if k == 0 { format!("{base}.wav") } else { format!("{base}-{k}.wav") })
        .find(|n| !folder.join(n).exists())
        .ok_or("too many samples with this time")?;
    reel_dsp::wav::write_float(&folder.join(&name), &sample.frames, sample.rate as u32)
        .map_err(|e| format!("writing {name}: {e}"))?;
    let kind = m.sound().engine;
    let len = sample.len();
    let hits = if kind == Kind::Drums { hits(&sample.frames, sample.rate, SLICES) } else { Vec::new() };
    m.samples.insert(name.clone(), Arc::new(sample));
    m.bank_mut().edit(|s| {
        s.sample = Some(name);
        if kind == Kind::Sampler {
            s.params = reel_core::default_params(Kind::Sampler);
        }
        if kind == Kind::Drums {
            s.slices = [DrumSlice::default(); SLICES];
            for (sl, (a, b)) in s.slices.iter_mut().zip(&hits) {
                sl.start = DrumSlice::at(*a, len);
                sl.end = DrumSlice::at(*b, len);
            }
        }
    });
    m.slice = 0;
    m.zoom = None;
    m.send_sound();
    m.changed();
    Ok(())
}

/// The four encoders of the sampling screen.
pub fn encoders(m: &Model) -> Option<[Encoder; 4]> {
    let s = m.sampling.as_ref()?;
    let kind = m.sound().engine;
    let e = |i: usize, name: &str, value: String, position: f32, help: &str| Encoder {
        hue: Hue::ALL[i],
        name: name.into(),
        value,
        position,
        other: None,
        dead: false,
        help: help.into(),
    };
    let threshold = if s.threshold <= 0.0 { "off".into() } else { format!("{:.0} dB", -60.0 + 54.0 * s.threshold) };
    Some([
        e(0, "source", SOURCES[s.source].into(), s.source as f32 / 2.0, "where the sound comes from"),
        e(1, "threshold", threshold, s.threshold, "the take starts when the sound gets this loud"),
        e(2, "gain", format!("{:+.0} dB", (s.gain - 0.5) * 36.0), s.gain, "how much louder the take is made"),
        Encoder {
            dead: true,
            ..e(3, "longest", format!("{:.0} s", max_seconds(kind)), 0.0, "the longest take this sampler keeps")
        },
    ])
}

/// The output was opened again: the source reopens with it (the output's tap, its rate).
pub fn reopen(m: &mut Model) {
    let asks = m.sampling.as_ref().is_some_and(|s| s.source == 0) && super::tablet::not_allowed(m);
    if !asks && m.sampling.as_ref().is_some_and(|s| s.source < 2) {
        open_source(m);
    }
}

/// The settings changed the sound input: sampling from it reopens.
pub fn input_changed(m: &mut Model) {
    if m.sampling.as_ref().is_some_and(|s| s.source == 0) {
        open_source(m);
    }
}

/// Switches the source and opens it.
pub fn choose_source(m: &mut Model, source: usize) {
    if let Some(s) = m.sampling.as_mut() {
        s.source = source.min(2);
    }
    open_source(m);
}

/// A turn on the sampling screen.
pub fn turn(m: &mut Model, i: usize, steps: i32) {
    let Some(s) = m.sampling.as_mut() else { return };
    match i {
        0 => {
            let next = state(centre(s.source, 3), 3) as i64 + steps.signum() as i64;
            let next = next.clamp(0, 2) as usize;
            if next == s.source {
                return;
            }
            choose_source(m, next);
            let s = m.sampling.as_ref().map(|s| (s.source, s.open.clone()));
            m.status = match s {
                Some((src, Ok(_))) => format!("Source: {}; hold a key to record", SOURCES[src]),
                Some((_, Err(why))) => why,
                None => String::new(),
            };
        }
        1 => {
            s.threshold = (s.threshold + steps as f32 * 0.02).clamp(0.0, 1.0);
            m.status = format!("Threshold {}", encoders(m).map_or(String::new(), |e| e[1].value.clone()));
        }
        2 => {
            s.gain = (s.gain + steps as f32 * 0.01).clamp(0.0, 1.0);
            m.status = format!("Gain {}", encoders(m).map_or(String::new(), |e| e[2].value.clone()));
        }
        _ => m.status = format!("The longest take is {:.0} s", max_seconds(m.sound().engine)),
    }
}

/// Shows `folder` in the file list.
pub(super) fn show_folder(m: &mut Model, folder: PathBuf) {
    stop_preview(m);
    list_files(m, Some(folder));
}

fn list_files(m: &mut Model, folder: Option<PathBuf>) {
    let folder = folder
        .or_else(|| m.sampling.as_ref().and_then(|s| s.folder.clone()))
        .or_else(|| m.settings.get("samples.folder").map(PathBuf::from).filter(|p| p.is_dir()))
        .or_else(|| super::sampler::folder(m));
    let Some(folder) = folder else { return };
    let mut files: Vec<(PathBuf, bool, String)> = std::fs::read_dir(&folder)
        .map(|d| {
            d.filter_map(Result::ok)
                .map(|e| (e.path(), e.path().is_dir()))
                .filter(|(p, dir)| {
                    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or(".");
                    !name.starts_with('.') && (*dir || name.to_ascii_lowercase().ends_with(".wav"))
                })
                .map(|(p, dir)| {
                    let detail = if dir { "folder".to_string() } else { size(&p) };
                    (p, dir, detail)
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    if let Some(s) = m.sampling.as_mut() {
        s.folder = Some(folder);
        s.files = files;
    }
    m.overlay = Some(Overlay::Files { sel: 0 });
}

/// The rows between the folder's name and what is in it.
enum Place {
    /// The system's file picker, on a tablet.
    Pick,
    Up,
}

fn places(m: &Model) -> Vec<Place> {
    if !super::tablet::is(m) {
        return vec![Place::Up];
    }
    let here = m.sampling.as_ref().and_then(|s| s.folder.as_deref());
    let top = m.dirs.as_ref().is_some_and(|d| here == Some(d.data.as_path()));
    if top { vec![Place::Pick] } else { vec![Place::Pick, Place::Up] }
}

/// What the file list shows: the folder, a way up, its folders, then its WAV files.
pub fn file_rows(m: &Model) -> Vec<ListRow> {
    let Some(s) = m.sampling.as_ref() else { return Vec::new() };
    let folder = s.folder.as_deref().unwrap_or(Path::new(""));
    let name = |p: &Path| p.file_name().and_then(|n| n.to_str()).unwrap_or("?").to_string();
    let mut rows = vec![ListRow::heading(&format!("In {}", name(folder)))];
    rows.extend(places(m).into_iter().map(|p| match p {
        Place::Pick => ListRow {
            label: "Get a WAV file from another app".into(),
            detail: "copied into imports".into(),
            ..ListRow::default()
        },
        Place::Up => ListRow { label: "Up one folder".into(), detail: "..".into(), ..ListRow::default() },
    }));
    for (p, dir, detail) in &s.files {
        let detail = detail.clone();
        let mark = s.previewing.as_deref() == Some(p.as_path());
        rows.push(ListRow { label: name(p), detail, mark, choice: !dir, ..ListRow::default() });
    }
    if s.files.is_empty() {
        rows.push(ListRow::heading("No WAV files here: put some in this folder, or go up"));
    }
    rows
}

fn size(p: &Path) -> String {
    let bytes = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    format!("{:.1} MB", bytes as f64 / 1_000_000.0)
}

/// A file row used: a folder opens, a file plays, and a file playing loads.
pub fn file_row(m: &mut Model, i: usize) {
    let Some(s) = m.sampling.as_ref() else { return };
    let places = places(m);
    match places.get(i.wrapping_sub(1)) {
        Some(Place::Pick) => return super::tablet::pick(m),
        Some(Place::Up) => {
            let up = s.folder.as_ref().and_then(|f| f.parent()).map(Path::to_path_buf);
            stop_preview(m);
            list_files(m, up);
            return;
        }
        None => {}
    }
    let Some((path, dir, _)) = s.files.get(i.wrapping_sub(1 + places.len())).cloned() else { return };
    if dir {
        stop_preview(m);
        list_files(m, Some(path));
        return;
    }
    if s.previewing.as_deref() != Some(path.as_path()) {
        preview(m, &path);
        return;
    }
    stop_preview(m);
    match load(&path, m.host.output_rate().unwrap_or(48_000) as f32, max_seconds(m.sound().engine)) {
        Ok(sample) => {
            let seconds = sample.seconds();
            let folder = path.parent().map(|p| p.display().to_string());
            match keep(m, sample) {
                Ok(()) => {
                    if let Some(f) = folder {
                        m.settings.set("samples.folder", Some(&f));
                    }
                    m.overlay = None;
                    m.sampling = None;
                    m.host.close_input();
                    m.status = format!("Loaded {:.2} s from {}: play the keys", seconds, file_name(&path));
                }
                Err(e) => m.status = format!("The file could not be kept: {e}"),
            }
        }
        Err(e) => m.status = format!("{} cannot be used: {e}", file_name(&path)),
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().and_then(|n| n.to_str()).unwrap_or("the file").to_string()
}

fn load(path: &Path, rate: f32, seconds: f32) -> Result<Sample, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let data = reel_dsp::wav::read(&bytes)?;
    if data.frames.is_empty() {
        return Err("it holds no sound".into());
    }
    Ok(Sample::new(data.frames, data.rate as f32).truncated(seconds).at_rate(rate))
}

fn preview(m: &mut Model, path: &Path) {
    match load(path, m.host.output_rate().unwrap_or(48_000) as f32, max_seconds(m.sound().engine)) {
        Ok(sample) => {
            let seconds = sample.seconds();
            m.sent_sample = Some(String::new());
            if !(m.host.send_sample(Some(Arc::new(sample))) && m.send(Command::Preview(true))) {
                m.status = match &m.audio {
                    Err(why) => format!("{} cannot be heard: {why}; a second tap still loads it", file_name(path)),
                    Ok(_) => "The sound queue is full: tap the file again in a moment".into(),
                };
                if let Some(s) = m.sampling.as_mut() {
                    s.previewing = Some(path.to_path_buf());
                }
                return;
            }
            if let Some(s) = m.sampling.as_mut() {
                s.previewing = Some(path.to_path_buf());
            }
            m.status = format!("Playing {} ({seconds:.2} s): tap it again to load it", file_name(path));
        }
        Err(e) => m.status = format!("{} cannot be played: {e}", file_name(path)),
    }
}

fn stop_preview(m: &mut Model) {
    if m.sampling.as_mut().and_then(|s| s.previewing.take()).is_some() {
        m.send(Command::Preview(false));
        super::sampler::sync(m);
    }
}

/// The coach line while sampling.
pub fn coach(m: &Model) -> Option<String> {
    let s = m.sampling.as_ref()?;
    Some(match (&s.open, s.recording) {
        (Err(why), _) if s.source == 2 => why.clone(),
        (Err(why), _) => format!("{why}; or turn the blue encoder for another source"),
        (Ok(_), true) if !s.started => "Waiting for sound above the threshold; let go of the key to stop".into(),
        (Ok(_), true) => "Recording: let go of the key to stop".into(),
        (Ok(_), false) if s.source == 1 => {
            "Hold a key to record what plays; the tape and other keys are recorded too".into()
        }
        (Ok(_), false) => format!("Hold a key to record from {}; let go to stop. SAMPLE closes", s.label),
    })
}
