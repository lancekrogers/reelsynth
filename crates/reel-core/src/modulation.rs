//! What the modulator of a sound does to its values, block by block.

mod sources;

use crate::instrument::MOD_BLOCK;
use crate::sound::{ModKind, Module};
use reel_dsp::lfo::{Lfo, Shape, lfo_hz};
use reel_dsp::{Adsr, Env, Frame, Params};
pub use sources::{
    CONTROLLER_GLIDE, FOLLOW_FALL, FOLLOW_FLOOR_DB, FOLLOW_RISE, MAIN_BEHIND, centred, contour, push_of,
};
use sources::{Controllers, Draws, Follow, MainOut, peak_of, uncentred};

/// What a modulator moves: a module of the sound, or the whole sound on its way to the main out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Engine,
    Envelope,
    Effect,
    Main,
}

impl Target {
    /// The targets of the value and velocity modulators; sound files hold a place among these
    /// three, so the list never grows.
    pub const ALL: [Target; 3] = [Target::Engine, Target::Envelope, Target::Effect];
    /// The targets of the follower, the randomiser and the MIDI controllers.
    pub const WITH_MAIN: [Target; 4] = [Target::Engine, Target::Envelope, Target::Effect, Target::Main];

    pub fn name(self) -> &'static str {
        match self {
            Target::Engine => "engine",
            Target::Envelope => "envelope",
            Target::Effect => "effect",
            Target::Main => "main",
        }
    }

    /// How many values it has: the main out has volume, pan and pitch.
    pub fn values(self) -> usize {
        if self == Target::Main { 3 } else { 4 }
    }
}

/// What the follower listens to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follows {
    Input,
    Envelope,
    Sum,
}

impl Follows {
    pub const ALL: [Follows; 3] = [Follows::Input, Follows::Envelope, Follows::Sum];

    pub fn name(self) -> &'static str {
        match self {
            Follows::Input => "input",
            Follows::Envelope => "envelope",
            Follows::Sum => "sum",
        }
    }
}

/// Shapes the value modulator offers, in encoder order.
pub const VALUE_SHAPES: [Shape; 4] = [Shape::Square, Shape::Ramp, Shape::Saw, Shape::Sine];
/// Shapes the tremolo offers, in encoder order.
pub const TREMOLO_SHAPES: [Shape; 5] = [Shape::Sine, Shape::Saw, Shape::Exp, Shape::Square, Shape::Blip];
/// Largest pitch swing of the tremolo, in semitones each way.
pub const TREMOLO_PITCH: f64 = 2.0;
/// Longest fade-in of the tremolo after a note starts, in seconds.
pub const TREMOLO_FADE: f64 = 4.0;

/// Furthest the main out's pitch is moved, in semitones each way.
pub const MAIN_PITCH: f64 = 12.0;

/// Which of `n` states a 0-to-1 value picks.
pub fn state(v: f32, n: usize) -> usize {
    ((v.clamp(0.0, 1.0) * (n as f32 - 0.001)) as usize).min(n - 1)
}

/// A 0-to-1 value as -1 to 1, with 0.5 at zero.
pub fn bipolar(v: f32) -> f32 {
    (v.clamp(0.0, 1.0) - 0.5) * 2.0
}

/// How a modulator's SHIFT row reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub shape: Shape,
    pub tempo: bool,
    pub free: bool,
}

pub fn options(m: &Module<ModKind>) -> Options {
    let shape = match m.kind {
        ModKind::Tremolo => TREMOLO_SHAPES[state(m.shifted[0], TREMOLO_SHAPES.len())],
        _ => VALUE_SHAPES[state(m.shifted[0], VALUE_SHAPES.len())],
    };
    Options { shape, tempo: state(m.shifted[1], 2) == 1, free: state(m.shifted[2], 2) == 1 }
}

/// The targets a kind of modulator chooses from.
pub fn targets(kind: ModKind) -> &'static [Target] {
    match kind {
        ModKind::Value | ModKind::Tremolo | ModKind::Velocity => &Target::ALL,
        ModKind::Follower | ModKind::Randomiser | ModKind::MidiControllers => &Target::WITH_MAIN,
    }
}

fn target(kind: ModKind, v: f32) -> Target {
    let all = targets(kind);
    all[state(v, all.len())]
}

/// The destination of the modulators that move one value: the target and which of its values.
pub fn destination(m: &Module<ModKind>) -> (Target, usize) {
    let t = target(m.kind, m.params[2]);
    (t, state(m.params[3], t.values()))
}

/// What the randomiser moves: a target, and one of its values or all of them.
pub fn randomised(m: &Module<ModKind>) -> (Target, Option<usize>) {
    let t = target(m.kind, m.params[2]);
    (t, state(m.shifted[0], t.values() + 1).checked_sub(1))
}

/// Where MIDI controller `i` (0 to 3) goes.
pub fn route(m: &Module<ModKind>, i: usize) -> (Target, usize) {
    let t = target(m.kind, m.shifted[i]);
    (t, state(m.params[i], t.values()))
}

/// What a follower listens to.
pub fn follows(m: &Module<ModKind>) -> Follows {
    Follows::ALL[state(m.params[0], Follows::ALL.len())]
}

/// Whether `m` needs the sound input: a follower of it that is on.
pub fn follows_input(m: &Module<ModKind>) -> bool {
    m.on && m.kind == ModKind::Follower && follows(m) == Follows::Input
}

/// Whether `m` moves the envelope of sounding notes.
pub(crate) fn moves_env(m: &Module<ModKind>) -> bool {
    m.on && match m.kind {
        ModKind::Tremolo => false,
        ModKind::Value | ModKind::Velocity | ModKind::Follower => destination(m).0 == Target::Envelope,
        ModKind::Randomiser => randomised(m).0 == Target::Envelope,
        ModKind::MidiControllers => (0..4).any(|i| route(m, i).0 == Target::Envelope),
    }
}

/// The sound's values as the modulator leaves them for one block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Applied {
    pub params: Params,
    pub env: Env,
    pub effect: [f32; 4],
    /// Pitch offset in semitones.
    pub pitch: f64,
    /// Level at the block's end, 0 to 1.
    pub gain: f32,
    pub velocity_curve: f32,
    /// Levels of the left and right side after the effect, 0 to 1.
    pub out: [f32; 2],
}

/// The values a sound has before modulation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Base {
    pub params: Params,
    pub env: Env,
    pub effect: [f32; 4],
    /// The engine's first value is the level of a live input, never turned up by chance.
    pub live: bool,
}

/// The running state of a sound's modulator. The values are worked out every `MOD_BLOCK` frames
/// and at each note, whatever blocks the sound is rendered in.
#[derive(Clone, Debug)]
pub struct Modulation {
    rate: f32,
    lfo: Lfo,
    hz: f64,
    /// Frames played since the values were last worked out.
    played: usize,
    /// Seconds since the last note started.
    since: f64,
    velocity: f32,
    /// The keys down, one bit each.
    down: u128,
    /// The sound's envelope as the follower has it, over all the keys.
    env: Adsr,
    env_set: Env,
    follow: Follow,
    followed: Option<Follows>,
    main: MainOut,
    draws: Draws,
    drawn_with: f32,
    controllers: Controllers,
}

const TIME_LO: f32 = 0.002;
const TIME_HI: f32 = 60.0;

fn time_pos(t: f32) -> f32 {
    ((t.max(TIME_LO) / TIME_LO).ln() / (TIME_HI / TIME_LO).ln()).clamp(0.0, 1.0)
}

fn pos_time(p: f32) -> f32 {
    TIME_LO * (TIME_HI / TIME_LO).powf(p.clamp(0.0, 1.0))
}

fn nudge_env(env: Env, i: usize, by: f32) -> Env {
    let mut e = env;
    match i {
        0 => e.attack = pos_time(time_pos(e.attack) + by).max(Env::MIN_ATTACK),
        1 => e.decay = pos_time(time_pos(e.decay) + by),
        2 => e.sustain = (e.sustain + by).clamp(0.0, 1.0),
        _ => e.release = pos_time(time_pos(e.release) + by).max(Env::MIN_RELEASE),
    }
    e
}

impl Modulation {
    pub fn new(rate: f32) -> Modulation {
        let env_set = Env { attack: 0.005, decay: 0.3, sustain: 0.7, release: 0.3 };
        Modulation {
            rate,
            lfo: Lfo::default(),
            hz: 0.0,
            played: 0,
            since: 0.0,
            velocity: 0.0,
            down: 0,
            env: Adsr::new(env_set, rate),
            env_set,
            follow: Follow::new(rate),
            followed: None,
            main: MainOut::new(rate),
            draws: Draws::default(),
            drawn_with: 0.5,
            controllers: Controllers::default(),
        }
    }

    pub fn phase(&self) -> f64 {
        let mut l = self.lfo;
        l.advance(self.hz, self.played, self.rate);
        l.phase
    }

    /// Counts in the frames played since the last time.
    fn settle(&mut self) {
        let frames = std::mem::take(&mut self.played);
        if frames == 0 {
            return;
        }
        let seconds = frames as f64 / self.rate as f64;
        self.since += seconds;
        self.controllers.glide(seconds);
        let before = self.lfo.phase + self.hz * seconds;
        self.lfo.advance(self.hz, frames, self.rate);
        for _ in 0..before as usize {
            self.draws.draw(1.0, self.drawn_with);
        }
    }

    /// A note started: the oscillator and the random steps restart unless they run free.
    /// `legato` keeps the envelope going while another key is down.
    pub fn note_on(&mut self, m: &Module<ModKind>, note: u8, velocity: f32, legato: bool) {
        self.settle();
        self.velocity = velocity.clamp(0.0, 1.0);
        self.since = 0.0;
        if self.down == 0 || !legato {
            self.env.gate_on();
        }
        self.down |= 1 << note.min(127);
        if m.on && m.kind != ModKind::Velocity && !options(m).free {
            if m.kind == ModKind::Randomiser {
                self.draws.draw(self.lfo.phase as f32, self.drawn_with);
            }
            self.lfo.reset();
        }
    }

    pub fn note_off(&mut self, note: u8) {
        self.down &= !(1 << note.min(127));
        if self.down == 0 {
            self.env.gate_off();
        }
    }

    pub fn all_notes_off(&mut self) {
        self.down = 0;
        self.env.gate_off();
    }

    /// MIDI controller `i` (0 to 3) moved to `value` (0 to 127).
    pub fn controller(&mut self, i: usize, value: u8) {
        self.controllers.moved(i, value);
    }

    /// The main out as it was heard, in order.
    pub fn hear_main<'a>(&mut self, frames: impl Iterator<Item = &'a Frame>) {
        self.main.heard(frames.map(peak_of));
    }

    /// `frames` more were played while `input` came in.
    pub fn play(&mut self, m: &Module<ModKind>, frames: usize, input: &[Frame]) {
        self.played += frames;
        let source = (m.on && m.kind == ModKind::Follower).then(|| follows(m));
        if source != self.followed {
            self.follow.clear();
            self.followed = source;
        }
        for _ in 0..frames {
            self.env.step();
        }
        match source {
            Some(Follows::Input) => input[..frames].iter().for_each(|f| self.follow.push(peak_of(f))),
            Some(Follows::Sum) => {
                for _ in 0..frames {
                    self.follow.push(self.main.next());
                }
                return;
            }
            _ => {}
        }
        self.main.skip(frames);
    }

    /// The values for the next `MOD_BLOCK` frames, or until the next note if that is sooner.
    pub fn values(&mut self, m: &Module<ModKind>, base: &Base, tempo: f64) -> Applied {
        self.settle();
        if base.env != self.env_set {
            self.env_set = base.env;
            self.env.retune(base.env, self.rate);
        }
        let mut out = Applied {
            params: base.params,
            env: base.env,
            effect: base.effect,
            pitch: 0.0,
            gain: 1.0,
            velocity_curve: reel_dsp::VELOCITY_CURVE,
            out: [1.0; 2],
        };
        if !m.on {
            self.hz = 0.0;
            return out;
        }
        let o = options(m);
        self.hz = lfo_hz(m.params[0], o.tempo.then_some(tempo));
        let mut ahead = self.lfo;
        ahead.advance(self.hz, MOD_BLOCK, self.rate);
        match m.kind {
            ModKind::Value => {
                let by = bipolar(m.params[1]) * o.shape.at(ahead.phase);
                push(&mut out, destination(m), by, 0.0);
            }
            ModKind::Tremolo => {
                let since = self.since + MOD_BLOCK as f64 / self.rate as f64;
                let fade_time = m.params[3].clamp(0.0, 1.0) as f64 * TREMOLO_FADE;
                let fade = if fade_time > 0.0 { (since / fade_time).min(1.0) as f32 } else { 1.0 };
                let w = o.shape.at(ahead.phase) * fade;
                out.pitch = bipolar(m.params[1]) as f64 * TREMOLO_PITCH * w as f64;
                let depth = bipolar(m.params[2]);
                out.gain = (1.0 + 0.5 * depth * w - 0.5 * depth.abs()).clamp(0.0, 1.0);
            }
            ModKind::Velocity => {
                push(&mut out, destination(m), bipolar(m.params[0]) * self.velocity, 0.0);
                out.velocity_curve = m.params[1].clamp(0.0, 1.0);
            }
            ModKind::Follower => {
                let level = match follows(m) {
                    Follows::Envelope => self.env.level,
                    Follows::Input | Follows::Sum => push_of(self.follow.level),
                };
                let amount = bipolar(m.params[1]);
                push(&mut out, destination(m), amount * level, amount.max(0.0));
            }
            ModKind::Randomiser => {
                self.drawn_with = m.params[3];
                let amount = m.params[1].clamp(0.0, 1.0);
                let (t, which) = randomised(m);
                for i in (0..t.values()).filter(|i| which.is_none_or(|w| w == *i)) {
                    if base.live && (t, i) == (Target::Engine, 0) {
                        continue;
                    }
                    let (v, left) = self.draws.at(i, self.lfo.phase as f32, m.params[3]);
                    let rest = place(base, (t, i));
                    put(&mut out, (t, i), rest + amount * left * (v - rest));
                }
            }
            ModKind::MidiControllers => {
                for i in 0..4 {
                    let to = route(m, i);
                    let middle = matches!(to, (Target::Main, 1 | 2));
                    let rest = place(base, to);
                    let rest = if middle { uncentred(rest) } else { rest };
                    if let Some(x) = self.controllers.at(i, rest) {
                        put(&mut out, to, if middle { centred(x) } else { x });
                    }
                }
            }
        }
        out
    }
}

/// Adds `by` to a value. The main volume only goes down from where it is set, so it stands at
/// `by` less the `most` it can be.
fn push(out: &mut Applied, (target, i): (Target, usize), by: f32, most: f32) {
    match (target, i) {
        (Target::Engine, _) => out.params[i] = (out.params[i] + by).clamp(0.0, 1.0),
        (Target::Envelope, _) => out.env = nudge_env(out.env, i, by),
        (Target::Effect, _) => out.effect[i] = (out.effect[i] + by).clamp(0.0, 1.0),
        (Target::Main, 0) => put(out, (target, i), 1.0 + by - most),
        (Target::Main, _) => put(out, (target, i), 0.5 + 0.5 * by),
    }
}

/// Where a value stands before modulation, 0 to 1.
fn place(b: &Base, (target, i): (Target, usize)) -> f32 {
    match (target, i) {
        (Target::Engine, _) => b.params[i],
        (Target::Envelope, 0) => time_pos(b.env.attack),
        (Target::Envelope, 1) => time_pos(b.env.decay),
        (Target::Envelope, 2) => b.env.sustain,
        (Target::Envelope, _) => time_pos(b.env.release),
        (Target::Effect, _) => b.effect[i],
        (Target::Main, 0) => 1.0,
        (Target::Main, _) => 0.5,
    }
}

/// Sets a value to a place in its range, 0 to 1.
fn put(out: &mut Applied, (target, i): (Target, usize), to: f32) {
    let to = to.clamp(0.0, 1.0);
    match (target, i) {
        (Target::Engine, _) => out.params[i] = to,
        (Target::Envelope, 0) => out.env.attack = pos_time(to).max(Env::MIN_ATTACK),
        (Target::Envelope, 1) => out.env.decay = pos_time(to),
        (Target::Envelope, 2) => out.env.sustain = to,
        (Target::Envelope, _) => out.env.release = pos_time(to).max(Env::MIN_RELEASE),
        (Target::Effect, _) => out.effect[i] = to,
        (Target::Main, 0) => out.out = out.out.map(|x| x * to),
        (Target::Main, 1) => {
            let pan = bipolar(to);
            out.out[0] *= (1.0 - pan).min(1.0);
            out.out[1] *= (1.0 + pan).min(1.0);
        }
        (Target::Main, _) => out.pitch = bipolar(to) as f64 * MAIN_PITCH,
    }
}
