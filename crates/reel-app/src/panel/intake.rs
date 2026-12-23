//! The sound input as the input engines and the follower use it: choosing it, turning it on and off, how it is
//! heard, the tuner, and what to say when nothing comes in. The input opens only when it is
//! confirmed on its screen, and closes when the sound played no longer uses it.

use super::lists;
use super::model::Model;
use super::screens::Encoder;
use super::types::{Control, Hue};
use reel_core::Command;
use reel_core::intake::Hearing;
use reel_core::modulation::follows_input;
use reel_dsp::tuner::{self, Pitch};
use reel_dsp::{Frame, Kind};

/// Seconds an open input may send nothing before the panel says so.
const NOTHING: f64 = 2.0;
/// Seconds between looks at the pitch, and how long the last one found stays.
const LOOK: f64 = 0.1;
const STAYS: f64 = 0.7;
/// The gain runs this many dB each way.
const GAIN_DB: f32 = 18.0;
const TUNER_NAMES: [&str; 4] = ["note", "cents", "frequency", "level"];

pub struct Intake {
    /// The screen that chooses the input is open.
    pub screen: bool,
    /// The engines hear the input.
    pub on: bool,
    /// The input that is on, or was last.
    pub name: String,
    /// Why nothing comes in, if nothing does.
    pub trouble: Option<String>,
    pub gain: f32,
    pub mono: bool,
    /// The input processor is heard without a key held.
    pub always: bool,
    picked: usize,
    pub level: f32,
    rate: u32,
    opened_at: f64,
    came: bool,
    /// Frames in a row that were exactly zero.
    zeros: usize,
    scratch: Vec<Frame>,
    recent: Vec<f32>,
    looked: f64,
    found: f64,
    pub pitch: Option<Pitch>,
}

impl Default for Intake {
    fn default() -> Self {
        Intake {
            screen: false,
            on: false,
            name: String::new(),
            trouble: None,
            gain: 0.5,
            mono: true,
            always: false,
            picked: 0,
            level: 0.0,
            rate: 48_000,
            opened_at: 0.0,
            came: false,
            zeros: 0,
            scratch: Vec::new(),
            recent: Vec::new(),
            looked: 0.0,
            found: 0.0,
            pitch: None,
        }
    }
}

/// What the window draws of the input.
#[derive(Clone, Debug, PartialEq)]
pub struct InputView {
    pub on: bool,
    pub name: String,
    pub trouble: Option<String>,
    /// The loudest lately, with the gain, 0 to 1.
    pub level: f32,
    pub mono: bool,
    /// Heard without a key held.
    pub always: bool,
    /// How many dB the compressor is taking off.
    pub reduction: f32,
    /// The input's level in each of the vocoder's bands.
    pub bands: Vec<f32>,
    /// The inputs to choose from and which one is picked, while the screen is open.
    pub choices: Option<(Vec<String>, usize)>,
    /// The tuner's screen, with the pitch when there is one.
    pub tuner: Option<Option<Pitch>>,
}

/// Whether the sound's engine works on the input.
fn plays(m: &Model) -> bool {
    m.sound().engine.takes_input()
}

/// Whether the sound's modulator follows the input, which does not make it heard.
fn follows(m: &Model) -> bool {
    follows_input(&m.sound().modulator)
}

/// Whether anything in the sound uses the input.
pub(super) fn uses(m: &Model) -> bool {
    plays(m) || follows(m)
}

/// The screen of a follower of the input is shown.
fn following(m: &Model) -> bool {
    m.mode.has_sounds() && m.page() == 3 && follows(m)
}

/// Whether the second page is the tuner, not the envelope.
pub(super) fn has_tuner(m: &Model) -> bool {
    m.mode.has_sounds() && m.sound().engine == Kind::InputProcessor
}

fn tuner_shown(m: &Model) -> bool {
    has_tuner(m) && m.page() == 1 && !m.intake.screen
}

/// What T1 to T4 open for the sound shown.
pub(super) fn pages(m: &Model) -> [&'static str; 4] {
    let mut p = m.mode.pages();
    if has_tuner(m) {
        p[1] = "tuner";
    } else if m.mode.has_sounds() && m.sound().engine == Kind::Drums {
        p[1] = "hit shaper";
    }
    p
}

/// What the status says when T2 opens its page.
pub(super) fn second_page(m: &Model) -> String {
    if !has_tuner(m) {
        "Envelope: attack, decay, sustain, release".into()
    } else if m.intake.on {
        format!("Tuner: play one note into {}", m.intake.name)
    } else {
        "Tuner: the sound input is off; SAMPLE chooses it and turns it on".into()
    }
}

/// The inputs to choose from: id and name, the chosen one first when it is missing.
fn choices(m: &Model) -> Vec<(String, String)> {
    let mut all: Vec<_> = m.devices.inputs.iter().map(|d| (d.id.clone(), d.label.clone())).collect();
    if let Some(id) = m.settings.get("input.device")
        && !super::tablet::is(m)
        && !all.iter().any(|c| c.0 == id)
    {
        let label = m.settings.get("input.label").unwrap_or("the chosen input");
        all.insert(0, (id.to_string(), format!("{label} (not connected)")));
    }
    all
}

/// SAMPLE pressed on a sound that works on the input: opens the input's screen, confirms the
/// choice on it, or turns the input off. A sound that only follows the input samples as any
/// other does, except with SHIFT or on its modulator's screen. False when this does nothing.
pub(super) fn press(m: &mut Model, shift: bool) -> bool {
    let here = plays(m) || follows(m) && (shift || m.intake.screen || following(m));
    if !here || m.sampling.is_some() {
        return false;
    }
    if m.intake.screen {
        confirm(m);
    } else if m.intake.on && !shift {
        close(m);
        m.status = format!("{} is off: SAMPLE chooses an input again", m.intake.name);
    } else {
        open_screen(m);
    }
    true
}

pub(super) fn open_screen(m: &mut Model) {
    if !uses(m) {
        m.status =
            "This sound takes no sound input: choose the vocoder, the input processor or a follower first".into();
        return;
    }
    if !m.mode.has_sounds() {
        m.mode = m.sound_mode;
    }
    super::sequencer::close_screens(m);
    m.overlay = None;
    m.help = false;
    m.shift_latched = false;
    m.devices = m.host.list();
    m.intake.screen = true;
    let all = choices(m);
    let chosen = super::tablet::input(m).map(|(id, _)| id);
    m.intake.picked = all.iter().position(|c| Some(&c.0) == chosen.as_ref()).unwrap_or(0);
    m.status = match all.get(m.intake.picked) {
        None => "No sound input was found: plug one in, then press SAMPLE to look again".into(),
        Some(_) if m.intake.on => format!("{} stays on until another input is confirmed", m.intake.name),
        Some((_, name)) => format!("Sound input: {name}; nothing listens until SAMPLE is pressed again"),
    };
}

/// The choice on the screen becomes the input, and opens.
fn confirm(m: &mut Model) {
    let Some((id, name)) = choices(m).get(m.intake.picked).cloned() else {
        open_screen(m);
        return;
    };
    if m.settings.get("input.device") != Some(id.as_str()) {
        m.settings.set("input.device", Some(&id));
        m.settings.set("input.label", Some(&name));
        m.settings.set("input.first", Some("1"));
        m.changed();
    }
    m.intake.screen = false;
    start(m);
    m.status = match (&m.intake.trouble, m.sound().engine, tuner_shown(m)) {
        (Some(why), _, _) => why.clone(),
        (None, _, true) => format!("Listening to {name}: play one note"),
        (None, _, _) if m.intake.always => format!("Listening to {name}: it is heard all the time"),
        (None, _, _) if !plays(m) => format!("Listening to {name}: it moves the follower and is not heard"),
        (None, Kind::Vocoder, _) => format!("Listening to {name}: hold a key and speak"),
        (None, _, _) => format!("Listening to {name}: hold a key to hear it"),
    };
}

/// Opens the input the settings name and lets the engines hear it.
fn start(m: &mut Model) {
    let Some((id, name)) = super::tablet::input(m) else { return };
    let first = m.settings.number("input.first").unwrap_or(1.0) as u16;
    let tablet = super::tablet::is(m);
    let said = |why: String| if tablet { why } else { format!("{}: {why}; no other input is used", short(&name)) };
    let opened = m.host.open_input(&id, first).map_err(said);
    super::tablet::input_tried(m);
    let now = m.now;
    let i = &mut m.intake;
    (i.on, i.came, i.zeros, i.level, i.opened_at) = (opened.is_ok(), false, 0, 0.0, now);
    (i.trouble, i.pitch) = (None, None);
    i.recent.clear();
    match opened {
        Ok(rate) => i.rate = rate,
        Err(why) => i.trouble = Some(why),
    }
    i.name = name;
    if m.intake.on {
        m.host.play_input(true);
        send_hearing(m);
    }
}

/// Turns the input off.
fn close(m: &mut Model) {
    if std::mem::take(&mut m.intake.on) {
        m.host.close_input();
    }
    m.intake.level = 0.0;
    m.intake.pitch = None;
    m.intake.trouble = None;
}

fn send_hearing(m: &mut Model) {
    let i = &m.intake;
    let gain = reel_dsp::fx::db((i.gain - 0.5) * 2.0 * GAIN_DB);
    let hearing = Hearing { gain, mono: i.mono, always: i.always };
    m.send(Command::Hearing(hearing));
}

/// The sound played changed: an input it does not use closes.
pub(super) fn settle(m: &mut Model) {
    if !uses(m) || m.sampling.is_some() {
        m.intake.screen = false;
        close(m);
    }
}

/// The output was opened again: the input is heard through it, though only with a key held, as
/// it may now be a loudspeaker.
pub(super) fn reopen(m: &mut Model) {
    m.intake.always = false;
    if m.intake.on {
        m.host.close_input();
        start(m);
    }
}

/// The person answered whether the app may record.
pub(super) fn answered(m: &mut Model) {
    if uses(m) && m.sampling.is_none() && m.intake.trouble.is_some() {
        start(m);
        if m.intake.on {
            m.status = format!("Listening to {}", m.intake.name);
        }
    }
}

/// The settings changed the sound input.
pub(super) fn input_changed(m: &mut Model) {
    if m.intake.on {
        close(m);
        start(m);
    }
}

/// A key that goes elsewhere closes the input's screen without changing the input.
pub(super) fn leave(m: &mut Model, c: Control) {
    let elsewhere = matches!(c, Control::Mode(_) | Control::T(_) | Control::Sound(_) | Control::Tempo | Control::Seq);
    if elsewhere && m.overlay.is_none() {
        m.intake.screen = false;
    }
}

/// BACK closes the input's screen. True when it did.
pub(super) fn back(m: &mut Model) -> bool {
    let was = std::mem::take(&mut m.intake.screen);
    if was {
        let state = if m.intake.on { "stays on" } else { "is still off" };
        m.status = format!("Closed; the input {state}");
    }
    was
}

/// Reads what came in: its level, its pitch for the tuner, and whether anything does.
pub(super) fn pump(m: &mut Model) {
    settle(m);
    if !m.intake.on {
        return;
    }
    let mut got = std::mem::take(&mut m.intake.scratch);
    got.clear();
    m.host.read_input(&mut got);
    let stopped = m.host.input_trouble().is_some_and(|t| t.contains("stopped"));
    let (now, tuning) = (m.now, tuner_shown(m));
    let i = &mut m.intake;
    let gain = reel_dsp::fx::db((i.gain - 0.5) * 2.0 * GAIN_DB);
    let mut peak = 0.0f32;
    for f in &got {
        let level = f[0].abs().max(f[1].abs());
        i.zeros = if level == 0.0 { i.zeros + 1 } else { 0 };
        peak = peak.max(level);
        i.recent.push(0.5 * (f[0] + f[1]));
    }
    i.came |= !got.is_empty();
    i.scratch = got;
    i.level = (peak * gain).min(1.0).max(i.level * 0.8);
    let window = tuner::window(i.rate as f64);
    let extra = i.recent.len().saturating_sub(window);
    i.recent.drain(..extra);
    let name = short(&i.name);
    i.trouble = if !i.came && now - i.opened_at >= NOTHING {
        Some(format!("{name} sends nothing yet: if asked, allow this app to use the microphone"))
    } else if i.zeros >= i.rate as usize {
        Some(format!("{name} sends only silence: allow this app in the system's privacy settings"))
    } else {
        None
    };
    if !tuning {
        i.pitch = None;
    } else if now - i.looked >= LOOK || now < i.looked {
        i.looked = now;
        match tuner::pitch(&i.recent, i.rate as f64) {
            Some(p) => (i.pitch, i.found) = (Some(p), now),
            None if now - i.found > STAYS => i.pitch = None,
            None => {}
        }
    }
    if stopped {
        close(m);
        let why = format!("{} stopped: check that it is plugged in, then press SAMPLE", short(&m.intake.name));
        m.status = why.clone();
        m.intake.trouble = Some(why);
    }
}

fn cut(s: &str, most: usize) -> String {
    if s.chars().count() <= most {
        return s.into();
    }
    format!("{}...", s.chars().take(most - 3).collect::<String>().trim_end())
}

/// An input's name short enough for a sentence about it.
fn short(name: &str) -> String {
    cut(name, 24)
}

fn readout(i: usize, name: &str, value: String, position: f32, help: &str) -> Encoder {
    Encoder { hue: Hue::ALL[i], name: name.into(), value, position, other: None, dead: false, help: help.into() }
}

/// The four encoders of the input's screen, or the tuner's four readings.
pub(super) fn encoders(m: &Model) -> Option<[Encoder; 4]> {
    let i = &m.intake;
    if i.screen {
        let all = choices(m);
        let source = all.get(i.picked).map_or("none found".into(), |c| cut(&c.1, 14));
        let at = i.picked as f32 / (all.len().max(2) - 1) as f32;
        let can = m.sound().engine == Kind::InputProcessor;
        let (heard, on) = match (plays(m), can && i.always) {
            (false, _) => ("never", 0.0),
            (true, true) => ("always", 1.0),
            (true, false) => ("with a key", 0.0),
        };
        return Some([
            Encoder { dead: all.is_empty(), ..readout(0, "source", source, at, "which sound input is listened to") },
            readout(
                1,
                "channels",
                if i.mono { "mono" } else { "stereo" }.into(),
                if i.mono { 0.0 } else { 1.0 },
                "mono puts what comes in on both sides; stereo keeps left and right apart",
            ),
            Encoder {
                dead: !can,
                ..readout(
                    2,
                    "heard",
                    heard.into(),
                    on,
                    "only while a key is held, or always: that howls when speakers are near the microphone",
                )
            },
            readout(
                3,
                "gain",
                format!("{:+.0} dB", (i.gain - 0.5) * 2.0 * GAIN_DB),
                i.gain,
                "how much it is made louder",
            ),
        ]);
    }
    if !tuner_shown(m) {
        return None;
    }
    let p = i.pitch;
    let values = [
        p.map_or("-".into(), |p| super::model::note_name(p.note)),
        p.map_or("-".into(), |p| format!("{:+.1}", p.cents)),
        p.map_or("-".into(), |p| format!("{:.1} Hz", p.hz)),
        if i.on { format!("{:.0} dB", 20.0 * i.level.max(1e-4).log10()) } else { "off".into() },
    ];
    let helps = [
        "the nearest key to what is played",
        "how far above or below it, in hundredths of a semitone",
        "the pitch as it is",
        "how loud the input is",
    ];
    Some(std::array::from_fn(|k| Encoder {
        dead: true,
        ..readout(k, TUNER_NAMES[k], values[k].clone(), 0.0, helps[k])
    }))
}

/// The tuner's readings as the encoders' places, which turn nothing.
pub(super) fn tuner_row() -> [super::screens::Slot; 4] {
    TUNER_NAMES.map(|name| super::screens::Slot::Dead { name, why: "the tuner only shows it; T1 goes back" })
}

/// A turn on the input's screen. False when it is not open.
pub(super) fn turn(m: &mut Model, i: usize, steps: i32) -> bool {
    if !m.intake.screen {
        return false;
    }
    match i {
        0 => {
            let all = choices(m);
            if all.is_empty() {
                m.status = "No sound input was found: plug one in, then press SAMPLE to look again".into();
                return true;
            }
            let at = m.intake.picked as i64 + steps.signum() as i64;
            m.intake.picked = at.clamp(0, all.len() as i64 - 1) as usize;
            m.status = format!("{}: press SAMPLE to use it", all[m.intake.picked].1);
        }
        1 => {
            m.intake.mono = steps < 0;
            m.status = if m.intake.mono {
                "Mono: what comes in is on both sides".into()
            } else {
                "Stereo: left and right stay apart; an instrument in one socket is on one side only".into()
            };
        }
        2 if !plays(m) => m.status = "The input only moves the follower: it is never heard".into(),
        2 if m.sound().engine == Kind::Vocoder => {
            m.status = "The vocoder is heard only while keys are held: they are its voice".into();
        }
        2 => {
            m.intake.always = steps > 0;
            m.status = if m.intake.always {
                "Heard always: use headphones; loudspeakers near the microphone howl".into()
            } else {
                "Heard only while a key is held".into()
            };
        }
        _ => {
            m.intake.gain = (m.intake.gain + steps as f32 / (2.0 * GAIN_DB)).clamp(0.0, 1.0);
            m.status = format!("Input gain {:+.0} dB", (m.intake.gain - 0.5) * 2.0 * GAIN_DB);
        }
    }
    if i > 0 && m.intake.on {
        send_hearing(m);
    }
    true
}

pub(super) fn title(m: &Model) -> Option<String> {
    m.intake.screen.then(|| "Sound input".into())
}

pub(super) fn coach(m: &Model) -> Option<String> {
    let i = &m.intake;
    if i.screen {
        return Some(if choices(m).is_empty() {
            "No sound input was found: plug one in, then press SAMPLE to look again".into()
        } else if i.on {
            "Turn blue for another input and press SAMPLE to use it; BACK or Esc closes".into()
        } else {
            "Turn the blue encoder to pick an input, then press SAMPLE to turn it on".into()
        });
    }
    let on_its_page = plays(m) && m.mode.has_sounds() && (m.page() == 0 || m.page() == 1 && has_tuner(m));
    if !on_its_page && !following(m) {
        return None;
    }
    if let Some(why) = &i.trouble {
        return Some(why.clone());
    }
    if !i.on {
        let what = match m.page() {
            3 => return Some("The follower needs the sound input, which is off: press SAMPLE to choose one".into()),
            1 => "The tuner",
            _ => "This engine",
        };
        return Some(format!("{what} works on a sound input, which is off: press SAMPLE to choose one"));
    }
    if tuner_shown(m) {
        return Some(match i.pitch {
            None => format!("Play one note into {}; T1 goes back to the engine", short(&i.name)),
            Some(p) if p.cents.abs() < 2.0 => format!("{} is in tune", super::model::note_name(p.note)),
            Some(p) => {
                let (side, way) = if p.cents < 0.0 { ("flat", "up") } else { ("sharp", "down") };
                format!("{} is {:.0} cents {side}: tune {way}", super::model::note_name(p.note), p.cents.abs())
            }
        });
    }
    let silent = i.level < 0.001;
    match m.sound().engine {
        _ if silent => Some(format!("Listening to {}: nothing comes in yet. Play or speak into it", short(&i.name))),
        _ if following(m) => None,
        Kind::Vocoder if m.held_notes().is_empty() => Some(format!("Hold a key and speak into {}", short(&i.name))),
        Kind::InputProcessor if !i.always && m.held_notes().is_empty() => {
            Some(format!("Hold a key to hear {}; T2 is the tuner; SAMPLE turns the input off", short(&i.name)))
        }
        _ => None,
    }
}

/// What a recording that stayed silent may have missed.
pub(super) fn silent_reason(m: &Model) -> Option<String> {
    let n = m.bank().selected() + 1;
    (plays(m) && !m.intake.on)
        .then(|| format!("sound {n} works on a sound input, which is off; SAMPLE chooses one and turns it on"))
}

pub(super) fn view(m: &Model) -> Option<InputView> {
    if !uses(m) || !m.mode.has_sounds() {
        return None;
    }
    let i = &m.intake;
    let shared = m.host.intake();
    let n = reel_dsp::vocoder::band_count(m.sound().params[2]);
    let choices = i.screen.then(|| (choices(m).into_iter().map(|c| c.1).collect(), i.picked));
    Some(InputView {
        on: i.on,
        name: i.name.clone(),
        trouble: i.trouble.clone(),
        level: i.level,
        mono: i.mono,
        always: i.always,
        reduction: shared.as_ref().filter(|_| i.on).map_or(0.0, |s| s.reduction()),
        bands: shared.filter(|_| i.on).map_or(vec![0.0; n], |s| s.bands(n)),
        choices,
        tuner: tuner_shown(m).then_some(i.pitch),
    })
}

/// SAMPLE is the next press: what is shown needs the input and it is not on.
pub(super) fn wants_key(m: &Model) -> bool {
    let shown = plays(m) && m.mode.has_sounds() && m.page() < 2 || following(m);
    shown && !m.intake.on && lists::selected(m).is_none()
}
