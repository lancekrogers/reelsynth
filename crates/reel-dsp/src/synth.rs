use crate::decimate::Decimator;
use crate::env::{Adsr, Env, Stage};
use crate::fm::FmVoice;
use crate::phase::PhaseVoice;
use crate::string::StringVoice;

pub const MAX_VOICES: usize = 8;
pub const MAX_OVERSAMPLE: usize = 16;
const VOICE_GAIN: f32 = 0.12;
const BLOCK: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Fm,
    String,
    Phase,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Fm, Kind::String, Kind::Phase];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Fm => "fm",
            Kind::String => "string",
            Kind::Phase => "phase",
        }
    }

    pub fn param_names(self) -> [&'static str; 4] {
        match self {
            Kind::Fm => ["amount", "frequency", "topology", "detune"],
            Kind::String => ["tension", "impulse decay", "detune", "impulse type"],
            Kind::Phase => ["phase shift", "distortion", "phase filter", "phase tilt"],
        }
    }

    /// Internal rate as a multiple of the output rate. FM and Phase reach far above
    /// Nyquist on high notes; the String loop is band-limited by its own filters.
    pub fn default_oversample(self) -> usize {
        match self {
            Kind::Fm | Kind::Phase => 4,
            Kind::String => 1,
        }
    }
}

pub type Params = [f32; 4];

// Voices live inline in a fixed pool; boxing would allocate on every note.
#[allow(clippy::large_enum_variant)]
enum Osc {
    Fm(FmVoice),
    String(StringVoice),
    Phase(PhaseVoice),
}

struct Slot {
    osc: Osc,
    env: Adsr,
    note: u8,
    gain: f32,
    age: u64,
    held: bool,
}

impl Slot {
    fn idle(kind: Kind, env: Env, sr: f32) -> Self {
        let p = [0.0; 4];
        let osc = match kind {
            Kind::Fm => Osc::Fm(FmVoice::new(60, &p, sr)),
            Kind::String => Osc::String(StringVoice::with_capacity(sr)),
            Kind::Phase => Osc::Phase(PhaseVoice::new(60, &p, sr)),
        };
        Slot { osc, env: Adsr::new(env, sr), note: 0, gain: 0.0, age: 0, held: false }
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
        }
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
        }
        s.env = Adsr::new(self.env, sr);
        s.env.gate_on();
        s.note = note;
        s.gain = VOICE_GAIN * (0.3 + 0.7 * velocity.clamp(0.0, 1.0));
        s.age = clock;
        s.held = true;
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

    pub fn note_off(&mut self, note: u8) {
        for s in self.slots.iter_mut().filter(|s| s.note == note && s.held) {
            s.held = false;
            s.env.gate_off();
        }
    }

    pub fn active_voices(&self) -> usize {
        self.slots.iter().filter(|s| s.env.stage != Stage::Idle).count()
    }

    pub fn render(&mut self, out: &mut [f32]) {
        let factor = self.oversample();
        for chunk in out.chunks_mut(BLOCK) {
            let n = chunk.len() * factor;
            let scratch = &mut self.scratch[..n];
            scratch.fill(0.0);
            let p = self.params;
            for &i in &self.order {
                let s = &mut self.slots[i];
                if s.env.stage == Stage::Idle {
                    continue;
                }
                for o in scratch.iter_mut() {
                    let x = match &mut s.osc {
                        Osc::Fm(v) => v.tick(&p),
                        Osc::String(v) => v.tick(&p),
                        Osc::Phase(v) => v.tick(&p),
                    };
                    *o += x * s.env.step() * s.gain;
                }
            }
            self.decimator.process(scratch, chunk);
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

pub fn seconds(s: f32, sr: f32) -> usize {
    (s * sr).round() as usize
}
