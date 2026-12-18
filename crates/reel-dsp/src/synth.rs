use crate::decimate::Decimator;
use crate::dual::DualVoice;
use crate::env::{Adsr, Env, Stage};
use crate::fm::FmVoice;
use crate::phase::PhaseVoice;
use crate::play::{Play, PlayMode};
use crate::string::StringVoice;

pub const MAX_VOICES: usize = 8;
pub const MAX_OVERSAMPLE: usize = 16;
const VOICE_GAIN: f32 = 0.12;
/// How much a soft key is quieter than a hard one: velocity 0 plays at 1 minus this.
pub const VELOCITY_CURVE: f32 = 0.7;
const BLOCK: usize = 64;
/// Keys remembered for mono, legato and unison, so releasing one returns to the one before.
const HELD: usize = 16;
/// Each unison voice is quieter so eight of them sum to about the level of one.
const UNISON_GAIN: f32 = 0.353_553_4;
/// Where in its waveform each unison voice starts, in periods: chosen so the voices add like
/// unrelated ones (about the square root of eight) for the first six harmonics from the start.
const UNISON_PHASES: [f64; MAX_VOICES] = [0.0, 0.4285, 0.714, 0.8565, 0.856, 0.7125, 0.426, 0.9965];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Fm,
    String,
    Phase,
    Dual,
    Sampler,
    Drums,
}

impl Kind {
    pub const ALL: [Kind; 6] = [Kind::Fm, Kind::String, Kind::Phase, Kind::Dual, Kind::Sampler, Kind::Drums];
    /// The engines that make their sound from a model, not from a recording.
    pub const MODELLED: [Kind; 4] = [Kind::Fm, Kind::String, Kind::Phase, Kind::Dual];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Fm => "fm",
            Kind::String => "string",
            Kind::Phase => "phase",
            Kind::Dual => "dual-wave",
            Kind::Sampler => "sampler",
            Kind::Drums => "drum-sampler",
        }
    }

    pub fn samples(self) -> bool {
        matches!(self, Kind::Sampler | Kind::Drums)
    }

    pub fn param_names(self) -> [&'static str; 4] {
        match self {
            Kind::Fm => ["amount", "frequency", "topology", "detune"],
            Kind::String => ["tension", "impulse decay", "detune", "impulse type"],
            Kind::Phase => ["phase shift", "distortion", "phase filter", "phase tilt"],
            Kind::Dual => ["waveform", "modulation", "cutoff", "resonance"],
            Kind::Sampler => ["start", "loop in", "loop out", "end"],
            Kind::Drums => ["attack", "gain", "release", "timing"],
        }
    }

    /// Internal rate as a multiple of the output rate. FM and Phase reach far above
    /// Nyquist on high notes; the String loop is band-limited by its own filters.
    pub fn default_oversample(self) -> usize {
        match self {
            Kind::Fm | Kind::Phase => 4,
            Kind::Dual => 2,
            Kind::String | Kind::Sampler | Kind::Drums => 1,
        }
    }

    /// Engines whose voices spread across the stereo field, not only the middle.
    pub fn stereo(self) -> bool {
        matches!(self, Kind::Dual)
    }
}

pub type Params = [f32; 4];

// Voices live inline in a fixed pool; boxing would allocate on every note.
#[allow(clippy::large_enum_variant)]
enum Osc {
    Fm(FmVoice),
    String(StringVoice),
    Phase(PhaseVoice),
    Dual(DualVoice),
}

struct Slot {
    osc: Osc,
    env: Adsr,
    note: u8,
    gain: f32,
    age: u64,
    held: bool,
    /// Pitch in semitones (MIDI note numbers) the oscillator was started at.
    base: f64,
    pitch: f64,
    target: f64,
    /// Glide in semitones per output frame.
    glide: f64,
    /// Fixed offset in cents (unison).
    detune: f64,
    /// Pitch the oscillator plays now, bend and detune included.
    applied: f64,
}

impl Osc {
    fn offset(&mut self, cycles: f64) {
        match self {
            Osc::Fm(v) => v.offset(cycles),
            Osc::Phase(v) => v.offset(cycles),
            Osc::Dual(v) => v.offset(cycles),
            Osc::String(v) => v.offset(cycles),
        }
    }

    fn set_pitch(&mut self, base: f64, pitch: f64) {
        let ratio = 2f64.powf((pitch - base) / 12.0);
        match self {
            Osc::Fm(v) => v.set_ratio(ratio),
            Osc::Phase(v) => v.set_ratio(ratio),
            Osc::Dual(v) => v.set_ratio(ratio),
            Osc::String(v) => v.retune(note_hz(base as f32) as f64 * ratio),
        }
    }
}

impl Slot {
    fn idle(kind: Kind, env: Env, sr: f32) -> Self {
        let p = [0.0; 4];
        let osc = match kind {
            Kind::Fm | Kind::Sampler | Kind::Drums => Osc::Fm(FmVoice::new(60, &p, sr)),
            Kind::String => Osc::String(StringVoice::with_capacity(sr)),
            Kind::Phase => Osc::Phase(PhaseVoice::new(60, &p, sr)),
            Kind::Dual => Osc::Dual(DualVoice::new(60, &p, sr)),
        };
        Slot {
            osc,
            env: Adsr::new(env, sr),
            note: 0,
            gain: 0.0,
            age: 0,
            held: false,
            base: 0.0,
            pitch: 0.0,
            target: 0.0,
            glide: 0.0,
            detune: 0.0,
            applied: 0.0,
        }
    }

    fn sounding(&self) -> bool {
        self.env.stage != Stage::Idle
    }

    /// Pitch with `bend` semitones and the voice's detune, never below MIDI note 0, the lowest
    /// pitch a String delay line holds.
    fn effective(&self, bend: f64) -> f64 {
        (self.pitch + bend + self.detune / 100.0).max(0.0)
    }

    fn apply_pitch(&mut self, bend: f64) {
        let e = self.effective(bend);
        if e != self.applied {
            self.osc.set_pitch(self.base, e);
            self.applied = e;
        }
    }

    /// Moves toward the target note, gliding over `frames` output frames, or at once.
    fn aim(&mut self, note: u8, frames: f64) {
        self.target = note as f64;
        if frames > 0.0 {
            self.glide = (self.target - self.pitch) / frames;
        } else {
            self.pitch = self.target;
            self.glide = 0.0;
        }
    }

    fn advance(&mut self, frames: usize) {
        if self.pitch == self.target {
            return;
        }
        let next = self.pitch + self.glide * frames as f64;
        let past = if self.glide > 0.0 { next >= self.target } else { next <= self.target };
        self.pitch = if past || self.glide == 0.0 { self.target } else { next };
    }
}

/// Eight voices of one engine. Voices and their delay lines are allocated when the synth is
/// made; playing notes allocates nothing.
pub struct Synth {
    kind: Kind,
    pub params: Params,
    pub env: Env,
    pub sr: f32,
    slots: Vec<Slot>,
    order: Vec<usize>,
    clock: u64,
    decimator: Decimator,
    scratch: Vec<f32>,
    side_decimator: Decimator,
    side_scratch: Vec<f32>,
    play: Play,
    bend: f32,
    held: [(u8, f32); HELD],
    n_held: usize,
    pitch_offset: f64,
    curve: f32,
}

pub fn note_hz(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

impl Synth {
    pub fn new(kind: Kind, params: Params, env: Env, sr: f32) -> Self {
        Self::with_oversample(kind, params, env, sr, kind.default_oversample())
    }

    pub fn with_oversample(kind: Kind, params: Params, env: Env, sr: f32, factor: usize) -> Self {
        let factor = factor.clamp(1, MAX_OVERSAMPLE);
        let rate = sr * factor as f32;
        Synth {
            kind,
            params,
            env,
            sr,
            slots: (0..MAX_VOICES).map(|_| Slot::idle(kind, env, rate)).collect(),
            order: Vec::with_capacity(MAX_VOICES),
            clock: 0,
            decimator: Decimator::new(factor),
            scratch: vec![0.0; BLOCK * factor],
            side_decimator: Decimator::new(factor),
            side_scratch: vec![0.0; BLOCK * factor],
            play: Play::default(),
            bend: 0.0,
            held: [(0, 0.0); HELD],
            n_held: 0,
            pitch_offset: 0.0,
            curve: VELOCITY_CURVE,
        }
    }

    pub fn play(&self) -> Play {
        self.play
    }

    /// Sets the play mode, portamento, bend range, volume and unison spread. Changing the mode
    /// releases every voice.
    pub fn set_play(&mut self, play: Play) {
        let play = play.clamped();
        if play.mode != self.play.mode {
            self.all_notes_off();
        }
        self.play = play;
    }

    /// Pitch bend from -1 (down by the bend range) to 1 (up by it).
    pub fn set_bend(&mut self, amount: f32) {
        self.bend = if amount.is_finite() { amount.clamp(-1.0, 1.0) } else { 0.0 };
    }

    /// Moves every voice's pitch by `semis` semitones (a modulator), from the next block.
    pub fn set_pitch_offset(&mut self, semis: f64) {
        self.pitch_offset = if semis.is_finite() { semis.clamp(-48.0, 48.0) } else { 0.0 };
    }

    /// How much velocity changes a note's level, 0 (not at all) to 1 (velocity 0 is silent).
    pub fn set_velocity_curve(&mut self, curve: f32) {
        self.curve = if curve.is_finite() { curve.clamp(0.0, 1.0) } else { VELOCITY_CURVE };
    }

    /// New envelope times and sustain for sounding voices too, keeping where each one is.
    pub fn set_env_live(&mut self, env: Env) {
        self.env = env;
        let sr = self.internal_rate();
        for s in self.slots.iter_mut().filter(|s| s.sounding()) {
            s.env.retune(env, sr);
        }
    }

    /// Releases every voice and forgets held keys.
    pub fn all_notes_off(&mut self) {
        self.n_held = 0;
        for s in self.slots.iter_mut() {
            s.held = false;
            s.env.gate_off();
        }
    }

    /// Pitch in semitones that voice `i` plays now, if it sounds.
    pub fn voice_pitch(&self, i: usize) -> Option<f64> {
        self.slots.get(i).filter(|s| s.sounding()).map(|s| s.applied)
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn oversample(&self) -> usize {
        self.decimator.factor()
    }

    /// Output delay in samples added by the decimator.
    pub fn latency(&self) -> usize {
        self.decimator.latency()
    }

    fn internal_rate(&self) -> f32 {
        self.sr * self.oversample() as f32
    }

    pub fn note_on(&mut self, note: u8, velocity: f32) {
        if self.play.mode == PlayMode::Poly {
            self.poly_on(note, velocity);
        } else {
            self.mono_on(note, velocity);
        }
    }

    pub fn note_off(&mut self, note: u8) {
        if self.play.mode == PlayMode::Poly {
            for s in self.slots.iter_mut().filter(|s| s.note == note && s.held) {
                s.held = false;
                s.env.gate_off();
            }
        } else {
            self.mono_off(note);
        }
    }

    fn velocity_gain(&self, velocity: f32) -> f32 {
        let g = VOICE_GAIN * ((1.0 - self.curve) + self.curve * velocity.clamp(0.0, 1.0));
        if self.play.mode == PlayMode::Unison { g * UNISON_GAIN } else { g }
    }

    fn poly_on(&mut self, note: u8, velocity: f32) {
        self.clock += 1;
        let p = self.params;
        let sr = self.internal_rate();
        let slots = &self.slots;
        self.order.retain(|&i| slots[i].env.stage != Stage::Idle);
        let i = match (0..MAX_VOICES).find(|&i| self.slots[i].env.stage == Stage::Idle) {
            Some(i) => {
                self.order.push(i);
                i
            }
            None => self.steal_index(),
        };
        let clock = self.clock;
        let s = &mut self.slots[i];
        match &mut s.osc {
            Osc::Fm(v) => *v = FmVoice::new(note, &p, sr),
            Osc::String(v) => v.start(note, &p, sr, clock),
            Osc::Phase(v) => *v = PhaseVoice::new(note, &p, sr),
            Osc::Dual(v) => *v = DualVoice::new(note, &p, sr),
        }
        s.env = Adsr::new(self.env, sr);
        s.env.gate_on();
        s.note = note;
        s.gain = VOICE_GAIN * ((1.0 - self.curve) + self.curve * velocity.clamp(0.0, 1.0));
        s.age = clock;
        s.held = true;
        let n = note as f64;
        (s.base, s.pitch, s.target, s.glide, s.detune, s.applied) = (n, n, n, 0.0, 0.0, n);
        s.apply_pitch(self.bend as f64 * self.play.bend_range as f64 + self.pitch_offset);
    }

    fn voices(&self) -> usize {
        if self.play.mode == PlayMode::Unison { MAX_VOICES } else { 1 }
    }

    fn top(&self) -> Option<(u8, f32)> {
        self.n_held.checked_sub(1).map(|i| self.held[i])
    }

    fn forget(&mut self, note: u8) {
        if let Some(i) = self.held[..self.n_held].iter().position(|h| h.0 == note) {
            self.held.copy_within(i + 1..self.n_held, i);
            self.n_held -= 1;
        }
    }

    fn mono_on(&mut self, note: u8, velocity: f32) {
        let keys_down = self.n_held > 0;
        self.forget(note);
        if self.n_held == HELD {
            self.held.copy_within(1.., 0);
            self.n_held -= 1;
        }
        self.held[self.n_held] = (note, velocity);
        self.n_held += 1;
        let legato = self.play.mode == PlayMode::Legato && keys_down;
        self.move_to(note, velocity, !legato);
    }

    fn mono_off(&mut self, note: u8) {
        let was_top = self.top().map(|t| t.0) == Some(note);
        self.forget(note);
        if !was_top {
            return;
        }
        match self.top() {
            Some((n, v)) => {
                let retrigger = self.play.mode != PlayMode::Legato;
                self.move_to(n, v, retrigger);
            }
            None => {
                for s in self.slots.iter_mut() {
                    if s.held {
                        s.held = false;
                        s.env.gate_off();
                    }
                }
            }
        }
    }

    /// Mono, legato and unison: the voices take `note`, gliding if they sound and portamento is
    /// set. A silent voice starts fresh; a sounding one restarts its envelope from where it is
    /// when `retrigger` is set.
    fn move_to(&mut self, note: u8, velocity: f32, retrigger: bool) {
        self.clock += 1;
        let (p, sr, env, clock) = (self.params, self.internal_rate(), self.env, self.clock);
        let n = self.voices();
        let frames = (self.play.portamento * self.sr) as f64;
        let bend = self.bend as f64 * self.play.bend_range as f64 + self.pitch_offset;
        let spread = self.play.spread as f64;
        let gain = self.velocity_gain(velocity);
        let slots = &self.slots;
        self.order.retain(|&i| slots[i].sounding() && i >= n);
        for (k, &phase) in UNISON_PHASES.iter().enumerate().take(n) {
            self.order.push(k);
            let s = &mut self.slots[k];
            s.detune = if n > 1 { spread * (k as f64 / (n - 1) as f64 - 0.5) } else { 0.0 };
            let seed = clock ^ ((k as u64) << 32);
            if !s.sounding() {
                let f = note as f64;
                match &mut s.osc {
                    Osc::Fm(v) => *v = FmVoice::new(note, &p, sr),
                    Osc::String(v) => v.start(note, &p, sr, seed),
                    Osc::Phase(v) => *v = PhaseVoice::new(note, &p, sr),
                    Osc::Dual(v) => *v = DualVoice::new(note, &p, sr),
                }
                if n > 1 {
                    s.osc.offset(phase);
                }
                (s.base, s.pitch, s.target, s.glide, s.applied) = (f, f, f, 0.0, f);
                s.env = Adsr::new(env, sr);
                s.env.gate_on();
                s.gain = gain;
                s.apply_pitch(bend);
            } else {
                s.aim(note, frames);
                s.apply_pitch(bend);
                if retrigger {
                    s.env.gate_on();
                    s.gain = gain;
                    match &mut s.osc {
                        Osc::Fm(v) => v.retrigger(),
                        Osc::Phase(v) => v.retrigger(),
                        Osc::Dual(_) => {}
                        Osc::String(v) => v.retrigger(
                            note_hz(s.base as f32) as f64 * 2f64.powf((s.applied - s.base) / 12.0),
                            &p,
                            seed,
                        ),
                    }
                }
            }
            s.note = note;
            s.age = clock;
            s.held = true;
        }
    }

    fn steal_index(&self) -> usize {
        let released = self
            .order
            .iter()
            .map(|&i| (i, &self.slots[i]))
            .filter(|(_, s)| !s.held)
            .min_by(|a, b| a.1.env.level.total_cmp(&b.1.env.level));
        match released {
            Some((i, _)) => i,
            None => self.order.iter().copied().min_by_key(|&i| self.slots[i].age).unwrap_or(0),
        }
    }

    pub fn active_voices(&self) -> usize {
        self.slots.iter().filter(|s| s.env.stage != Stage::Idle).count()
    }

    /// The voices' sum, for the middle of the stereo field.
    pub fn render(&mut self, out: &mut [f32]) {
        self.render_parts(out, None);
    }

    /// The middle into `out` and the side into `side`: left is their sum, right their
    /// difference. Side is silent for an engine that does not spread.
    pub fn render_stereo(&mut self, out: &mut [f32], side: &mut [f32]) {
        self.render_parts(out, Some(side));
    }

    fn render_parts(&mut self, out: &mut [f32], mut side: Option<&mut [f32]>) {
        let factor = self.oversample();
        let stereo = self.kind.stereo() && side.is_some();
        for (c, chunk) in out.chunks_mut(BLOCK).enumerate() {
            let n = chunk.len() * factor;
            let scratch = &mut self.scratch[..n];
            let side_scratch = &mut self.side_scratch[..n];
            scratch.fill(0.0);
            side_scratch.fill(0.0);
            let p = self.params;
            let bend = self.bend as f64 * self.play.bend_range as f64 + self.pitch_offset;
            for &i in &self.order {
                let s = &mut self.slots[i];
                if s.env.stage == Stage::Idle {
                    continue;
                }
                s.advance(chunk.len());
                s.apply_pitch(bend);
                for (o, so) in scratch.iter_mut().zip(side_scratch.iter_mut()) {
                    let (x, y) = match &mut s.osc {
                        Osc::Fm(v) => (v.tick(&p), 0.0),
                        Osc::String(v) => (v.tick(&p), 0.0),
                        Osc::Phase(v) => (v.tick(&p), 0.0),
                        Osc::Dual(v) => v.tick(&p),
                    };
                    let g = s.env.step() * s.gain;
                    *o += x * g;
                    *so += y * g;
                }
            }
            let volume = self.play.volume;
            self.decimator.process(scratch, chunk);
            scale(chunk, volume);
            if let Some(side) = side.as_deref_mut() {
                let at = c * BLOCK;
                let to = &mut side[at..at + chunk.len()];
                if stereo {
                    self.side_decimator.process(side_scratch, to);
                    scale(to, volume);
                } else {
                    to.fill(0.0);
                }
            }
        }
    }
}

fn scale(x: &mut [f32], g: f32) {
    if g != 1.0 {
        for v in x.iter_mut() {
            *v *= g;
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Event {
    pub at: usize,
    pub note: u8,
    pub velocity: f32,
    pub on: bool,
}

impl Event {
    pub fn on(at: usize, note: u8, velocity: f32) -> Self {
        Event { at, note, velocity, on: true }
    }
    pub fn off(at: usize, note: u8) -> Self {
        Event { at, note, velocity: 0.0, on: false }
    }
}

/// Renders note events offline at the engine's default oversampling.
pub fn render(kind: Kind, params: Params, env: Env, events: &[Event], frames: usize, sr: f32) -> Vec<f32> {
    render_with(kind, params, env, events, frames, sr, kind.default_oversample())
}

/// Renders note events offline. The decimator's delay is removed, so sound starts at its event.
pub fn render_with(
    kind: Kind,
    params: Params,
    env: Env,
    events: &[Event],
    frames: usize,
    sr: f32,
    oversample: usize,
) -> Vec<f32> {
    let mut ev = events.to_vec();
    ev.sort_by_key(|e| (e.at, e.on));
    let mut synth = Synth::with_oversample(kind, params, env, sr, oversample);
    let skip = synth.latency();
    let total = frames + skip;
    let mut out = vec![0.0; total];
    let (mut pos, mut i) = (0, 0);
    while pos < total {
        while i < ev.len() && ev[i].at <= pos {
            let e = ev[i];
            if e.on {
                synth.note_on(e.note, e.velocity)
            } else {
                synth.note_off(e.note)
            }
            i += 1;
        }
        let end = ev.get(i).map(|e| e.at.min(total)).unwrap_or(total).max(pos + 1);
        synth.render(&mut out[pos..end]);
        pos = end;
    }
    out.drain(..skip);
    out
}

/// Renders note events offline as stereo frames: the middle plus the side on the left, minus
/// it on the right.
pub fn render_frames(
    kind: Kind,
    params: Params,
    env: Env,
    events: &[Event],
    frames: usize,
    sr: f32,
) -> Vec<crate::Frame> {
    let mut ev = events.to_vec();
    ev.sort_by_key(|e| (e.at, e.on));
    let mut synth = Synth::new(kind, params, env, sr);
    let skip = synth.latency();
    let total = frames + skip;
    let (mut mid, mut side) = (vec![0.0; total], vec![0.0; total]);
    let (mut pos, mut i) = (0, 0);
    while pos < total {
        while i < ev.len() && ev[i].at <= pos {
            let e = ev[i];
            if e.on {
                synth.note_on(e.note, e.velocity)
            } else {
                synth.note_off(e.note)
            }
            i += 1;
        }
        let end = ev.get(i).map(|e| e.at.min(total)).unwrap_or(total).max(pos + 1);
        synth.render_stereo(&mut mid[pos..end], &mut side[pos..end]);
        pos = end;
    }
    mid.iter().zip(&side).skip(skip).map(|(m, s)| [m + s, m - s]).collect()
}

pub fn seconds(s: f32, sr: f32) -> usize {
    (s * sr).round() as usize
}
