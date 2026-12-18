//! The two samplers: a chromatic one with a loop region, and a drum one whose slices of one
//! recording lie on the keys. Both read stereo; at the root pitch with no bend they copy the
//! recording exactly, otherwise they read it band-limited.

use crate::env::{Adsr, Env};
use crate::fx::db;
use crate::interp::{Reader, Slice};
use crate::play::{Play, PlayMode};
use crate::sample::Sample;
use crate::{Frame, MAX_VOICES, VELOCITY_CURVE};

/// The key that plays a synth sample at its recorded pitch.
pub const ROOT: u8 = 60;
/// Level of one synth-sampler voice at full velocity and gain.
pub const SAMPLER_GAIN: f32 = 0.5;
/// Slices of the drum sampler, on keys from `FIRST_DRUM_KEY` upward, repeating every octave pair.
pub const SLICES: usize = 24;
pub const FIRST_DRUM_KEY: u8 = 60;
/// The most a slice is tuned up or down, in semitones.
pub const SLICE_TUNE: f32 = 24.0;
/// The most the synth sampler's fine tune moves, in cents.
pub const FINE_TUNE: f64 = 100.0;
/// Frames a cut-off voice takes to fade, so a choke or a loop release does not click.
const FADE_FRAMES: f32 = 96.0;
/// The shortest loop region that loops; shorter ones play through.
const MIN_LOOP: usize = 16;

fn ratio(semis: f64) -> f64 {
    if semis == 0.0 { 1.0 } else { 2f64.powf(semis / 12.0) }
}

fn velocity_gain(v: f32) -> f32 {
    (1.0 - VELOCITY_CURVE) + VELOCITY_CURVE * v.clamp(0.0, 1.0)
}

/// Where a synth sample plays, in frames, from its four values (fractions of its length) and
/// its SHIFT row: direction (reverse from 0.5), fine tune, loop fade, gain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub start: usize,
    pub loop_in: usize,
    pub loop_out: usize,
    pub end: usize,
    pub reverse: bool,
    pub cents: f64,
    pub fade: usize,
    pub gain: f32,
}

impl Region {
    pub fn of(params: [f32; 4], shifted: [f32; 4], len: usize) -> Region {
        let at = |v: f32| ((v.clamp(0.0, 1.0) as f64) * len as f64).round() as usize;
        let start = at(params[0]).min(len.saturating_sub(1));
        let end = at(params[3]).clamp((start + 1).min(len), len);
        let loop_in = at(params[1]).clamp(start, end);
        let loop_out = at(params[2]).clamp(loop_in, end);
        let span = loop_out - loop_in;
        Region {
            start,
            loop_in,
            loop_out,
            end,
            reverse: shifted[0] >= 0.5,
            cents: ((shifted[1].clamp(0.0, 1.0) - 0.5) * 2.0) as f64 * FINE_TUNE,
            fade: ((shifted[2].clamp(0.0, 1.0) * 0.5) * span as f32) as usize,
            gain: db((shifted[3].clamp(0.0, 1.0) - 0.5) * 24.0),
        }
    }

    pub fn loops(&self) -> bool {
        self.loop_out - self.loop_in >= MIN_LOOP
    }
}

#[derive(Clone)]
struct Voice {
    note: u8,
    pos: f64,
    gain: f32,
    env: Adsr,
    held: bool,
    age: u64,
    on: bool,
    reader: Reader,
}

impl Voice {
    fn idle(env: Env, rate: f32) -> Voice {
        Voice {
            note: 0,
            pos: 0.0,
            gain: 0.0,
            env: Adsr::new(env, rate),
            held: false,
            age: 0,
            on: false,
            reader: Reader::with_max_stretch(4.0),
        }
    }
}

/// Reads frame `pos` of `frames`, exactly when `pos` is whole and the step is 1.
#[inline]
fn read(reader: &mut Reader, frames: &[Frame], pos: f64, step: f64) -> Frame {
    if step == 1.0 && pos.fract() == 0.0 {
        let i = pos as i64;
        return if i >= 0 && (i as usize) < frames.len() { frames[i as usize] } else { [0.0; 2] };
    }
    reader.read(&Slice(frames), pos, step.abs().max(1.0))
}

/// A chromatic stereo sampler: the sample plays at its pitch on `ROOT`, loops between the loop
/// points while a key is held and plays to its end after.
pub struct SynthSampler {
    voices: Vec<Voice>,
    rate: f32,
    pub params: [f32; 4],
    pub shifted: [f32; 4],
    pub env: Env,
    play: Play,
    bend: f64,
    pitch_offset: f64,
    clock: u64,
}

impl SynthSampler {
    pub fn new(rate: f32) -> SynthSampler {
        let env = Env { attack: 0.002, decay: 1.0, sustain: 1.0, release: 0.2 };
        SynthSampler {
            voices: (0..MAX_VOICES).map(|_| Voice::idle(env, rate)).collect(),
            rate,
            params: [0.0, 0.0, 1.0, 1.0],
            shifted: [0.0, 0.5, 0.0, 0.5],
            env,
            play: Play::default(),
            bend: 0.0,
            pitch_offset: 0.0,
            clock: 0,
        }
    }

    pub fn set_play(&mut self, play: Play) {
        self.play = play;
    }

    pub fn set_bend(&mut self, amount: f32) {
        self.bend = amount as f64 * self.play.bend_range as f64;
    }

    pub fn set_pitch_offset(&mut self, semis: f64) {
        self.pitch_offset = semis;
    }

    pub fn set_env_live(&mut self, env: Env) {
        self.env = env;
        for v in &mut self.voices {
            v.env.retune(env, self.rate);
        }
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.on).count()
    }

    /// The frame of the recording the newest sounding note is at.
    pub fn head(&self) -> Option<f64> {
        self.voices.iter().filter(|v| v.on).max_by_key(|v| v.age).map(|v| v.pos)
    }

    pub fn all_notes_off(&mut self) {
        for v in &mut self.voices {
            v.held = false;
            v.env.gate_off();
        }
    }

    /// Silences every voice at once (the sample is being replaced).
    pub fn stop(&mut self) {
        for v in &mut self.voices {
            v.on = false;
            v.held = false;
        }
    }

    pub fn note_on(&mut self, note: u8, velocity: f32, len: usize) {
        if len == 0 {
            return;
        }
        let region = Region::of(self.params, self.shifted, len);
        let gain = SAMPLER_GAIN * velocity_gain(velocity);
        let single = self.play.mode != PlayMode::Poly;
        let legato = self.play.mode == PlayMode::Legato;
        self.clock += 1;
        if single && let Some(v) = self.voices.iter_mut().find(|v| v.on && v.held) {
            v.note = note;
            v.gain = gain;
            v.age = self.clock;
            if !legato {
                v.pos = if region.reverse { region.end as f64 - 1.0 } else { region.start as f64 };
                v.env.gate_on();
            }
            return;
        }
        let i = self
            .voices
            .iter()
            .position(|v| !v.on)
            .unwrap_or_else(|| (0..self.voices.len()).min_by_key(|&i| self.voices[i].age).unwrap_or(0));
        let v = &mut self.voices[i];
        v.note = note;
        v.gain = gain;
        v.held = true;
        v.on = true;
        v.age = self.clock;
        v.pos = if region.reverse { region.end as f64 - 1.0 } else { region.start as f64 };
        v.env = Adsr::new(self.env, self.rate);
        v.env.gate_on();
    }

    pub fn note_off(&mut self, note: u8) {
        for v in self.voices.iter_mut().filter(|v| v.on && v.held && v.note == note) {
            v.held = false;
            v.env.gate_off();
        }
    }

    /// Adds the sounding voices to `out`.
    pub fn render(&mut self, sample: &Sample, out: &mut [Frame]) {
        let frames = &sample.frames;
        if frames.is_empty() {
            return;
        }
        let r = Region::of(self.params, self.shifted, frames.len());
        let volume = self.play.volume * r.gain;
        let span = (r.loop_out - r.loop_in) as f64;
        for v in self.voices.iter_mut().filter(|v| v.on) {
            let semis = v.note as f64 - ROOT as f64 + self.bend + self.pitch_offset + r.cents / 100.0;
            let step = ratio(semis) * if r.reverse { -1.0 } else { 1.0 };
            for o in out.iter_mut() {
                let e = v.env.step();
                if e == 0.0 && !v.held {
                    v.on = false;
                    break;
                }
                let mut x = read(&mut v.reader, frames, v.pos, step.abs());
                let looping = v.held && r.loops();
                let fade = r.fade as f64;
                if looping && r.fade > 0 {
                    let into =
                        if r.reverse { r.loop_in as f64 + fade - v.pos } else { v.pos - (r.loop_out as f64 - fade) };
                    if into > 0.0 {
                        let t = (into / fade).min(1.0) as f32;
                        let other = if r.reverse { v.pos + span - fade } else { v.pos - span + fade };
                        let y = read(&mut v.reader, frames, other, step.abs());
                        x = [x[0] + t * (y[0] - x[0]), x[1] + t * (y[1] - x[1])];
                    }
                }
                let g = v.gain * e * volume;
                o[0] += x[0] * g;
                o[1] += x[1] * g;
                v.pos += step;
                if looping {
                    let jump = (span - fade).max(1.0);
                    while !r.reverse && v.pos >= r.loop_out as f64 {
                        v.pos -= jump;
                    }
                    while r.reverse && v.pos < r.loop_in as f64 {
                        v.pos += jump;
                    }
                }
                if v.pos >= r.end as f64 || v.pos < r.start as f64 {
                    v.on = false;
                    break;
                }
            }
        }
    }
}

/// How a drum slice plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SliceMode {
    /// From its in point to the end of the recording, whatever the key does.
    ToEnd,
    /// Its in to out points, again and again while the key is held.
    Loop,
    /// Its in to out points once, whatever the key does.
    #[default]
    Once,
}

impl SliceMode {
    pub const ALL: [SliceMode; 3] = [SliceMode::ToEnd, SliceMode::Loop, SliceMode::Once];

    pub fn name(self) -> &'static str {
        match self {
            SliceMode::ToEnd => "to end",
            SliceMode::Loop => "loop",
            SliceMode::Once => "once",
        }
    }
}

/// Which end of a slice its fade is on, as it plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FadeEnd {
    Attack,
    #[default]
    Release,
}

impl FadeEnd {
    pub fn name(self) -> &'static str {
        match self {
            FadeEnd::Attack => "attack",
            FadeEnd::Release => "release",
        }
    }
}

/// The most a slice is turned up, as a level (12 dB).
pub const MAX_SLICE_LEVEL: f32 = 3.981_071_7;

/// One key's part of the drum recording; points are fractions of the recording's length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrumSlice {
    pub start: f32,
    pub end: f32,
    pub semis: f32,
    pub mode: SliceMode,
    pub reverse: bool,
    pub level: f32,
    /// From -1 (left) to 1 (right).
    pub pan: f32,
    /// The share of the slice the fade takes, 0 to 1.
    pub fade: f32,
    pub fade_end: FadeEnd,
    /// The recording's two channels lie on top of each other in the middle, not left and right.
    pub stacked: bool,
}

impl Default for DrumSlice {
    fn default() -> Self {
        DrumSlice {
            start: 0.0,
            end: 0.0,
            semis: 0.0,
            mode: SliceMode::Once,
            reverse: false,
            level: 1.0,
            pan: 0.0,
            fade: 0.0,
            fade_end: FadeEnd::Release,
            stacked: false,
        }
    }
}

impl DrumSlice {
    /// The slice's first frame and the frame after its last, in a recording of `len` frames.
    pub fn frames(&self, len: usize) -> (usize, usize) {
        let at = |f: f32| ((f.clamp(0.0, 1.0) as f64 * len as f64).round() as usize).min(len);
        let start = at(self.start);
        (start, at(self.end).max(start))
    }

    /// How much of the slice is let through at frame `pos` of its part `from` to `to`.
    fn faded(&self, pos: f64, from: usize, to: usize) -> f32 {
        if self.fade <= 0.0 {
            return 1.0;
        }
        let span = (to - from) as f64;
        let played = if self.reverse { to as f64 - 1.0 - pos } else { pos - from as f64 };
        let into = if self.fade_end == FadeEnd::Attack { played } else { span - played };
        (into / (self.fade.min(1.0) as f64 * span).max(1.0)).clamp(0.0, 1.0) as f32
    }

    /// What the left and the right are multiplied by: exactly 1 in the middle.
    fn sides(&self) -> [f32; 2] {
        let pan = self.pan.clamp(-1.0, 1.0);
        [(1.0 - pan).min(1.0), (1.0 + pan).min(1.0)]
    }

    /// The slice with its level, pan and fade inside their ranges.
    pub fn clamped(self) -> DrumSlice {
        let within = |x: f32, lo: f32, hi: f32, rest: f32| if x.is_finite() { x.clamp(lo, hi) } else { rest };
        DrumSlice {
            level: within(self.level, 0.0, MAX_SLICE_LEVEL, 1.0),
            pan: within(self.pan, -1.0, 1.0, 0.0),
            fade: within(self.fade, 0.0, 1.0, 0.0),
            ..self
        }
    }

    /// The fraction of a `len`-frame recording at which frame `frame` lies.
    pub fn at(frame: usize, len: usize) -> f32 {
        if len == 0 { 0.0 } else { (frame as f64 / len as f64) as f32 }
    }
}

/// The slice a key plays.
pub fn slice_of(note: u8) -> usize {
    (note as i32 - FIRST_DRUM_KEY as i32).rem_euclid(SLICES as i32) as usize
}

#[derive(Clone)]
struct Hit {
    slice: usize,
    note: u8,
    pos: f64,
    gain: f32,
    fade: f32,
    held: bool,
    on: bool,
    age: u64,
    reader: Reader,
}

/// A drum sampler: each key plays its slice of one recording, then the transient shaper.
pub struct DrumSampler {
    hits: Vec<Hit>,
    pub slices: [DrumSlice; SLICES],
    shaper: Shaper,
    clock: u64,
    pub volume: f32,
}

impl DrumSampler {
    pub fn new(rate: f32) -> DrumSampler {
        let hit = Hit {
            slice: 0,
            note: 0,
            pos: 0.0,
            gain: 0.0,
            fade: 1.0,
            held: false,
            on: false,
            age: 0,
            reader: Reader::with_max_stretch(4.0),
        };
        DrumSampler {
            hits: vec![hit; MAX_VOICES],
            slices: [DrumSlice::default(); SLICES],
            shaper: Shaper::new(rate),
            clock: 0,
            volume: 1.0,
        }
    }

    /// Sets the transient shaper: attack, gain, release, timing (0.5, 0.5, 0.5 leaves the sound
    /// exactly as it is).
    pub fn set_shaper(&mut self, p: [f32; 4]) {
        self.shaper.set(p);
    }

    pub fn active_voices(&self) -> usize {
        self.hits.iter().filter(|h| h.on).count()
    }

    /// The frame of the recording the newest sounding hit is at.
    pub fn head(&self) -> Option<f64> {
        self.hits.iter().filter(|h| h.on).max_by_key(|h| h.age).map(|h| h.pos)
    }

    pub fn all_notes_off(&mut self) {
        for h in &mut self.hits {
            h.held = false;
        }
    }

    /// Silences every slice at once (the sample is being replaced).
    pub fn stop(&mut self) {
        for h in &mut self.hits {
            h.on = false;
            h.held = false;
        }
    }

    pub fn note_on(&mut self, note: u8, velocity: f32, len: usize) {
        let slice = slice_of(note);
        let s = self.slices[slice];
        let (start, end) = s.frames(len);
        if len == 0 || end <= start && s.mode != SliceMode::ToEnd {
            return;
        }
        for h in self.hits.iter_mut().filter(|h| h.on && h.slice == slice) {
            h.held = false;
            h.fade = h.fade.min(1.0) - 1e-6;
        }
        self.clock += 1;
        let i = self
            .hits
            .iter()
            .position(|h| !h.on)
            .unwrap_or_else(|| (0..self.hits.len()).min_by_key(|&i| self.hits[i].age).unwrap_or(0));
        let h = &mut self.hits[i];
        h.slice = slice;
        h.note = note;
        h.gain = velocity_gain(velocity);
        h.fade = 1.0;
        h.held = true;
        h.on = true;
        h.age = self.clock;
        h.pos = if s.reverse { end.max(start + 1) as f64 - 1.0 } else { start as f64 };
    }

    pub fn note_off(&mut self, note: u8) {
        for h in self.hits.iter_mut().filter(|h| h.on && h.note == note) {
            h.held = false;
            if self.slices[h.slice].mode == SliceMode::Loop {
                h.fade = h.fade.min(1.0) - 1e-6;
            }
        }
    }

    /// Adds the sounding slices to `out` (shaped).
    pub fn render(&mut self, sample: &Sample, out: &mut [Frame], scratch: &mut [Frame]) {
        let frames = &sample.frames;
        let buf = &mut scratch[..out.len()];
        buf.fill([0.0; 2]);
        for h in self.hits.iter_mut().filter(|h| h.on) {
            let s = self.slices[h.slice];
            let step = ratio(s.semis as f64);
            let (start, end) = s.frames(frames.len());
            let (from, to) = match s.mode {
                SliceMode::ToEnd if s.reverse => (0, end.max(start + 1)),
                SliceMode::ToEnd => (start, frames.len()),
                _ => (start, end),
            };
            let to = to.min(frames.len());
            let [l, r] = s.sides();
            for o in buf.iter_mut() {
                if h.fade < 1.0 {
                    h.fade -= 1.0 / FADE_FRAMES;
                    if h.fade <= 0.0 {
                        h.on = false;
                        break;
                    }
                }
                let mut x = read(&mut h.reader, frames, h.pos, step);
                if s.stacked {
                    x = [0.5 * (x[0] + x[1]); 2];
                }
                let g = h.gain * s.level * h.fade.min(1.0) * s.faded(h.pos, from, to);
                o[0] += x[0] * g * l;
                o[1] += x[1] * g * r;
                h.pos += if s.reverse { -step } else { step };
                let past = if s.reverse { h.pos < from as f64 } else { h.pos >= to as f64 };
                if past {
                    if s.mode == SliceMode::Loop && h.held && to > from {
                        let span = (to - from) as f64;
                        h.pos = from as f64 + (h.pos - from as f64).rem_euclid(span);
                    } else {
                        h.on = false;
                        break;
                    }
                }
            }
        }
        self.shaper.process(buf);
        for (o, b) in out.iter_mut().zip(buf.iter()) {
            o[0] += b[0] * self.volume;
            o[1] += b[1] * self.volume;
        }
    }
}

/// What the drum sampler's shaper makes of `buf`, a sound at `rate` frames a second.
pub fn shape_hit(p: [f32; 4], rate: f32, buf: &mut [Frame]) {
    let mut s = Shaper::new(rate);
    s.set(p);
    s.process(buf);
}

/// The milliseconds a timing value stands for.
pub fn shaper_ms(v: f32) -> f32 {
    2.0 * 25f32.powf(v.clamp(0.0, 1.0))
}

/// A transient shaper: a fast and a slow level follower tell the onset of a hit from its body;
/// the onset and the body are raised or lowered separately, then the gain.
struct Shaper {
    rate: f32,
    attack_db: f32,
    release_db: f32,
    gain: f32,
    fast_coef: f32,
    slow_coef: f32,
    fast: f32,
    slow: f32,
    neutral: bool,
}

impl Shaper {
    fn new(rate: f32) -> Shaper {
        let mut s = Shaper {
            rate,
            attack_db: 0.0,
            release_db: 0.0,
            gain: 1.0,
            fast_coef: 0.0,
            slow_coef: 0.0,
            fast: 0.0,
            slow: 0.0,
            neutral: true,
        };
        s.set([0.5, 0.5, 0.5, 0.5]);
        s
    }

    fn set(&mut self, p: [f32; 4]) {
        self.attack_db = (p[0].clamp(0.0, 1.0) - 0.5) * 24.0;
        self.gain = db((p[1].clamp(0.0, 1.0) - 0.5) * 24.0);
        self.release_db = (p[2].clamp(0.0, 1.0) - 0.5) * 24.0;
        let ms = shaper_ms(p[3]);
        self.fast_coef = (-1.0 / (0.001 * ms * 0.2 * self.rate)).exp();
        self.slow_coef = (-1.0 / (0.001 * ms * 4.0 * self.rate)).exp();
        self.neutral = self.attack_db == 0.0 && self.release_db == 0.0;
    }

    fn process(&mut self, buf: &mut [Frame]) {
        if self.neutral {
            if self.gain != 1.0 {
                for f in buf.iter_mut() {
                    f[0] *= self.gain;
                    f[1] *= self.gain;
                }
            }
            return;
        }
        for f in buf.iter_mut() {
            let x = f[0].abs().max(f[1].abs());
            self.fast = if x > self.fast { x } else { x + self.fast_coef * (self.fast - x) };
            self.slow = x + self.slow_coef * (self.slow - x);
            let onset = ((self.fast - self.slow) / (self.fast + 1e-6)).clamp(0.0, 1.0);
            let g = db(self.attack_db * onset + self.release_db * (1.0 - onset)) * self.gain;
            f[0] *= g;
            f[1] *= g;
        }
    }
}
