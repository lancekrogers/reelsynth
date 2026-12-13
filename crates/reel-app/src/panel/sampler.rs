//! The samplers on the panel: their encoders, the drum slices on the keys, copying a slice
//! with LIFT and DROP, and keeping the instrument's recording in step with the sound.

use super::model::Model;
use super::params::{Param, centre, state};
use super::screens::{Row, Slot};
use reel_core::{Command, Sound};
use reel_dsp::Kind;
use reel_dsp::sample::{DRUM_SECONDS, SYNTH_SECONDS, Sample};
use reel_dsp::sampler::{DrumSlice, FINE_TUNE, SLICE_TUNE, SLICES, SliceMode, slice_of};
use std::path::PathBuf;
use std::sync::Arc;

pub const SHIFT_NAMES: [&str; 4] = ["direction", "fine tune", "loop fade", "gain"];
pub const SLICE_NAMES: [&str; 8] = ["pitch", "in", "out", "play mode", "direction", "in fine", "out fine", "level"];
const DIRECTIONS: [&str; 2] = ["forward", "reverse"];
const PITCHES: usize = 2 * SLICE_TUNE as usize + 1;
/// A turn moves a point this much of the recording; with SHIFT, or on a fine encoder, a tenth.
const POINT_STEP: f32 = 0.002;
const FINE_STEP: f32 = 0.0001;

/// The sampler's encoder rows on the engine page, where the sound's engine is a sampler.
pub fn row(s: &Sound, page: usize, slice: usize) -> Option<Row> {
    let p = |f: fn(usize) -> Param| [0, 1, 2, 3].map(|i| Slot::Param(f(i)));
    match (s.engine, page) {
        (Kind::Sampler, 0) => Some(Row { main: p(Param::Engine), shifted: Some(p(Param::EngineShift)) }),
        (Kind::Drums, 0) => Some(Row {
            main: [0, 1, 2, 3].map(|f| Slot::Param(Param::Slice(f, slice))),
            shifted: Some([4, 5, 6, 7].map(|f| Slot::Param(Param::Slice(f, slice)))),
        }),
        _ => None,
    }
}

/// How a sampler value steps: a count of named states, or a step size.
pub fn scale(p: Param) -> (Option<usize>, Option<f32>) {
    match p {
        Param::Engine(_) => (None, Some(POINT_STEP)),
        Param::EngineShift(0) => (Some(2), None),
        Param::EngineShift(_) => (None, None),
        Param::Slice(0, _) => (Some(PITCHES), None),
        Param::Slice(1 | 2, _) => (None, Some(POINT_STEP)),
        Param::Slice(3, _) => (Some(SliceMode::ALL.len()), None),
        Param::Slice(4, _) => (Some(2), None),
        Param::Slice(5 | 6, _) => (None, Some(FINE_STEP)),
        _ => (None, None),
    }
}

pub fn slice_get(s: &Sound, field: usize, k: usize) -> f32 {
    let sl = &s.slices[k.min(SLICES - 1)];
    match field {
        0 => centre((sl.semis + SLICE_TUNE).round() as usize, PITCHES),
        1 | 5 => sl.start,
        2 | 6 => sl.end,
        3 => centre(SliceMode::ALL.iter().position(|m| *m == sl.mode).unwrap_or(2), SliceMode::ALL.len()),
        4 => centre(sl.reverse as usize, 2),
        _ => sl.level,
    }
}

pub fn slice_put(s: &mut Sound, field: usize, k: usize, v: f32) {
    let sl = &mut s.slices[k.min(SLICES - 1)];
    match field {
        0 => sl.semis = state(v, PITCHES) as f32 - SLICE_TUNE,
        1 | 5 => sl.start = v,
        2 | 6 => sl.end = v,
        3 => sl.mode = SliceMode::ALL[state(v, SliceMode::ALL.len())],
        4 => sl.reverse = state(v, 2) == 1,
        _ => sl.level = v,
    }
}

fn percent(v: f32) -> String {
    format!("{:.2} %", v * 100.0)
}

/// A sampler value as shown.
pub fn text(p: Param, s: &Sound) -> String {
    let db = |v: f32| format!("{:+.1} dB", (v - 0.5) * 24.0);
    match (s.engine, p) {
        (Kind::Sampler, Param::Engine(i)) => percent(s.params[i]),
        (Kind::Sampler, Param::EngineShift(0)) => DIRECTIONS[state(s.engine_shifted[0], 2)].into(),
        (Kind::Sampler, Param::EngineShift(1)) => {
            format!("{:+.0} ct", (s.engine_shifted[1] - 0.5) as f64 * 2.0 * FINE_TUNE)
        }
        (Kind::Sampler, Param::EngineShift(2)) => format!("{:.0} %", s.engine_shifted[2] * 50.0),
        (Kind::Sampler, Param::EngineShift(_)) => db(s.engine_shifted[3]),
        (Kind::Drums, Param::Engine(3)) => format!("{:.0} ms", 2.0 * 25f32.powf(s.params[3])),
        (Kind::Drums, Param::Engine(i)) => db(s.params[i]),
        (_, Param::Slice(f, k)) => {
            let sl = &s.slices[k.min(SLICES - 1)];
            match f {
                0 => format!("{:+.0} st", sl.semis),
                1 | 5 => percent(sl.start),
                2 | 6 => percent(sl.end),
                3 => sl.mode.name().into(),
                4 => DIRECTIONS[sl.reverse as usize].into(),
                _ => format!("{:.0} %", sl.level * 100.0),
            }
        }
        _ => format!("{:.0}", p.get(s) * 100.0),
    }
}

/// What a sampler value does, for help.
pub fn describe(p: Param, s: &Sound) -> &'static str {
    match (s.engine, p) {
        (Kind::Sampler, Param::Engine(0)) => "where the sample starts; tap the encoder to zoom in on it",
        (Kind::Sampler, Param::Engine(1)) => "where the held loop begins; tap the encoder to zoom",
        (Kind::Sampler, Param::Engine(2)) => "where the held loop ends; tap the encoder to zoom",
        (Kind::Sampler, Param::Engine(_)) => "where the sample stops after the key is let go",
        (Kind::Sampler, Param::EngineShift(0)) => "play forward or backward",
        (Kind::Sampler, Param::EngineShift(1)) => "tunes the whole sample up to a semitone either way",
        (Kind::Sampler, Param::EngineShift(2)) => "blends the loop's end into its start so it does not click",
        (Kind::Sampler, Param::EngineShift(_)) => "the sample's level",
        (Kind::Drums, Param::Engine(0)) => "louder or softer start of each hit",
        (Kind::Drums, Param::Engine(1)) => "the drum sound's level",
        (Kind::Drums, Param::Engine(2)) => "longer or shorter body after each hit",
        (Kind::Drums, Param::Engine(_)) => "how quickly a hit's start is told from its body",
        (_, Param::Slice(0, _)) => "tunes this key's slice in semitones",
        (_, Param::Slice(1, _)) => "where this key's slice starts; SHIFT moves it finely",
        (_, Param::Slice(2, _)) => "where this key's slice ends; SHIFT moves it finely",
        (_, Param::Slice(3, _)) => "once: plays the slice; loop: repeats while held; to end: plays on to the end",
        (_, Param::Slice(4, _)) => "play the slice forward or backward",
        (_, Param::Slice(5 | 6, _)) => "moves the point in steps of about a millisecond",
        (_, Param::Slice(..)) => "this key's level",
        _ => "",
    }
}

/// The samples folder.
pub fn folder(m: &Model) -> Option<PathBuf> {
    m.dirs.as_ref().map(|d| d.data.join("samples"))
}

/// The recording of the sound playing, loading it from its file the first time.
pub fn current(m: &mut Model) -> Option<Arc<Sample>> {
    let name = m.sound().sample.clone()?;
    if let Some(s) = m.samples.get(&name) {
        return Some(s.clone());
    }
    let path = folder(m)?.join(&name);
    let data = match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| reel_dsp::wav::read(&b)) {
        Ok(d) if !d.frames.is_empty() => d,
        Ok(_) => {
            m.unreadable = Some((name, "it holds no sound".into()));
            return None;
        }
        Err(e) => {
            m.unreadable = Some((name, e));
            return None;
        }
    };
    let rate = m.host.output_rate().unwrap_or(data.rate) as f32;
    let longest = if m.sound().engine == Kind::Drums { DRUM_SECONDS } else { SYNTH_SECONDS };
    let s = Arc::new(Sample::new(data.frames, data.rate as f32).truncated(longest).at_rate(rate));
    m.samples.insert(name, s.clone());
    Some(s)
}

/// Sends the instrument the sound's recording and slices where they changed.
pub fn sync(m: &mut Model) {
    let s = m.sound();
    if !s.engine.samples() {
        return;
    }
    let name = s.sample.clone();
    if m.sent_sample != name || m.sent_sample_to != m.host.output_rate() {
        let sample = current(m);
        if m.host.send_sample(sample) {
            m.sent_sample = name;
            m.sent_sample_to = m.host.output_rate();
        }
    }
    let slices = m.sound().slices;
    if m.sound().engine == Kind::Drums {
        for (i, sl) in slices.iter().enumerate() {
            if m.sent_slices[i] != Some(*sl) && m.host.send(Command::Slice(i as u8, *sl)) {
                m.sent_slices[i] = Some(*sl);
            }
        }
    }
}

/// The key on the strip now that plays slice `k`, such as `D4`.
pub fn key_name(m: &Model, k: usize) -> String {
    let base = m.base_note().clamp(0, 127);
    let up = (k as i32 - slice_of(base as u8) as i32).rem_euclid(SLICES as i32);
    super::model::note_name(base + up)
}

/// A key pressed on a drum sampler selects its slice.
pub fn key(m: &mut Model, note: u8) {
    if m.sound().engine == Kind::Drums {
        m.slice = slice_of(note);
    }
}

/// LIFT and DROP on a drum sampler's slice screen copy the selected slice: true when handled.
pub fn lift_drop(m: &mut Model, lift: bool) -> bool {
    if !(m.mode.has_sounds() && m.sound().engine == Kind::Drums && m.page() == 0) {
        return false;
    }
    let k = m.slice;
    if lift {
        m.clip = Some(m.sound().slices[k]);
        m.status = format!("Slice of {} lifted: tap another key, then DROP", key_name(m, k));
        return true;
    }
    let Some(clip) = m.clip else {
        m.status = "Nothing lifted yet: pick a key, LIFT, pick another key, then DROP".into();
        return true;
    };
    m.bank_mut().edit(|s| s.slices[k] = clip);
    m.status = format!("Slice dropped onto {}: tap it to hear it", key_name(m, k));
    m.send_sound();
    m.changed();
    true
}

/// A tap on a synth sampler's point encoder zooms the picture on that point: true when handled.
pub fn zoom(m: &mut Model, i: usize) -> bool {
    if !(m.mode.has_sounds() && m.sound().engine.samples() && m.page() == 0) {
        return false;
    }
    let point = if m.sound().engine == Kind::Drums { [None, Some(1), Some(2), None][i] } else { Some(i) };
    let Some(point) = point else { return false };
    m.zoom = if m.zoom == Some(point) { None } else { Some(point) };
    m.status = match m.zoom {
        Some(_) => "Zoomed in on the point: tap the encoder again to see the whole sample".into(),
        None => "The whole sample".into(),
    };
    true
}

/// Whether slice `k` of the sound plays anything.
pub fn slice_set(s: &Sound, k: usize) -> bool {
    let sl: &DrumSlice = &s.slices[k];
    sl.end > sl.start || sl.mode == SliceMode::ToEnd
}

/// The coach line for a sampler sound on its first page.
pub fn coach(m: &Model) -> Option<String> {
    let s = m.sound();
    if !s.engine.samples() || m.page() != 0 || m.shift() {
        return None;
    }
    let loaded = s.sample.as_ref().is_some_and(|n| m.samples.contains_key(n));
    if let Some((name, why)) = m.unreadable.as_ref().filter(|(n, _)| !loaded && s.sample.as_ref() == Some(n)) {
        return Some(format!("{name} cannot be read ({why}): SAMPLE records anew, SHIFT then SAMPLE loads"));
    }
    if !loaded {
        return Some("Press SAMPLE to record a sound, or SHIFT then SAMPLE to load a WAV file".into());
    }
    if s.engine == Kind::Drums {
        let k = m.slice;
        if !slice_set(s, k) {
            let name = key_name(m, k);
            let (g, v) = (super::types::Hue::Green.name(), super::types::Hue::Violet.name());
            return Some(match m.clip {
                Some(_) => format!("{name} has no slice: DROP puts the lifted one here, or turn {g} and {v}"),
                None => format!("{name} has no slice: turn {g} for its in and {v} for its out"),
            });
        }
        return Some(format!("Editing {}: tap a key to pick its slice; LIFT then DROP copies a slice", key_name(m, k)));
    }
    Some(match m.zoom {
        Some(_) => "Zoomed in: turns move the point finely; tap the encoder again to see it all".into(),
        None => "Play the keys to hear it; turn an encoder to trim, tap it to zoom in".into(),
    })
}
