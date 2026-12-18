//! The samplers on the panel: their encoders, the drum slices on the keys, copying a slice
//! with LIFT and DROP, and keeping the instrument's recording in step with the sound.

use super::model::Model;
use super::params::{Param, centre, state};
use super::screens::{Row, Slot};
use reel_core::{Command, Sound};
use reel_dsp::Kind;
use reel_dsp::sample::{DRUM_SECONDS, SYNTH_SECONDS, Sample};
use reel_dsp::sampler::{
    DrumSlice, FINE_TUNE, FadeEnd, MAX_SLICE_LEVEL, SLICE_TUNE, SLICES, SliceMode, shaper_ms, slice_of,
};
use std::path::PathBuf;
use std::sync::Arc;

pub const SLICE_NAMES: [&str; 9] = ["pitch", "in", "out", "play mode", "direction", "pan", "fade", "gain", "fine tune"];
const DIRECTIONS: [&str; 2] = ["forward", "reverse"];
const PITCHES: usize = 2 * SLICE_TUNE as usize + 1;
/// The pan's steps from all left to all right, the middle among them.
const PANS: usize = 101;
/// A turn moves a point this much of the recording, and a tenth of it while zoomed in.
const POINT_STEP: f32 = 0.002;

/// The fine tune steps a cent at a time, half a semitone either way of the pitch.
const CENTS: usize = 101;
/// The gain in dB at the encoder's lowest step, and from there to its highest.
const GAIN_DB: (f32, f32) = (-36.0, 48.0);

/// Which key's values are turned, and whether its pitch moves in cents.
#[derive(Clone, Copy, Debug, Default)]
pub struct Editing {
    pub key: usize,
    pub fine: bool,
    /// The drum sampler's second screen shows the envelope, not the hit shaper.
    pub envelope: bool,
}

/// The sampler's encoder rows on the engine page, where the sound's engine is a sampler.
pub fn row(s: &Sound, page: usize, e: Editing) -> Option<Row> {
    let p = |f: fn(usize) -> Param| [0, 1, 2, 3].map(|i| Slot::Param(f(i)));
    match (s.engine, page) {
        (Kind::Sampler, 0) => Some(Row { main: p(Param::Engine), shifted: Some(p(Param::EngineShift)) }),
        (Kind::Drums, 0) => Some(Row {
            main: [if e.fine { 8 } else { 0 }, 1, 2, 3].map(|f| Slot::Param(Param::Slice(f, e.key))),
            shifted: Some([4, 5, 6, 7].map(|f| Slot::Param(Param::Slice(f, e.key)))),
        }),
        _ => None,
    }
}

/// How a sampler value steps: a count of named states, or a step size.
pub fn scale(p: Param, s: &Sound) -> (Option<usize>, Option<f32>) {
    match p {
        Param::Engine(_) if s.engine == Kind::Drums => (None, None),
        Param::Engine(_) => (None, Some(POINT_STEP)),
        Param::EngineShift(0) => (Some(2), None),
        Param::EngineShift(_) => (None, None),
        Param::Slice(0, _) => (Some(PITCHES), None),
        Param::Slice(1 | 2, _) => (None, Some(POINT_STEP)),
        Param::Slice(3, _) => (Some(SliceMode::ALL.len()), None),
        Param::Slice(4, _) => (Some(2), None),
        Param::Slice(5, _) => (Some(PANS), None),
        Param::Slice(8, _) => (Some(CENTS), None),
        _ => (None, None),
    }
}

/// Cents the slice is tuned away from its whole semitone.
fn fine_cents(sl: &DrumSlice) -> f32 {
    ((sl.semis - sl.semis.round()) * 100.0).round()
}

/// Where a level lies on the gain encoder: 0 dB is three quarters up, the bottom is silence.
fn gain_position(level: f32) -> f32 {
    if level <= 0.0 { 0.0 } else { ((20.0 * level.log10() - GAIN_DB.0) / GAIN_DB.1).clamp(0.0, 1.0) }
}

fn gain_level(v: f32) -> f32 {
    if v <= 0.0 { 0.0 } else { 10f32.powf((GAIN_DB.0 + GAIN_DB.1 * v) / 20.0).min(MAX_SLICE_LEVEL) }
}

pub fn slice_get(s: &Sound, field: usize, k: usize) -> f32 {
    let sl = &s.slices[k.min(SLICES - 1)];
    match field {
        0 => centre((sl.semis.round() + SLICE_TUNE) as usize, PITCHES),
        1 => sl.start,
        2 => sl.end,
        3 => centre(SliceMode::ALL.iter().position(|m| *m == sl.mode).unwrap_or(2), SliceMode::ALL.len()),
        4 => centre(sl.reverse as usize, 2),
        5 => centre(((sl.pan + 1.0) * 50.0).round() as usize, PANS),
        6 => sl.fade,
        7 => gain_position(sl.level),
        _ => centre((fine_cents(sl) + 50.0) as usize, CENTS),
    }
}

pub fn slice_put(s: &mut Sound, field: usize, k: usize, v: f32) {
    let sl = &mut s.slices[k.min(SLICES - 1)];
    let tuned = |semis: f32| semis.clamp(-SLICE_TUNE, SLICE_TUNE);
    match field {
        0 => sl.semis = tuned(state(v, PITCHES) as f32 - SLICE_TUNE + fine_cents(sl) / 100.0),
        1 => sl.start = v,
        2 => sl.end = v,
        3 => sl.mode = SliceMode::ALL[state(v, SliceMode::ALL.len())],
        4 => sl.reverse = state(v, 2) == 1,
        5 => sl.pan = state(v, PANS) as f32 / 50.0 - 1.0,
        6 => sl.fade = v,
        7 => sl.level = gain_level(v),
        // Just short of half a semitone, so the whole one it belongs to stays the same.
        _ => sl.semis = tuned(sl.semis.round() + (state(v, CENTS) as f32 / 100.0 - 0.5).clamp(-0.495, 0.495)),
    }
}

/// The exact middle when `v` is as good as there, where the hit shaper changes nothing.
pub fn settled(v: f32) -> f32 {
    if (v - 0.5).abs() < 1e-4 { 0.5 } else { v }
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
        (Kind::Drums, Param::Engine(3)) => format!("{:.0} ms", shaper_ms(s.params[3])),
        (Kind::Drums, Param::Engine(i)) => db(s.params[i]),
        (_, Param::Slice(f, k)) => {
            let sl = &s.slices[k.min(SLICES - 1)];
            match f {
                0 => match fine_cents(sl) {
                    0.0 => format!("{:+.0} st", sl.semis),
                    c => format!("{:+.0} st {c:+.0}", sl.semis.round()),
                },
                1 => percent(sl.start),
                2 => percent(sl.end),
                3 => sl.mode.name().into(),
                4 => DIRECTIONS[sl.reverse as usize].into(),
                5 => match (sl.pan * 100.0).round() as i32 {
                    0 => "middle".into(),
                    p if p < 0 => format!("left {}", -p),
                    p => format!("right {p}"),
                },
                6 if sl.fade <= 0.0 => "off".into(),
                6 => format!("{} {:.0} %", sl.fade_end.name(), sl.fade * 100.0),
                7 if sl.level <= 0.0 => "silent".into(),
                7 => format!("{:+.1} dB", 20.0 * sl.level.log10() + 0.0),
                _ => format!("{:+.0} ct", fine_cents(sl) + 0.0),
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
        (Kind::Drums, Param::Engine(0)) => "the start of each hit: sharper when turned up, softer when turned down",
        (Kind::Drums, Param::Engine(1)) => "the level of every hit",
        (Kind::Drums, Param::Engine(2)) => "the tail of each hit: longer when turned up, shorter when turned down",
        (Kind::Drums, Param::Engine(_)) => {
            "how long the start of a hit lasts before its tail: short for clicks, long for kicks"
        }
        (_, Param::Slice(0, _)) => "tunes this key's slice in semitones; tap the encoder for cents",
        (_, Param::Slice(1, _)) => "where this key's slice starts; tap the encoder to zoom in on it",
        (_, Param::Slice(2, _)) => "where this key's slice ends; tap the encoder to zoom in on it",
        (_, Param::Slice(3, _)) => "once: plays the slice; loop: repeats while held; to end: plays on to the end",
        (_, Param::Slice(4, _)) => "play the slice forward or backward",
        (_, Param::Slice(5, _)) => "left or right; tap with SHIFT to stack the two channels in the middle or part them",
        (_, Param::Slice(6, _)) => {
            "how much of the slice fades; tap with SHIFT to fade in at the attack or out at the release"
        }
        (_, Param::Slice(8, _)) => "tunes this key's slice in cents; tap the encoder again for semitones",
        (_, Param::Slice(..)) => "this key's level; three quarters up is as recorded",
        _ => "",
    }
}

/// The samples folder.
pub fn folder(m: &Model) -> Option<PathBuf> {
    m.dirs.as_ref().map(|d| d.data.join("samples"))
}

fn why(e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound { "it is missing".into() } else { e.to_string() }
}

/// The recording of the sound playing, loading it from its file the first time.
pub fn current(m: &mut Model) -> Option<Arc<Sample>> {
    let name = m.sound().sample.clone()?;
    if let Some(s) = m.samples.get(&name) {
        return Some(s.clone());
    }
    let path = folder(m)?.join(&name);
    let data = match std::fs::read(&path).map_err(why).and_then(|b| reel_dsp::wav::read(&b)) {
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
    let engine = m.sound().engine;
    if engine == Kind::Drums || engine.keyed() {
        m.slice = slice_of(note);
    }
}

/// LIFT and DROP on a drum sampler's slice screen copy the selected slice: true when handled.
pub fn lift_drop(m: &mut Model, lift: bool) -> bool {
    if !(m.mode.has_sounds() && m.sound().engine == Kind::Drums && m.page() == 0) || !lift && super::onto_tape::waits(m)
    {
        return false;
    }
    let k = m.slice;
    if lift {
        m.tone_clip = None;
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

fn shown(m: &Model) -> bool {
    m.mode.has_sounds() && m.sound().engine.samples() && m.page() == 0
}

/// Whether turns move the sampler's points finely now.
pub(super) fn zoomed(m: &Model) -> bool {
    let drums = m.sound().engine == Kind::Drums;
    m.zoom.is_some() && shown(m) && !(drums && (m.shift() || m.zoom == Some(0)))
}

/// A tap on a sampler's encoder: zooms the picture on its point, or turns a drum slice's pitch
/// to cents; with SHIFT on a drum slice it steps the channels or the fade's end. True when
/// handled.
pub(super) fn tap(m: &mut Model, i: usize, shift: bool) -> bool {
    if !shown(m) || i > 3 {
        return false;
    }
    if m.sound().engine == Kind::Drums && (shift || i == 3) {
        m.shift_latched = shift && !m.shift_held;
        if shift && (i == 1 || i == 2) {
            step_mix(m, i);
        } else if let Slot::Param(p) = m.encoder_slot(i) {
            let s = m.sound();
            m.status = format!("{}: {}; {}", p.name(s), p.text(s), describe(p, s));
        }
        return true;
    }
    m.zoom = if m.zoom == Some(i) { None } else { Some(i) };
    let fine = m.sound().engine == Kind::Drums && i == 0;
    m.status = match m.zoom {
        Some(_) if fine => "Fine tuning in cents: tap the encoder again for semitones".into(),
        Some(_) => "Zoomed in on the point: tap the encoder again to see the whole sample".into(),
        None if fine => "Tuning in semitones again; the cents are kept".into(),
        None => "The whole sample".into(),
    };
    true
}

/// The second encoder tapped with SHIFT parts or stacks the slice's channels, the third moves
/// its fade to the other end.
fn step_mix(m: &mut Model, i: usize) {
    let k = m.slice;
    m.bank_mut().edit(|s| {
        let sl = &mut s.slices[k];
        match (i, sl.fade_end) {
            (1, _) => sl.stacked = !sl.stacked,
            (_, FadeEnd::Attack) => sl.fade_end = FadeEnd::Release,
            (_, FadeEnd::Release) => sl.fade_end = FadeEnd::Attack,
        }
    });
    let sl = m.sound().slices[k];
    let name = key_name(m, k);
    m.status = match (i, sl.stacked, sl.fade_end) {
        (1, true, _) => format!("{name}: both channels stacked in the middle; tap again for stereo"),
        (1, false, _) => format!("{name}: stereo, left and right apart; tap again to stack them"),
        (_, _, FadeEnd::Attack) => format!("{name}: fades in at the attack; tap again for the release"),
        (_, _, FadeEnd::Release) => format!("{name}: fades out at the release; tap again for the attack"),
    };
    m.send_sound();
    m.changed();
}

/// Whether slice `k` of the sound plays anything.
pub fn slice_set(s: &Sound, k: usize) -> bool {
    let sl: &DrumSlice = &s.slices[k];
    sl.end > sl.start || sl.mode == SliceMode::ToEnd
}

/// The coach line for a sampler sound on its first page.
pub fn coach(m: &Model) -> Option<String> {
    let s = m.sound();
    let shaping = super::hits::here(m.mode, m.page(), s);
    if !s.engine.samples() || m.page() != 0 && !shaping || m.shift() {
        return None;
    }
    let loaded = s.sample.as_ref().is_some_and(|n| m.samples.contains_key(n));
    if let Some((name, why)) = m.unreadable.as_ref().filter(|(n, _)| !loaded && s.sample.as_ref() == Some(n)) {
        return Some(format!("{name} cannot be read ({why}): SAMPLE records anew, SHIFT then SAMPLE loads"));
    }
    if !loaded {
        return Some("Press SAMPLE to record a sound, or SHIFT then SAMPLE to load a WAV file".into());
    }
    if shaping {
        return None;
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
        let name = key_name(m, k);
        return Some(match m.zoom {
            Some(0) => format!("{name}: blue turns in cents; tap it again for semitones"),
            Some(1 | 2) => {
                format!("{name} zoomed in: turns move the point finely; tap the encoder again to see it all")
            }
            _ => format!("Editing {name}: tap a key to pick its slice; LIFT then DROP copies a slice"),
        });
    }
    Some(match m.zoom {
        Some(_) => "Zoomed in: turns move the point finely; tap the encoder again to see it all".into(),
        None => "Play the keys to hear it; turn an encoder to trim, tap it to zoom in".into(),
    })
}
