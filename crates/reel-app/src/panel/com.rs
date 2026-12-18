//! The screen behind SHIFT and the output key: the system's settings on T1, this panel as a MIDI
//! controller on T2, and the MIDI devices on T3.

use super::midi_set::{self, Item, Kind};
use super::model::{Model, note_name};
use super::monitor::{Monitor, MonitorView};
use super::screens::Encoder;
use super::settings_page as page;
use super::types::{Control, Hue};
use reel_core::Command;
use reel_core::midi_out::MidiCmd;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    System,
    /// The keys and encoders send MIDI and play nothing here, for as long as this is on screen.
    Control,
    Devices,
}

/// What the blue encoder picks on the system screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Keyboard,
    Midi,
    Monitor,
    System,
}

impl Setting {
    pub const ALL: [Setting; 4] = [Setting::Keyboard, Setting::Midi, Setting::Monitor, Setting::System];

    fn name(self) -> &'static str {
        match self {
            Setting::Keyboard => "keyboard",
            Setting::Midi => "MIDI",
            Setting::Monitor => "monitor",
            Setting::System => "system",
        }
    }

    fn items(self) -> &'static [Item] {
        match self {
            Setting::Keyboard => &[Item::Touch, Item::KeyLevel, Item::Cents, Item::Semitones],
            Setting::Midi => &[
                Item::OutChannel,
                Item::InChannel,
                Item::Filter(Kind::Clock),
                Item::Filter(Kind::Notes),
                Item::Filter(Kind::Other),
                Item::Origin,
            ],
            Setting::Monitor | Setting::System => &[],
        }
    }
}

/// A value of the device picked in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Use,
    Filter(Kind),
    Stamps,
}

const FIELDS: [Field; 5] =
    [Field::Use, Field::Filter(Kind::Clock), Field::Filter(Kind::Notes), Field::Filter(Kind::Other), Field::Stamps];

impl Field {
    fn name(self) -> &'static str {
        match self {
            Field::Use => "use",
            Field::Filter(k) => k.name(),
            Field::Stamps => "timestamp",
        }
    }
}

/// Which page is shown and what is picked on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Com {
    /// The page on screen, if any.
    pub page: Option<Page>,
    pub setting: usize,
    item: usize,
    pub device: usize,
    field: usize,
    /// Where the four encoders stand as absolute controllers.
    values: [u8; 4],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub on: Com,
    pub monitor: Monitor,
    pub(super) told: midi_set::Told,
    looked: Option<f64>,
}

/// A MIDI device by name, with its ports.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub name: String,
    input: Option<(String, String)>,
    output: Option<(String, String)>,
    /// Chosen, and not connected now.
    pub missing: bool,
}

/// How Bluetooth devices get into the list.
pub const BLUETOOTH: &str = if cfg!(target_os = "macos") {
    "pair it in Audio MIDI Setup (Window, MIDI Studio, Bluetooth)"
} else if cfg!(target_os = "windows") {
    "pair it in Windows Settings, Bluetooth & devices"
} else {
    "pair it in the desktop's Bluetooth settings"
};

/// The same where there is room for a few words only.
const BLUETOOTH_SHORT: &str = if cfg!(target_os = "macos") {
    "Audio MIDI Setup"
} else if cfg!(target_os = "windows") {
    "Windows Settings"
} else {
    "system settings"
};

pub fn shown(m: &Model) -> Option<Page> {
    m.com.on.page.filter(|_| m.overlay.is_none())
}

/// Whether the keys and encoders are a MIDI controller now. Nothing else keeps them one.
pub fn controlling(m: &Model) -> bool {
    shown(m) == Some(Page::Control) && m.naming.is_none()
}

/// SHIFT and the output key: the screen, and from it one step back.
pub(super) fn press(m: &mut Model) {
    if shown(m).is_some() {
        back(m);
    } else {
        open(m, Page::Home);
    }
}

pub fn open(m: &mut Model, to: Page) {
    if m.sampling.is_some() {
        super::sampling::close(m);
    }
    super::sequencer::close_screens(m);
    m.intake.screen = false;
    m.mixer.path = false;
    m.overlay = None;
    m.help = false;
    m.com.on.page = Some(to);
    m.status = match to {
        Page::Home => "T1 system settings, T2 play other instruments over MIDI, T3 the MIDI devices".into(),
        Page::System => "Blue picks a setting; the others change it. T1 again goes back".into(),
        Page::Control => match &m.midi_out {
            Some(Ok(name)) => format!("The keys and encoders now play {name}, not the sounds here. T2 or BACK ends it"),
            Some(Err(why)) => format!("The keys play nothing here now: {why}. T2 or BACK ends it"),
            None => {
                "The keys play nothing here now, and no MIDI output is chosen: T3 has them. T2 or BACK ends it".into()
            }
        },
        Page::Devices => {
            m.devices = m.host.list();
            m.com.looked = Some(m.now);
            let n = devices(m).len();
            m.com.on.device = m.com.on.device.min(n.saturating_sub(1));
            if n == 0 {
                "No MIDI device is connected".into()
            } else {
                "Blue picks a device; green and orange set it up".into()
            }
        }
    };
    m.status = hued(&m.status);
}

/// The encoder colours as the look in use paints them.
fn hued(s: &str) -> String {
    s.replace("green", Hue::Green.name()).replace("violet", Hue::Violet.name())
}

/// One step back: from a page to the first, and from there off the screen. False when closed.
pub(super) fn back(m: &mut Model) -> bool {
    let Some(at) = shown(m) else { return false };
    if at == Page::Home {
        m.com.on.page = None;
        m.status = "Closed; the keys play the sound here".into();
    } else {
        open(m, Page::Home);
        if at == Page::Control {
            m.status = "No longer a controller: the keys play the sounds here again".into();
        }
    }
    true
}

pub(super) fn t_key(m: &mut Model, i: usize) -> bool {
    let Some(at) = shown(m) else { return false };
    let to = [Page::System, Page::Control, Page::Devices].get(i).copied();
    match to {
        Some(to) if to == at => {
            back(m);
        }
        Some(to) => open(m, to),
        None => m.status = "No file transfer here: the tapes and mixdowns are files on this computer already".into(),
    }
    true
}

/// The MIDI devices by name, each with the ports it has; chosen ones that are gone stay.
pub fn devices(m: &Model) -> Vec<Device> {
    let mut out: Vec<Device> = Vec::new();
    let name = |label: &str| page::port_name(label).to_string();
    for d in &m.devices.midi {
        let port = Some((d.id.clone(), d.label.clone()));
        out.push(Device { name: name(&d.label), input: port, output: None, missing: false });
    }
    for d in &m.devices.midi_outputs {
        let (name, port) = (name(&d.label), Some((d.id.clone(), d.label.clone())));
        match out.iter_mut().find(|o| o.name == name && o.output.is_none()) {
            Some(o) => o.output = port,
            None => out.push(Device { name, input: None, output: port, missing: false }),
        }
    }
    for (key, label, is_in) in [("midi.input", "midi.label", true), ("midi.output", "midi.output_label", false)] {
        let Some(id) = m.settings.get(key).filter(|v| *v != "off") else { continue };
        let label = m.settings.get(label).unwrap_or(id);
        let there = |d: &Device| if is_in { d.input.is_some() } else { d.output.is_some() };
        let name = name(label);
        if out.iter().any(|d| d.name == name && (there(d) || d.missing)) {
            continue;
        }
        out.push(Device { name, input: None, output: None, missing: true });
    }
    out
}

/// Which way the device is used now.
fn used(m: &Model, d: &Device) -> midi_set::Flow {
    let on = |key: &str, label: &str, port: &Option<(String, String)>| {
        m.settings.get(key).is_some_and(|v| v != "off")
            && m.settings.get(label).is_some_and(|l| page::port_name(l) == d.name)
            && port.as_ref().is_none_or(|p| m.settings.get(key) == Some(p.0.as_str()))
    };
    let ways = (on("midi.input", "midi.label", &d.input), on("midi.output", "midi.output_label", &d.output));
    match ways {
        (false, false) => midi_set::Flow::Off,
        (true, false) => midi_set::Flow::In,
        (false, true) => midi_set::Flow::Out,
        (true, true) => midi_set::Flow::Both,
    }
}

fn device(m: &Model) -> Option<Device> {
    let all = devices(m);
    let at = m.com.on.device.min(all.len().saturating_sub(1));
    all.into_iter().nth(at)
}

fn field_text(m: &Model, d: &Device, f: Field) -> String {
    match f {
        Field::Use if d.missing => format!("{}, missing", used(m, d).name()),
        Field::Use => used(m, d).name().into(),
        Field::Filter(k) => midi_set::device_filter(m, &d.name, k).name().into(),
        Field::Stamps => if midi_set::stamps(m, &d.name) { "on" } else { "off" }.into(),
    }
}

/// Uses the device for what it can do, in place of the one used before.
fn turn_use(m: &mut Model, d: &Device, steps: i32) {
    use midi_set::Flow;
    let now = used(m, d);
    let ways: Vec<Flow> = Flow::ALL
        .into_iter()
        .filter(|f| *f == now || !(f.lets_in() && d.input.is_none() || f.lets_out() && d.output.is_none()))
        .collect();
    let at = ways.iter().position(|f| *f == now).unwrap_or(0) as i32;
    let next = ways[(at + steps).clamp(0, ways.len() as i32 - 1) as usize];
    if next == now {
        let only = if d.missing { "It is not connected" } else { "It has no port for more than that" };
        m.status = if steps > 0 && next != Flow::Both { only.into() } else { format!("{}: {}", d.name, next.name()) };
        return;
    }
    if next.lets_in() != now.lets_in() {
        page::choose_midi(m, d.input.clone().filter(|_| next.lets_in()));
    }
    if next.lets_out() != now.lets_out() {
        page::choose_midi_out(m, d.output.clone().filter(|_| next.lets_out()));
    }
    let wrong = [&m.midi, &m.midi_out].into_iter().flatten().find_map(|r| r.as_ref().err());
    m.status = match (wrong, next) {
        (Some(why), n) if n != Flow::Off => format!("{}: {why}", d.name),
        (_, Flow::Off) => format!("{} is not used", d.name),
        (_, Flow::In) => format!("{} plays here; one device at a time does", d.name),
        (_, Flow::Out) => format!("What is played here goes to {}; one device at a time gets it", d.name),
        (_, Flow::Both) => format!("{} plays here and is played from here", d.name),
    };
}

fn turn_device(m: &mut Model, steps: i32) {
    let Some(d) = device(m) else { return };
    match FIELDS[m.com.on.field] {
        Field::Use => turn_use(m, &d, steps),
        Field::Filter(k) => {
            midi_set::turn_device_filter(m, &d.name, k, steps);
            m.status = format!("{}: {} {}", d.name, k.name(), midi_set::device_filter(m, &d.name, k).name());
        }
        Field::Stamps => {
            midi_set::set_stamps(m, &d.name, steps > 0);
            m.status = format!("The monitor says when {} sent: {}", d.name, if steps > 0 { "on" } else { "off" });
        }
    }
    m.changed();
}

fn relative(m: &Model) -> bool {
    m.settings.get("control.encoders") == Some("relative")
}

/// A turn as a controller. Relative turns are sent as the steps taken, those back counted down
/// from 128.
fn send_turn(m: &mut Model, i: usize, steps: i32) {
    let number = i as u8 + 1;
    let value = if relative(m) {
        (steps.clamp(-64, 63) & 0x7F) as u8
    } else {
        let was = m.com.on.values[i];
        let next = (was as i32 + steps).clamp(0, 127) as u8;
        if next == was {
            let end = if steps < 0 { "lowest" } else { "highest" };
            m.status = format!("Controller {number} is already at its {end} ({was})");
            return;
        }
        m.com.on.values[i] = next;
        next
    };
    m.send(Command::Midi(MidiCmd::Controller { number, value }));
    m.status = sent(m, &format!("controller {number} at {value}"), Kind::Other);
}

/// What became of something played as a controller.
fn sent(m: &Model, what: &str, kind: Kind) -> String {
    let to = m.settings.get("midi.output_label").map(page::port_name).unwrap_or_default();
    let out = |f: midi_set::Flow| f.lets_out();
    match &m.midi_out {
        None => format!("Nothing sent: no MIDI output is chosen. T3 has them. ({what})"),
        Some(Err(why)) => format!("Nothing sent: {why}"),
        Some(Ok(_)) if !out(midi_set::filter(m, kind)) || !out(midi_set::device_filter(m, to, kind)) => {
            format!(
                "Nothing sent: {} are kept in by a filter",
                if kind == Kind::Notes { "notes" } else { "controllers" }
            )
        }
        Some(Ok(_)) => format!("Sent {what} to {to} on channel {}; not heard here", midi_set::out_channel(m) + 1),
    }
}

/// The status of a key played as a controller.
pub(super) fn played(m: &Model, note: u8, velocity: f32) -> Option<String> {
    let v = (velocity * 127.0).round();
    controlling(m).then(|| sent(m, &format!("{} at {v:.0}", note_name(note as i32)), Kind::Notes))
}

fn pick(at: usize, steps: i32, n: usize) -> usize {
    (at as i64 + steps as i64).clamp(0, n as i64 - 1) as usize
}

fn no_encoder(m: &mut Model, i: usize) {
    m.status = match shown(m) {
        Some(Page::Home) => "T1, T2 and T3 open this screen's pages; the encoders do nothing on this one".into(),
        _ => format!("The {} encoder does nothing here", Hue::ALL[i.min(3)].name()),
    };
}

/// A turn of an encoder. False when the screen is not shown.
pub(super) fn turn(m: &mut Model, i: usize, steps: i32) -> bool {
    let Some(at) = shown(m) else { return false };
    let shift = m.shift();
    m.mark_shift_used();
    if at != Page::Control {
        m.shift_latched = false;
    }
    let setting = Setting::ALL[m.com.on.setting];
    match (at, i) {
        (Page::System, 0) => {
            m.com.on.setting = pick(m.com.on.setting, steps, Setting::ALL.len());
            m.com.on.item = 0;
            m.status = format!("System settings: {}", Setting::ALL[m.com.on.setting].name());
        }
        (Page::System, 3) if setting == Setting::Monitor => {
            m.com.monitor.set_hold(steps > 0);
            m.status = if steps > 0 { "The list is held still" } else { "The list runs" }.into();
        }
        (Page::System, 1 | 3) if setting == Setting::System => {
            m.status = "Press an encoder, or Enter, for the list of all settings".into();
        }
        (Page::System, 1) if !setting.items().is_empty() => {
            m.com.on.item = pick(m.com.on.item, steps, setting.items().len());
            let item = setting.items()[m.com.on.item];
            m.status = format!("{}: {}", item.name(), item.help());
        }
        (Page::System, 3) => setting.items()[m.com.on.item].turn(m, steps),
        (Page::Devices, 0) => {
            let n = devices(m).len();
            m.com.on.device = pick(m.com.on.device, steps, n.max(1));
            m.status = device(m).map_or("No MIDI device is connected".into(), |d| d.name);
        }
        (Page::Devices, 1) => {
            m.com.on.field = pick(m.com.on.field, steps, FIELDS.len());
            m.status = field_help(FIELDS[m.com.on.field]).into();
        }
        (Page::Devices, 3) => turn_device(m, steps),
        (Page::Control, i) if !shift => send_turn(m, i.min(3), steps),
        (Page::Control, 0) => Item::OutChannel.turn(m, steps),
        (Page::Control, 1) => {
            m.settings.set("control.encoders", (steps < 0).then_some("relative"));
            m.status = if steps < 0 {
                "The encoders send how far they turn"
            } else {
                "The encoders send where they stand, 0 to 127"
            }
            .into();
            m.changed();
        }
        (Page::Control, 2) => m.octave_by(steps.signum()),
        _ => no_encoder(m, i),
    }
    true
}

/// A tap on an encoder. False when the screen is not shown.
pub(super) fn tap(m: &mut Model, i: usize) -> bool {
    let Some(at) = shown(m) else { return false };
    match at {
        Page::System if Setting::ALL[m.com.on.setting] == Setting::System => page::open(m),
        Page::System if Setting::ALL[m.com.on.setting] == Setting::Monitor && i == 3 => {
            let on = !m.com.monitor.hold;
            m.com.monitor.set_hold(on);
            m.status = if on { "The list is held still" } else { "The list runs" }.into();
        }
        Page::Control => m.status = "Turn it: a controller is sent. SHIFT and a turn set it up".into(),
        _ => m.status = "Turn it; a press does nothing here".into(),
    }
    true
}

fn field_help(f: Field) -> &'static str {
    match f {
        Field::Use => "use: in plays the sounds here, out gets what is played here; one device each way",
        Field::Filter(Kind::Clock) => "clock: which way clock, start and stop go with this device",
        Field::Filter(Kind::Notes) => "notes: which way notes go with this device",
        Field::Filter(Kind::Other) => "other: which way controllers and the rest go with this device",
        Field::Stamps => "timestamp: the monitor says when each message arrived, in seconds",
    }
}

pub(super) fn tick(m: &mut Model) {
    let arrived = m.host.take_heard();
    m.com.monitor.add(arrived);
    let due = m.com.looked.is_none_or(|t| !(0.0..page::MIDI_LOOK).contains(&(m.now - t)));
    if shown(m) == Some(Page::Devices) && due {
        m.com.looked = Some(m.now);
        if let Ok(v) = m.host.list_midi() {
            m.devices.midi = v;
        }
        if let Ok(v) = m.host.list_midi_outputs() {
            m.devices.midi_outputs = v;
        }
    }
}

pub(super) fn encoders(m: &Model, shift: bool) -> Option<[Encoder; 4]> {
    let at = shown(m)?;
    let e = |i: usize, name: &str, value: String, position: f32, help: &str| Encoder {
        hue: Hue::ALL[i],
        name: name.into(),
        value,
        position,
        other: None,
        dead: false,
        help: help.into(),
    };
    let none = |i: usize| Encoder { dead: true, ..e(i, "", "-".into(), 0.0, "does nothing on this screen") };
    let part = |at: usize, n: usize| at as f32 / (n.max(2) - 1) as f32;
    let c = &m.com.on;
    let setting = Setting::ALL[c.setting];
    Some(match at {
        Page::Home => [none(0), none(1), none(2), none(3)],
        Page::System => {
            let first =
                e(0, "setting", setting.name().into(), part(c.setting, Setting::ALL.len()), "picks what to set up");
            match (setting, setting.items().get(c.item)) {
                (Setting::Monitor, _) => {
                    let hold = m.com.monitor.hold;
                    let text = if hold { "on" } else { "off" };
                    let held = e(3, "hold", text.into(), f32::from(u8::from(hold)), "holds the list still to read it");
                    [first, none(1), none(2), held]
                }
                (_, Some(item)) => [
                    first,
                    e(
                        1,
                        "value of",
                        item.name().into(),
                        part(c.item, setting.items().len()),
                        "picks the value to change",
                    ),
                    none(2),
                    e(3, item.name(), item.text(m), item.position(m), item.help()),
                ],
                _ => {
                    let open = e(3, "press:", "all settings".into(), 0.0, "a press opens the list of all settings");
                    [first, none(1), none(2), open]
                }
            }
        }
        Page::Control if shift => {
            let (ch, rel) = (midi_set::out_channel(m), relative(m));
            let kind = if rel { "relative" } else { "absolute" };
            [
                e(0, "channel", (ch + 1).to_string(), ch as f32 / 15.0, "the MIDI channel sent on, 1 to 16"),
                e(
                    1,
                    "encoders",
                    kind.into(),
                    f32::from(u8::from(!rel)),
                    "absolute sends where each stands; relative how far it turns",
                ),
                e(
                    2,
                    "octave",
                    format!("{:+}", m.octave),
                    (m.octave + 4) as f32 / 8.0,
                    "the keyboard's octave; << and >> move it too",
                ),
                none(3),
            ]
        }
        Page::Control => std::array::from_fn(|i| {
            let v = c.values[i];
            let (text, at) = if relative(m) { ("turn".into(), 0.5) } else { (v.to_string(), v as f32 / 127.0) };
            e(i, &format!("CC {}", i + 1), text, at, "sent as a MIDI controller; SHIFT: set up")
        }),
        Page::Devices => match device(m) {
            None => [none(0), none(1), none(2), none(3)],
            Some(d) => {
                let (n, f) = (devices(m).len(), FIELDS[c.field]);
                [
                    e(
                        0,
                        "device",
                        format!("{} of {n}", c.device.min(n - 1) + 1),
                        part(c.device, n),
                        "picks a MIDI device",
                    ),
                    e(1, "value of", f.name().into(), part(c.field, FIELDS.len()), "picks the value to change"),
                    none(2),
                    e(3, f.name(), field_text(m, &d, f), 0.5, field_help(f)),
                ]
            }
        },
    })
}

pub(super) fn title(m: &Model) -> Option<String> {
    Some(
        match shown(m)? {
            Page::Home => "COM",
            Page::System => "System",
            Page::Control => "Controller",
            Page::Devices => "MIDI devices",
        }
        .into(),
    )
}

pub const PAGES: [&str; 4] = ["system", "controller", "devices", "no files"];

/// Which T keys work, and whose page is shown.
pub(super) fn lights(m: &Model) -> Vec<(Control, super::view::Light)> {
    use super::view::Light;
    let Some(at) = shown(m) else { return Vec::new() };
    let pages = [Page::System, Page::Control, Page::Devices];
    let mut v: Vec<_> = pages
        .iter()
        .enumerate()
        .map(|(i, p)| (Control::T(i), if *p == at { Light::Lit } else { Light::Off }))
        .collect();
    v.push((Control::T(3), Light::Dim));
    v
}

pub(super) fn coach(m: &Model) -> Option<String> {
    let line = match shown(m)? {
        Page::Home => "T1 system settings, T2 MIDI controller, T3 MIDI devices; BACK closes",
        Page::System => match Setting::ALL[m.com.on.setting] {
            Setting::System => "Press any encoder for the list of all settings; T1 goes back",
            Setting::Monitor => "Play the MIDI keyboard to see what it sends; orange holds the list; T1 goes back",
            _ => "Blue picks a setting, green a value of it, orange changes it; T1 goes back",
        },
        Page::Control if m.shift() => "SHIFT on: blue sets the channel, green absolute or relative, violet the octave",
        Page::Control => "The keys play other instruments, not the sounds here; T2 or BACK ends it, SHIFT sets it up",
        Page::Devices if devices(m).is_empty() => {
            "Plug a MIDI device in, or pair it over Bluetooth; it is listed at once"
        }
        Page::Devices => "Blue picks a device, green a value of it, orange changes it; T3 goes back",
    };
    Some(hued(line))
}

/// What help says of the controls that do something else on this screen.
pub(super) fn explain(m: &Model, c: Control) -> Option<(String, String)> {
    let at = shown(m)?;
    let job = match c {
        Control::T(0) => "the system's settings: the keyboard, MIDI, the MIDI monitor and the rest; again goes back",
        Control::T(1) => "makes the keys and encoders a MIDI controller for other instruments; again ends it",
        Control::T(2) => "the MIDI devices: which play here, which are played from here; again goes back",
        Control::T(_) => "nothing here: there is no file transfer, the files are on this computer",
        Control::Back => "goes one step back",
        Control::OctaveDown if at == Page::Control => "the keyboard an octave down",
        Control::OctaveUp if at == Page::Control => "the keyboard an octave up",
        _ => return None,
    };
    Some((c.label(), job.into()))
}

/// What is drawn.
#[derive(Clone, Debug, PartialEq)]
pub enum ComView {
    /// What each T key opens, and the devices used each way.
    Home {
        input: String,
        output: String,
    },
    Table(Table),
    Monitor {
        names: Vec<String>,
        at: usize,
        monitor: MonitorView,
    },
    Control {
        channel: u8,
        relative: bool,
        octave: i32,
        to: Result<String, String>,
    },
}

/// A list at the left, the values of what is picked in it at the right, and a line below.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// Names, and whether each is in use or missing.
    pub names: Vec<(String, Mark)>,
    pub at: usize,
    pub rows: Vec<(String, String)>,
    pub row: Option<usize>,
    /// In full, and in few words.
    pub foot: [String; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    #[default]
    None,
    Used,
    Missing,
}

fn port_text(r: &Option<Result<String, String>>, saved: Option<&str>) -> String {
    match r {
        None => "off".into(),
        Some(Ok(name)) => page::port_name(name).into(),
        Some(Err(_)) => format!("missing: {}", saved.map(page::port_name).unwrap_or("the device")),
    }
}

pub(super) fn view(m: &Model) -> Option<ComView> {
    let c = &m.com.on;
    Some(match shown(m)? {
        Page::Home => ComView::Home {
            input: port_text(&m.midi, m.settings.get("midi.label")),
            output: port_text(&m.midi_out, m.settings.get("midi.output_label")),
        },
        Page::Control => ComView::Control {
            channel: midi_set::out_channel(m) + 1,
            relative: relative(m),
            octave: m.octave,
            to: match &m.midi_out {
                None => Err("no output chosen: T3".into()),
                Some(Err(_)) => Err(port_text(&m.midi_out, m.settings.get("midi.output_label"))),
                Some(Ok(name)) => Ok(page::port_name(name).into()),
            },
        },
        Page::System => {
            let setting = Setting::ALL[c.setting];
            let names = Setting::ALL.map(|s| s.name().to_string()).to_vec();
            if setting == Setting::Monitor {
                return Some(ComView::Monitor { names, at: c.setting, monitor: super::monitor::view(m) });
            }
            let mut rows: Vec<(String, String)> =
                setting.items().iter().map(|i| (i.name().into(), i.text(m))).collect();
            let mut foot = [String::new(), String::new()];
            if setting == Setting::System {
                let out = m.audio.as_ref().map_or("none".into(), |a| a.device.clone());
                let input = m.settings.get("input.label").unwrap_or("none").to_string();
                rows = vec![("sound out".into(), out), ("sound in".into(), input)];
                foot = ["press an encoder for the list of all settings", "press: all settings"].map(String::from);
            }
            let names = names.into_iter().map(|n| (n, Mark::None)).collect();
            let row = (!setting.items().is_empty()).then_some(c.item);
            ComView::Table(Table { names, at: c.setting, rows, row, foot })
        }
        Page::Devices => {
            let all = devices(m);
            let names = all.iter().map(|d| {
                let mark = match used(m, d) {
                    _ if d.missing => Mark::Missing,
                    midi_set::Flow::Off => Mark::None,
                    _ => Mark::Used,
                };
                (d.name.clone(), mark)
            });
            let names: Vec<_> = names.collect();
            let rows = device(m)
                .map(|d| FIELDS.iter().map(|f| (f.name().to_string(), field_text(m, &d, *f))).collect())
                .unwrap_or_default();
            ComView::Table(Table {
                names,
                at: c.device.min(all.len().saturating_sub(1)),
                rows,
                row: (!all.is_empty()).then_some(c.field),
                foot: [format!("Bluetooth: {BLUETOOTH}"), format!("Bluetooth: {BLUETOOTH_SHORT}")],
            })
        }
    })
}
