//! A drum voice of two oscillators with a sound of its own on every key. Values: pitch,
//! waveform, envelope and cross modulation of the first oscillator; with SHIFT the pitch,
//! waveform and envelope of the second, and the low-pass both go through.

use crate::Params;
use crate::layers::layer_shape;
use crate::sampler::SLICES;
use crate::shape::{LowPass, bipolar, follow_hz, mix, state};

/// The waves either oscillator plays, in the order its encoder steps them.
pub const TONE_WAVES: [&str; 5] = ["sine", "triangle", "saw", "square", "noise"];
const NOISE: usize = 4;
/// Random values the noise takes in one cycle of its pitch, so a higher pitch is a brighter hiss.
const NOISE_STEPS: f64 = 16.0;
/// How many pitches an oscillator's encoder steps through, a semitone apart.
pub const TONE_PITCHES: usize = 97;
/// The lowest of them, as a MIDI note.
pub const LOWEST_PITCH: f64 = 16.0;
/// The shortest and longest fall of an envelope, in seconds to a thousandth.
const FALL: (f64, f64) = (0.01, 3.0);
/// The shortest fall of an envelope whose pitch drops.
const SHORTEST_DROP: f64 = 0.06;
/// The furthest an envelope starts the pitch above where it lands, in semitones.
pub const MAX_DROP: f64 = 48.0;
/// The pitch's drop is over this many times sooner than the sound.
const DROP_RATE: f64 = 12.0;
/// Below this an envelope keeps its oscillator silent.
const SILENT: f32 = 0.005;
/// The furthest the second oscillator swings the first's phase, in radians.
pub const MAX_CROSS: f64 = 12.0;
/// The cutoff at 0, in Hz.
const DARKEST_HZ: f64 = 60.0;
/// The steepest phase step a wave's edges are rounded for.
const MAX_STEP: f64 = 0.49;
/// Samples between two steps of a dropping pitch.
const PITCH_EVERY: u32 = 16;
/// Level of one oscillator alone.
const LEVEL: f64 = 0.6;

/// The sound of one key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    /// Pitch, waveform, envelope and cross modulation of the first oscillator.
    pub main: Params,
    /// Pitch, waveform and envelope of the second oscillator, then the cutoff.
    pub shifted: Params,
}

/// The sounds of all the keys.
pub type Tones = [Tone; SLICES];

/// The pitch of a value as a MIDI note.
pub fn tone_note(v: f32) -> f64 {
    LOWEST_PITCH + (v.clamp(0.0, 1.0) as f64 * TONE_PITCHES as f64 - 0.5).clamp(0.0, (TONE_PITCHES - 1) as f64)
}

/// The pitch of a value in Hz.
pub fn tone_hz(v: f32) -> f64 {
    440.0 * 2f64.powf((tone_note(v) - 69.0) / 12.0)
}

/// The value whose pitch is MIDI note `note`.
pub fn tone_pitch(note: f64) -> f32 {
    (((note - LOWEST_PITCH).round().clamp(0.0, (TONE_PITCHES - 1) as f64) + 0.5) / TONE_PITCHES as f64) as f32
}

/// Which of `TONE_WAVES` a waveform value picks.
pub fn tone_wave(v: f32) -> usize {
    state(v, TONE_WAVES.len())
}

/// The waveform value of wave `k`.
pub fn wave_value(k: usize) -> f32 {
    (k.min(NOISE) as f32 + 0.5) / TONE_WAVES.len() as f32
}

/// The low-pass's cutoff in Hz.
pub fn tone_cutoff(v: f32) -> f64 {
    follow_hz(v, DARKEST_HZ)
}

/// How far a cross modulation value swings the first oscillator's phase, in radians.
pub fn tone_cross(v: f32) -> f64 {
    let v = v.clamp(0.0, 1.0) as f64;
    MAX_CROSS * v * v
}

/// What an envelope value does to its oscillator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fall {
    /// Seconds to a thousandth of the level; 0 keeps it silent.
    pub seconds: f64,
    /// Semitones above its pitch that the oscillator starts at.
    pub drop: f64,
}

impl Fall {
    /// Silent at 0, then a longer and longer fall to the middle; past it the fall shortens
    /// again and the pitch drops from further and further up.
    pub fn of(v: f32) -> Fall {
        let x = v.clamp(0.0, 1.0);
        if x < SILENT {
            return Fall { seconds: 0.0, drop: 0.0 };
        }
        let x = 2.0 * x as f64 - 1.0;
        if x <= 0.0 {
            Fall { seconds: FALL.0 * (FALL.1 / FALL.0).powf(x + 1.0), drop: 0.0 }
        } else {
            Fall { seconds: FALL.1 * (SHORTEST_DROP / FALL.1).powf(x), drop: MAX_DROP * x }
        }
    }

    /// The level `t` seconds after the hit.
    pub fn level(self, t: f64) -> f64 {
        if self.seconds <= 0.0 { 0.0 } else { 10f64.powf(-3.0 * t / self.seconds) }
    }

    /// Semitones above its pitch `t` seconds after the hit.
    pub fn above(self, t: f64) -> f64 {
        if self.seconds <= 0.0 { 0.0 } else { self.drop * (-DROP_RATE * t / self.seconds).exp() }
    }
}

/// The envelope value that falls in `seconds` without moving the pitch.
pub fn fall_value(seconds: f64) -> f32 {
    (0.5 * (seconds / FALL.0).ln() / (FALL.1 / FALL.0).ln()).clamp(SILENT as f64, 0.5) as f32
}

/// The envelope value that falls in `seconds` with a dropping pitch.
pub fn drop_value(seconds: f64) -> f32 {
    (0.5 + 0.5 * (seconds / FALL.1).ln() / (SHORTEST_DROP / FALL.1).ln()).clamp(0.5, 1.0) as f32
}

/// One oscillator as it runs.
struct Side {
    phase: f64,
    /// Place in the row of random values the noise reads.
    grain: f64,
    seed: u64,
    level: f64,
    /// How much of the pitch's drop is left.
    left: f64,
    fall: f64,
    settle: f64,
    drop: f64,
    key: (f32, f32),
    inc: f64,
    now: f64,
    wait: u32,
}

impl Side {
    fn new(seed: u64) -> Side {
        Side {
            phase: 0.0,
            grain: 0.0,
            seed,
            level: 1.0,
            left: 1.0,
            fall: 0.0,
            settle: 0.0,
            drop: 0.0,
            key: (f32::NAN, f32::NAN),
            inc: 0.0,
            now: 0.0,
            wait: 0,
        }
    }

    #[inline]
    fn set(&mut self, pitch: f32, envelope: f32, rate: f64) {
        if self.key == (pitch, envelope) {
            return;
        }
        self.key = (pitch, envelope);
        let f = Fall::of(envelope);
        self.inc = tone_hz(pitch) / rate;
        self.drop = f.drop;
        (self.fall, self.settle) = if f.seconds > 0.0 {
            (10f64.powf(-3.0 / (f.seconds * rate)), (-DROP_RATE / (f.seconds * rate)).exp())
        } else {
            (0.0, 0.0)
        };
        self.wait = 0;
    }

    /// The level and phase step of this sample.
    #[inline]
    fn step(&mut self, ratio: f64) -> (f64, f64) {
        if self.wait == 0 {
            self.wait = PITCH_EVERY;
            let above = self.drop * self.left;
            self.now = self.inc * if above == 0.0 { 1.0 } else { 2f64.powf(above / 12.0) };
        }
        self.wait -= 1;
        let level = if self.fall > 0.0 { self.level } else { 0.0 };
        self.level *= self.fall;
        self.left *= self.settle;
        (level, self.now * ratio)
    }

    /// The wave at this sample, moved on by `inc` cycles.
    #[inline]
    fn wave(&mut self, k: usize, inc: f64) -> f64 {
        let x = if k == NOISE {
            bipolar(mix(self.seed ^ self.grain.floor() as i64 as u64))
        } else {
            layer_shape(k, self.phase, inc.abs().min(MAX_STEP))
        };
        self.phase = (self.phase + inc).rem_euclid(1.0);
        self.grain += inc * NOISE_STEPS;
        x
    }
}

/// Straight up to one oscillator's level, then bent so that two together stay under full scale.
fn knee(x: f64) -> f64 {
    let over = x.abs() - LEVEL;
    if over <= 0.0 { x } else { x.signum() * (LEVEL + (1.0 - LEVEL) * (over / (1.0 - LEVEL)).tanh()) }
}

pub struct ToneVoice {
    sides: [Side; 2],
    ratio: f64,
    rate: f32,
    filter: LowPass,
}

impl ToneVoice {
    pub fn new(sr: f32, seed: u64) -> ToneVoice {
        ToneVoice {
            sides: [Side::new(mix(seed)), Side::new(mix(seed ^ 0x5bd1_e995))],
            ratio: 1.0,
            rate: sr,
            filter: LowPass::new(),
        }
    }

    pub fn set_ratio(&mut self, ratio: f64) {
        self.ratio = ratio;
    }

    pub fn tick(&mut self, p: &Params, shifted: &Params) -> f32 {
        let rate = self.rate as f64;
        let [one, two] = &mut self.sides;
        one.set(p[0], p[2], rate);
        two.set(shifted[0], shifted[2], rate);
        let (level2, inc2) = two.step(self.ratio);
        let b = level2 * two.wave(tone_wave(shifted[1]), inc2);
        let (level1, inc1) = one.step(self.ratio);
        // Scaled by the second's own step, so the swing in phase is the same at every pitch.
        let a = level1 * one.wave(tone_wave(p[1]), inc1 + tone_cross(p[3]) * inc2 * b);
        self.filter.follow(shifted[3], DARKEST_HZ / rate, self.rate);
        knee(self.filter.tick((LEVEL * (a + b)) as f32) as f64) as f32
    }
}

/// A kit's name, and the sound of every key.
pub type Kit = (&'static str, fn() -> Tones);

/// The kits a drum kit of this engine can start from.
pub const KITS: [Kit; 3] = [("First kit", first_kit), ("Low kit", low_kit), ("Tin kit", tin_kit)];

/// One oscillator of a key written out: MIDI note, wave and envelope value.
type Part = (f64, usize, f32);

const SINE: usize = 0;
const TRIANGLE: usize = 1;
const SQUARE: usize = 3;

fn tone((n1, w1, e1): Part, cross: f32, (n2, w2, e2): Part, cutoff: f32) -> Tone {
    Tone { main: [tone_pitch(n1), wave_value(w1), e1, cross], shifted: [tone_pitch(n2), wave_value(w2), e2, cutoff] }
}

const OFF: Part = (60.0, SINE, 0.0);

/// The kit a sound starts with when it changes to this engine.
pub fn first_kit() -> Tones {
    let (f, d) = (fall_value, drop_value);
    [
        tone((33.0, SINE, d(0.45)), 0.0, (76.0, NOISE, f(0.02)), 0.8),
        tone((36.0, SINE, d(0.25)), 0.1, (60.0, SQUARE, f(0.015)), 0.9),
        tone((54.0, TRIANGLE, f(0.16)), 0.2, (88.0, NOISE, f(0.24)), 0.9),
        tone((57.0, SINE, f(0.1)), 0.35, (94.0, NOISE, f(0.14)), 1.0),
        tone((84.0, NOISE, f(0.2)), 0.0, (79.0, SQUARE, f(0.02)), 0.75),
        tone((108.0, NOISE, f(0.05)), 0.0, (104.0, SQUARE, f(0.03)), 1.0),
        tone((108.0, NOISE, f(0.11)), 0.0, (102.0, SQUARE, f(0.05)), 1.0),
        tone((108.0, NOISE, f(0.5)), 0.0, (104.0, SQUARE, f(0.3)), 1.0),
        tone((40.0, SINE, d(0.5)), 0.0, (47.0, TRIANGLE, f(0.06)), 0.7),
        tone((45.0, SINE, d(0.45)), 0.0, (52.0, TRIANGLE, f(0.06)), 0.7),
        tone((50.0, SINE, d(0.4)), 0.0, (57.0, TRIANGLE, f(0.06)), 0.7),
        tone((55.0, SINE, d(0.35)), 0.0, (62.0, TRIANGLE, f(0.06)), 0.7),
        tone((98.0, SQUARE, f(1.2)), 0.55, (105.0, SQUARE, f(1.6)), 0.95),
        tone((90.0, SQUARE, f(0.7)), 0.3, (97.0, SQUARE, f(0.5)), 0.95),
        tone((79.0, SQUARE, f(0.25)), 0.0, (86.0, SQUARE, f(0.18)), 0.75),
        tone((91.0, SINE, f(0.04)), 0.0, (103.0, TRIANGLE, f(0.02)), 0.9),
        tone((84.0, SINE, f(0.07)), 0.2, (96.0, SINE, f(0.05)), 0.9),
        tone((100.0, NOISE, f(0.06)), 0.0, OFF, 0.95),
        tone((74.0, SINE, d(0.18)), 0.0, (81.0, SINE, f(0.05)), 0.9),
        tone((69.0, SINE, d(0.18)), 0.0, (76.0, SINE, f(0.05)), 0.9),
        tone((72.0, SINE, f(0.9)), 0.4, (91.0, SINE, f(0.4)), 1.0),
        tone((60.0, SINE, f(0.6)), 0.65, (71.0, SINE, f(0.5)), 0.9),
        tone((88.0, NOISE, d(0.5)), 0.0, OFF, 0.9),
        tone((28.0, SINE, f(1.6)), 0.0, (40.0, SINE, f(0.4)), 0.6),
    ]
}

/// Moves a key's pitches by `semis`, lengthens its falls `times` over and turns its cutoff.
fn changed(t: Tone, semis: f64, times: f64, cutoff: f32) -> Tone {
    let pitch = |v: f32| tone_pitch(tone_note(v) + semis);
    let fall = |v: f32| match Fall::of(v) {
        f if f.seconds <= 0.0 => v,
        f if f.drop > 0.0 => drop_value((f.seconds * times).max(SHORTEST_DROP)),
        f => fall_value(f.seconds * times),
    };
    let (m, s) = (t.main, t.shifted);
    Tone {
        main: [pitch(m[0]), m[1], fall(m[2]), m[3]],
        shifted: [pitch(s[0]), s[1], fall(s[2]), (s[3] * cutoff).clamp(0.0, 1.0)],
    }
}

/// Longer, lower and darker.
fn low_kit() -> Tones {
    first_kit().map(|t| changed(t, -5.0, 1.8, 0.75))
}

/// Short, high and clanging.
fn tin_kit() -> Tones {
    first_kit().map(|t| {
        let t = changed(t, 7.0, 0.6, 1.0);
        Tone { main: [t.main[0], t.main[1], t.main[2], (t.main[3] + 0.4).min(1.0)], ..t }
    })
}
