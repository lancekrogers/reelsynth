//! The lines of a sound file that belong to one key: a slice of the drum sampler, what was
//! added to a slice later, and the sound of a key in an engine that keeps one for each.

use super::{floats, num};
use crate::sound::Sound;
use reel_dsp::sampler::{DrumSlice, FadeEnd, MAX_SLICE_LEVEL, SLICE_TUNE, SLICES, SliceMode};
use reel_dsp::two_tone::{Tone, first_kit};

const CHANNELS: [&str; 2] = ["stereo", "stacked"];

/// A key's own lines. A slice as older versions know it stays on its own line, so they can
/// still open the file; the rest is written only where it is not at rest.
pub(super) fn lines(s: &Sound) -> Vec<String> {
    let mut out = Vec::new();
    let slices = s.slices.iter().enumerate();
    for (i, sl) in slices.clone().filter(|(_, sl)| **sl != DrumSlice::default()) {
        out.push(format!(
            "slice {i} {} {} {} {} {} {}",
            num(sl.start),
            num(sl.end),
            num(sl.semis),
            sl.mode.name().replace(' ', "-"),
            if sl.reverse { "reverse" } else { "forward" },
            num(sl.level.min(1.0))
        ));
    }
    for (i, sl) in slices.filter(|(_, sl)| !plain(sl)) {
        let (pan, fade, boost) = (num(sl.pan), num(sl.fade), num(sl.level.max(1.0)));
        out.push(format!(
            "slice-mix {i} {pan} {fade} {} {} {boost}",
            sl.fade_end.name(),
            CHANNELS[sl.stacked as usize]
        ));
    }
    if s.engine.keyed() || s.tones != first_kit() {
        for (i, t) in s.tones.iter().enumerate() {
            out.push(format!("tone {i} {} {}", t.main.map(num).join(" "), t.shifted.map(num).join(" ")));
        }
    }
    out
}

/// Whether the older `slice` line says all there is to say.
fn plain(sl: &DrumSlice) -> bool {
    let d = DrumSlice::default();
    let old = DrumSlice { pan: d.pan, fade: d.fade, fade_end: d.fade_end, stacked: d.stacked, ..*sl };
    *sl == old && sl.level <= 1.0
}

fn key_number(word: &str, what: &str) -> Result<usize, String> {
    word.parse().ok().filter(|i| *i < SLICES).ok_or_else(|| format!("`{word}` is not a {what} number"))
}

fn slice(words: &[&str]) -> Result<(usize, DrumSlice), String> {
    let [i, start, end, semis, mode, dir, level] = words else {
        return Err("a slice needs seven values".into());
    };
    let i = key_number(i, "slice")?;
    let [start, end] = floats::<2>(&[start, end], 0.0, 1.0)?;
    let [semis] = floats::<1>(&[semis], -SLICE_TUNE, SLICE_TUNE)?;
    let [level] = floats::<1>(&[level], 0.0, 1.0)?;
    let mode = SliceMode::ALL
        .into_iter()
        .find(|m| m.name().replace(' ', "-") == *mode)
        .ok_or_else(|| format!("unknown play mode `{mode}`"))?;
    let reverse = match *dir {
        "forward" => false,
        "reverse" => true,
        w => return Err(format!("`{w}` is neither forward nor reverse")),
    };
    Ok((i, DrumSlice { start, end: end.max(start), semis, mode, reverse, level, ..DrumSlice::default() }))
}

/// The pan, fade, channels and extra level of slice `.0`.
fn slice_mix(words: &[&str]) -> Result<(usize, DrumSlice), String> {
    let [i, pan, fade, end, channels, boost] = words else {
        return Err("a slice's mix needs six values".into());
    };
    let i = key_number(i, "slice")?;
    let [pan] = floats::<1>(&[pan], -1.0, 1.0)?;
    let [fade] = floats::<1>(&[fade], 0.0, 1.0)?;
    let [level] = floats::<1>(&[boost], 1.0, MAX_SLICE_LEVEL)?;
    let fade_end = [FadeEnd::Attack, FadeEnd::Release]
        .into_iter()
        .find(|e| e.name() == *end)
        .ok_or_else(|| format!("`{end}` is neither attack nor release"))?;
    let stacked = match CHANNELS.iter().position(|c| c == channels) {
        Some(k) => k == 1,
        None => return Err(format!("`{channels}` is neither stereo nor stacked")),
    };
    Ok((i, DrumSlice { pan, fade, fade_end, stacked, level, ..DrumSlice::default() }))
}

fn tone(words: &[&str]) -> Result<(usize, Tone), String> {
    let (i, values) = words.split_first().ok_or("a tone needs a key and eight values")?;
    let i = key_number(i, "key")?;
    let [a, b, c, d, e, f, g, h] = floats::<8>(values, 0.0, 1.0)?;
    Ok((i, Tone { main: [a, b, c, d], shifted: [e, f, g, h] }))
}

/// What the lines read so far say about each key.
#[derive(Default)]
pub(super) struct Keys {
    slices: [Option<DrumSlice>; SLICES],
    mixes: [Option<DrumSlice>; SLICES],
    tones: [Option<Tone>; SLICES],
}

fn once<T>(slot: &mut Option<T>, value: T, what: &str, i: usize) -> Result<(), String> {
    match slot.replace(value) {
        Some(_) => Err(format!("{what} {i} given twice")),
        None => Ok(()),
    }
}

impl Keys {
    /// Takes a line that belongs to a key; false for any other.
    pub(super) fn read(&mut self, key: &str, words: &[&str]) -> Result<bool, String> {
        match key {
            "slice" => slice(words).and_then(|(i, s)| once(&mut self.slices[i], s, key, i))?,
            "slice-mix" => slice_mix(words).and_then(|(i, s)| once(&mut self.mixes[i], s, key, i))?,
            "tone" => tone(words).and_then(|(i, t)| once(&mut self.tones[i], t, key, i))?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Puts what was read into `s`.
    pub(super) fn give(self, s: &mut Sound) -> Result<(), String> {
        for (i, (slice, mix)) in self.slices.into_iter().zip(self.mixes).enumerate() {
            let mut sl = slice.unwrap_or_default();
            if let Some(m) = mix {
                if slice.is_none() {
                    return Err(format!("slice {i} has a mix but no points"));
                }
                (sl.pan, sl.fade, sl.fade_end, sl.stacked) = (m.pan, m.fade, m.fade_end, m.stacked);
                sl.level = if m.level > 1.0 { m.level } else { sl.level };
            }
            s.slices[i] = sl;
        }
        for (t, read) in s.tones.iter_mut().zip(self.tones) {
            *t = read.unwrap_or(*t);
        }
        Ok(())
    }
}
