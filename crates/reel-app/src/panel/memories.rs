//! The two memories on keys 7 and 8 of tape and mixer mode. Turning an encoder while one is held
//! stores the value in it; holding it brings its values back over the settings, and letting go
//! leaves the settings exactly as they were, because they never changed. Both held meet halfway.

use super::mixer;
use super::model::Model;
use super::record::{Banner, Tone, flash};
use super::tape::{TAP, percent, send};
use super::view::Light;
use crate::settings::Settings;
use reel_core::mixer::Mix;
use reel_core::{Command, EffectKind};
use reel_dsp::mix::MAX_LEVEL;
use reel_tape::{MAX_SPEED, MIN_SPEED, TRACKS, TapeCmd};

pub const COUNT: usize = 2;
/// The key of memory 1; memory 2 is on the next.
pub const FIRST_KEY: usize = 6;

/// A setting a memory can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Level(usize),
    Pan(usize),
    Band(usize),
    EqAmount,
    /// A value of the master effect, kept for that effect alone.
    Effect(EffectKind, usize),
    Left,
    Right,
    Drive,
    Release,
    Speed,
    RecordLevel,
}

/// The settings a memory lies over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settled {
    pub mix: Mix,
    pub speed: f64,
    pub level: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    pub values: Vec<(What, f64)>,
    pressed: Option<f64>,
    latched: bool,
}

impl Memory {
    pub fn held(&self) -> bool {
        self.pressed.is_some() || self.latched
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memories {
    pub kept: [Memory; COUNT],
    /// A turn is being stored: the settings stand at the memory's values for a moment and
    /// nothing is sent or saved.
    storing: bool,
}

impl What {
    fn all(kind: EffectKind) -> Vec<What> {
        let mut v: Vec<What> = (0..TRACKS).flat_map(|t| [What::Level(t), What::Pan(t)]).collect();
        v.extend([What::Band(0), What::Band(1), What::Band(2), What::EqAmount]);
        v.extend((0..4).map(|i| What::Effect(kind, i)));
        v.extend([What::Left, What::Right, What::Drive, What::Release, What::Speed, What::RecordLevel]);
        v
    }

    fn get(self, s: &Settled) -> f64 {
        match self {
            What::Level(t) => s.mix.tracks[t].level as f64,
            What::Pan(t) => s.mix.tracks[t].pan as f64,
            What::Band(b) => s.mix.eq.values[b] as f64,
            What::EqAmount => s.mix.eq.amount as f64,
            What::Effect(_, i) => s.mix.fx.params[i] as f64,
            What::Left => s.mix.out.left as f64,
            What::Right => s.mix.out.right as f64,
            What::Drive => s.mix.out.drive as f64,
            What::Release => s.mix.out.release as f64,
            What::Speed => s.speed,
            What::RecordLevel => s.level as f64,
        }
    }

    fn put(self, s: &mut Settled, v: f64) {
        let x = v as f32;
        match self {
            What::Level(t) => s.mix.tracks[t].level = x,
            What::Pan(t) => s.mix.tracks[t].pan = x,
            What::Band(b) => s.mix.eq.values[b] = x,
            What::EqAmount => s.mix.eq.amount = x,
            What::Effect(kind, i) if kind == s.mix.fx.kind => s.mix.fx.params[i] = x,
            What::Effect(..) => {}
            What::Left => s.mix.out.left = x,
            What::Right => s.mix.out.right = x,
            What::Drive => s.mix.out.drive = x,
            What::Release => s.mix.out.release = x,
            What::Speed => s.speed = v,
            What::RecordLevel => s.level = x,
        }
    }

    fn range(self) -> (f64, f64) {
        match self {
            What::Level(_) | What::Left | What::Right => (0.0, MAX_LEVEL as f64),
            What::Pan(_) => (-1.0, 1.0),
            What::Speed => (MIN_SPEED, MAX_SPEED),
            _ => (0.0, 1.0),
        }
    }

    /// Halfway between two values; between two speeds, the pitch halfway.
    fn halfway(self, a: f64, b: f64) -> f64 {
        if a == b {
            a
        } else if self == What::Speed {
            (a * b).sqrt()
        } else {
            0.5 * (a + b)
        }
    }

    /// Identifier in the settings file; never changes.
    fn id(self) -> String {
        match self {
            What::Level(t) => format!("track{}.level", t + 1),
            What::Pan(t) => format!("track{}.pan", t + 1),
            What::Band(b) => format!("eq.{}", ["low", "mid", "high"][b]),
            What::EqAmount => "eq.amount".into(),
            What::Effect(kind, i) => format!("effect.{}.{}", kind.id(), i + 1),
            What::Left => "out.left".into(),
            What::Right => "out.right".into(),
            What::Drive => "out.drive".into(),
            What::Release => "out.release".into(),
            What::Speed => "tape.speed".into(),
            What::RecordLevel => "tape.level".into(),
        }
    }

    fn from_id(id: &str) -> Option<What> {
        EffectKind::ALL.iter().flat_map(|k| What::all(*k)).find(|w| w.id() == id)
    }

    fn words(self, v: f64) -> String {
        let whole = |v: f64| format!("{v:.0}");
        let share = |v: f64| format!("{:.0} %", v * 100.0);
        match self {
            What::Level(t) => format!("T{} level {}", t + 1, whole(v)),
            What::Pan(t) => format!("T{} pan {}", t + 1, mixer::pan_text(v as f32)),
            What::Band(b) => format!("EQ {} {:+.1} dB", ["low", "mid", "high"][b], mixer::band_db(v as f32)),
            What::EqAmount => format!("EQ {}", share(v)),
            What::Effect(kind, i) => {
                let mut s = reel_core::Sounds::default().synth.slot(0).sound.clone();
                s.effect = reel_core::Module::off(kind);
                s.effect.params[i] = v as f32;
                let p = super::params::Param::Effect(i);
                format!("{} {}", p.name(&s), p.text(&s))
            }
            What::Left => format!("left {}", whole(v)),
            What::Right => format!("right {}", whole(v)),
            What::Drive => format!("drive {}", share(v)),
            What::Release => format!("release {}", share(v)),
            What::Speed => format!("speed {}", percent(v)),
            What::RecordLevel => format!("record level {}", share(v)),
        }
    }
}

impl Memories {
    fn held(&self) -> Vec<&Memory> {
        self.kept.iter().filter(|k| k.held()).collect()
    }

    fn over(&self, base: Settled) -> Settled {
        let held = self.held();
        let mut out = base;
        for (what, _) in held.iter().flat_map(|k| &k.values) {
            let alone = |k: &Memory| k.values.iter().find(|(w, _)| w == what).map_or(what.get(&base), |(_, v)| *v);
            let v = match held[..] {
                [a, b] => what.halfway(alone(a), alone(b)),
                _ => alone(held[0]),
            };
            what.put(&mut out, v);
        }
        out
    }

    /// Lets go of both, keeping what they hold.
    pub fn let_go(&mut self) {
        for k in &mut self.kept {
            (k.pressed, k.latched) = (None, false);
        }
    }

    pub fn from_settings(s: &Settings) -> Memories {
        let mut m = Memories::default();
        for (i, k) in m.kept.iter_mut().enumerate() {
            let text = s.get(&format!("memory.{}", i + 1)).unwrap_or_default();
            for (id, v) in text.split_whitespace().filter_map(|t| t.split_once(':')) {
                if let (Some(what), Ok(v)) = (What::from_id(id), v.parse::<f64>())
                    && v.is_finite()
                    && !k.values.iter().any(|(w, _)| *w == what)
                {
                    let (lo, hi) = what.range();
                    k.values.push((what, v.clamp(lo, hi)));
                }
            }
        }
        m
    }

    fn store(&self, s: &mut Settings) {
        for (i, k) in self.kept.iter().enumerate() {
            let text: Vec<String> = k.values.iter().map(|(w, v)| format!("{}:{v}", w.id())).collect();
            s.set(&format!("memory.{}", i + 1), (!text.is_empty()).then(|| text.join(" ")).as_deref());
        }
    }
}

fn base(m: &Model) -> Settled {
    Settled { mix: m.mixer.mix, speed: m.tape.speed, level: m.tape.level }
}

/// What is heard and shown now: the settings, with any memory held over them.
pub fn now(m: &Model) -> Settled {
    if m.memories.storing { base(m) } else { m.memories.over(base(m)) }
}

pub fn storing(m: &Model) -> bool {
    m.memories.storing
}

/// Tells the callback the mix, the tape's speed and the record level heard now.
pub fn send_all(m: &mut Model) {
    if m.memories.storing {
        return;
    }
    let s = now(m);
    m.send(Command::Mix(s.mix));
    send(m, TapeCmd::Speed(s.speed));
    send(m, TapeCmd::Level(s.level));
}

/// Runs `turn`, a turn of an encoder. With a memory held, what it changes goes into the memory
/// and the settings stay.
pub(super) fn turned(m: &mut Model, turn: impl FnOnce(&mut Model)) {
    let held: Vec<usize> = (0..COUNT).filter(|i| m.memories.kept[*i].held()).collect();
    let [i] = held[..] else {
        if held.len() > 1 {
            m.status = "Both memories are held: let go of one to store a value in the other".into();
        } else {
            turn(m);
        }
        return;
    };
    let was = base(m);
    let from = now(m);
    (m.mixer.mix, m.tape.speed, m.tape.level) = (from.mix, from.speed, from.level);
    m.memories.storing = true;
    turn(m);
    m.memories.storing = false;
    let to = base(m);
    (m.mixer.mix, m.tape.speed, m.tape.level) = (was.mix, was.speed, was.level);
    m.mixer.mix.out.link = to.mix.out.link;
    let mut stored = false;
    for what in What::all(to.mix.fx.kind) {
        let v = what.get(&to);
        if v == what.get(&from) {
            continue;
        }
        stored = true;
        let values = &mut m.memories.kept[i].values;
        values.retain(|(w, _)| *w != what);
        values.push((what, v));
    }
    if stored {
        m.status = format!("{}; kept in memory {}, not in the settings", m.status, i + 1);
        m.memories.store(&mut m.settings);
        m.changed();
    }
    if stored || to.mix.out.link != was.mix.out.link {
        mixer::stored(m);
        send_all(m);
    }
}

/// Key 7 or 8 went down.
pub(super) fn press(m: &mut Model, i: usize, shift: bool) {
    let n = i + 1;
    if shift {
        let was = std::mem::take(&mut m.memories.kept[i].values);
        m.status = match was.len() {
            0 => format!("Memory {n} is empty already"),
            _ => format!("Memory {n} cleared; it held {}", listed(&was)),
        };
        flash(m, format!("MEMORY {n} CLEARED"));
        m.memories.store(&mut m.settings);
        m.changed();
        send_all(m);
        return;
    }
    if m.memories.kept[i].held() {
        end(m, i);
        return;
    }
    m.memories.kept[i].pressed = Some(m.now);
    send_all(m);
    m.status = match m.memories.held().len() {
        2 => "Both memories held: halfway between the two".into(),
        _ if m.memories.kept[i].values.is_empty() => {
            format!("Memory {n} is empty: turn an encoder while it is held to store its value")
        }
        _ => format!("Memory {n}: {}", contents(m, i)),
    };
}

/// Key 7 or 8 was let go: a tap keeps the memory on.
pub(super) fn release(m: &mut Model, i: usize) {
    let Some(at) = m.memories.kept[i].pressed else { return };
    if m.now - at < TAP {
        m.memories.kept[i].pressed = None;
        m.memories.kept[i].latched = true;
        m.status = format!("{}; it stays on: tap key {} again to let go", m.status, FIRST_KEY + i + 1);
        return;
    }
    end(m, i);
}

fn end(m: &mut Model, i: usize) {
    let k = &mut m.memories.kept[i];
    (k.pressed, k.latched) = (None, false);
    send_all(m);
    m.tape.flash = None;
    m.status = format!("Memory {} let go: the settings are as they were", i + 1);
}

/// The keys are lost to the window: memories held by a finger end, tapped ones stay.
pub(super) fn release_all(m: &mut Model) {
    for i in 0..COUNT {
        if m.memories.kept[i].pressed.is_some() {
            end(m, i);
        }
    }
}

/// The values turned last, newest first, and how many more there are; the encoders show the rest
/// on their own screens.
fn listed(values: &[(What, f64)]) -> String {
    const SHOWN: usize = 3;
    let words: Vec<String> = values.iter().rev().take(SHOWN).map(|(w, v)| w.words(*v)).collect();
    match values.len() - words.len() {
        0 => words.join(", "),
        n => format!("{} and {n} more", words.join(", ")),
    }
}

/// What memory `i` holds, in words.
pub fn contents(m: &Model, i: usize) -> String {
    match &m.memories.kept[i].values[..] {
        [] => "empty".into(),
        v => listed(v),
    }
}

/// The line over the display while a memory is held.
pub(super) fn banner(m: &Model) -> Option<Banner> {
    let title = match (m.memories.kept[0].held(), m.memories.kept[1].held()) {
        (false, false) => return None,
        (true, true) => {
            let s = m.memories.over(base(m));
            let mut seen: Vec<(What, f64)> = Vec::new();
            for (w, _) in m.memories.kept.iter().flat_map(|k| &k.values) {
                if !seen.iter().any(|(x, _)| x == w) {
                    seen.push((*w, w.get(&s)));
                }
            }
            format!("MEMORY 1+2: {}", if seen.is_empty() { "empty".into() } else { listed(&seen) })
        }
        (one, _) => {
            let i = !one as usize;
            match &m.memories.kept[i].values[..] {
                [] => format!("MEMORY {}: turn an encoder to store it", i + 1),
                v => format!("MEMORY {}: {}", i + 1, listed(v)),
            }
        }
    };
    Some(Banner { sub: m.status.clone(), title, tone: Tone::Info, big: false, slim: true })
}

pub(super) fn coach(m: &Model) -> Option<String> {
    let on: Vec<usize> = (0..COUNT).filter(|i| m.memories.kept[*i].held()).collect();
    if !matches!(m.mode, super::types::Mode::Tape | super::types::Mode::Mixer) || on.is_empty() {
        return None;
    }
    let latched = on.iter().any(|i| m.memories.kept[*i].latched);
    let off = if latched { "tap its key again" } else { "let go" };
    Some(match on[..] {
        [i] => format!("Memory {} is on: turn encoders here or in the mixer to store in it; {off} to end it", i + 1),
        _ => format!("Both memories are on, halfway between the two; {off} to end one"),
    })
}

pub(super) fn light(m: &Model, i: usize) -> Light {
    let k = &m.memories.kept[i];
    match (k.latched, k.pressed.is_some(), k.values.is_empty()) {
        (true, ..) => Light::Armed,
        (_, true, _) => Light::Lit,
        (.., true) => Light::Dim,
        _ => Light::Off,
    }
}
