use super::lists::ListRow;
use super::midi_set::{self, Item};
use super::model::{Model, TouchVelocity};
use super::takeover::Takeover;
use super::types::Overlay;
use reel_audio::{DeviceEntry, OutputOptions};

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Heading,
    Output(Option<String>),
    Buffer,
    OutputState,
    Input(Option<String>),
    InputChannels,
    Midi(Option<String>),
    MidiChannel,
    MidiOut(Option<String>),
    KeyVelocity,
    TouchVelocity,
    Takeover,
    Item(Item),
    Bluetooth,
    Look,
    Ease(usize),
    Refresh,
    Close,
}

/// Seconds between looks at the MIDI inputs while one is chosen.
pub const MIDI_LOOK: f64 = 1.0;

/// Seconds before the same kept-out channel is said again.
const IGNORED_AGAIN: f64 = 5.0;

const MIDI_MISSING: &str = "the chosen MIDI input is not connected";

pub const BUFFERS: [Option<u32>; 7] = [None, Some(64), Some(128), Some(256), Some(512), Some(1024), Some(2048)];

pub fn open(m: &mut Model) {
    m.devices = m.host.list();
    m.help = false;
    let list = rows(m);
    let output = |r: &Row| matches!(r, Row::Output(_));
    let in_use = list.iter().position(|(r, l)| output(r) && l.mark && !l.dim);
    let sel = in_use.or_else(|| list.iter().position(|(r, _)| output(r))).unwrap_or(0);
    m.overlay = Some(Overlay::Settings { sel });
    m.list_touched = false;
    m.status = "Settings: tap a row, tap it again to choose it; Left and Right change values".into();
}

fn device_rows(
    out: &mut Vec<(Row, ListRow)>,
    list: &[reel_audio::DeviceEntry],
    chosen: Option<&str>,
    saved_label: Option<&str>,
    none: (&str, &str),
    make: fn(Option<String>) -> Row,
) {
    out.push((make(None), item(none.0, none.1, chosen.is_none())));
    for d in list {
        out.push((make(Some(d.id.clone())), item(&d.label, &d.detail, chosen == Some(d.id.as_str()))));
    }
    if let Some(id) = chosen
        && !list.iter().any(|d| d.id == id)
    {
        let label = format!("{} (not connected)", saved_label.unwrap_or(id));
        out.push((make(Some(id.to_string())), ListRow { dim: true, ..item(&label, "chosen, missing", true) }));
    }
}

fn item(label: &str, detail: &str, mark: bool) -> ListRow {
    ListRow { label: label.into(), detail: detail.into(), mark, choice: true, ..ListRow::default() }
}

fn action(label: &str, detail: &str) -> ListRow {
    ListRow { label: label.into(), detail: detail.into(), ..ListRow::default() }
}

fn value(label: &str, v: String) -> ListRow {
    ListRow { label: label.into(), detail: v, value: true, ..ListRow::default() }
}

/// The callback's timing as the owner reports it: the budget, the longest callback, how many
/// were late, stream errors and the priority.
pub fn timing_text(i: &reel_audio::OutputInfo, t: &reel_audio::Timing) -> String {
    let budget = i
        .buffer_frames
        .map_or(String::new(), |b| format!("{:.1} ms a buffer; ", b as f64 * 1e3 / i.sample_rate.max(1) as f64));
    if t.callbacks == 0 {
        return format!("{budget}nothing played yet");
    }
    format!(
        "{budget}longest callback {:.2} ms; {} late of {}; {} stream errors; priority {}",
        t.longest_ms,
        t.late,
        t.callbacks,
        t.stream_errors,
        t.priority.text()
    )
}

pub fn rows(m: &Model) -> Vec<(Row, ListRow)> {
    let s = &m.settings;
    let mut out = vec![(Row::Heading, ListRow::heading("Sound output"))];
    let output = s.get("output.device");
    device_rows(&mut out, &m.devices.outputs, output, s.get("output.label"), ("System default", ""), Row::Output);
    if m.audio.is_err() {
        for (_, r) in out.iter_mut().filter(|(row, r)| matches!(row, Row::Output(_)) && r.mark && !r.dim) {
            r.dim = true;
            r.detail = "chosen, not playing".into();
        }
    }
    out.push((Row::Buffer, value("Buffer size", buffer_text(buffer(m)))));
    out.push((Row::Item(Item::Channels), value(&Item::Channels.label(), super::outs::detail(m))));
    let state = match &m.audio {
        Ok(i) => {
            let granted = i.buffer_frames.map_or("device default".into(), |b| format!("{b} frames"));
            format!("{} at {} Hz, {granted}", i.device, i.sample_rate)
        }
        Err(e) => format!("not playing: {e}"),
    };
    out.push((Row::OutputState, ListRow { label: "Now".into(), detail: state, dim: true, ..ListRow::default() }));
    if let (Ok(i), Some(t)) = (&m.audio, m.host.timing()) {
        out.push((
            Row::OutputState,
            ListRow { label: "Timing".into(), detail: timing_text(i, &t), dim: true, ..ListRow::default() },
        ));
    }
    out.push((Row::Heading, ListRow::heading("MIDI keyboard")));
    let midi = s.get("midi.input").filter(|v| *v != "off");
    device_rows(&mut out, &m.devices.midi, midi, s.get("midi.label"), ("Off", "no MIDI input"), Row::Midi);
    out.push((Row::MidiChannel, value("MIDI channel", channel_text(midi_channel(m)))));
    out.push((Row::Heading, ListRow::heading("MIDI output (notes played and sequenced)")));
    let midi_out = s.get("midi.output").filter(|v| *v != "off");
    let none = ("Off", "notes stay here");
    device_rows(&mut out, &m.devices.midi_outputs, midi_out, s.get("midi.output_label"), none, Row::MidiOut);
    if let (Some(_), Some(Err(e))) = (midi_out, &m.midi_out) {
        out.push((
            Row::OutputState,
            ListRow { label: "MIDI output".into(), detail: e.clone(), dim: true, ..ListRow::default() },
        ));
    }
    if same_midi_port(m) {
        let warn = "same port as the MIDI keyboard: notes can come back in and play twice";
        out.push((Row::OutputState, ListRow { label: "Warning".into(), detail: warn.into(), ..ListRow::default() }));
    }
    let item = |i: Item| (Row::Item(i), value(&i.label(), i.text(m)));
    let (midi_items, playing_items) = Item::LISTED.split_at(5);
    out.extend(midi_items.iter().map(|i| item(*i)));
    out.push((
        Row::Bluetooth,
        ListRow {
            label: "Bluetooth MIDI".into(),
            detail: super::com::BLUETOOTH.into(),
            dim: true,
            ..ListRow::default()
        },
    ));
    out.push((Row::Heading, ListRow::heading("Playing")));
    out.push((Row::KeyVelocity, value("Computer key velocity", format!("{:.0}", m.key_velocity() * 100.0))));
    let tv = match m.touch_velocity() {
        TouchVelocity::Full => "full",
        TouchVelocity::Position => "higher is louder",
    };
    out.push((Row::TouchVelocity, value("Touch and click velocity", tv.into())));
    out.push((Row::Takeover, value("MIDI knobs meet a value by", m.takeover().name().into())));
    out.extend(playing_items.iter().map(|i| item(*i)));
    if super::types::Skin::choice() {
        out.push((Row::Look, value("Panel look", m.skin().label().into())));
    }
    out.push((Row::Heading, ListRow::heading("Added to the hardware's presses")));
    for (i, e) in super::ease::ALL.iter().enumerate() {
        let state = if super::ease::on(m, i) { "on" } else { "off" };
        out.push((Row::Ease(i), value(e.label, format!("{state}: {}", e.detail))));
    }
    out.push((Row::Heading, ListRow::heading("Sound input (to sample, or to play through an engine)")));
    let first = super::tablet::is(m).then(|| super::tablet::input(m)).flatten();
    let input =
        first.as_ref().map(|(id, _)| id.as_str()).or(s.get("input.device")).filter(|id| *id != super::tablet::NO_INPUT);
    device_rows(
        &mut out,
        &m.devices.inputs,
        input,
        s.get("input.label"),
        ("None", "SAMPLE can still record the output"),
        Row::Input,
    );
    out.push((Row::InputChannels, value("Input channels", channels(m))));
    for p in &m.devices.problems {
        out.push((
            Row::OutputState,
            ListRow { label: "Problem".into(), detail: p.clone(), dim: true, ..ListRow::default() },
        ));
    }
    out.push((Row::Heading, ListRow::heading("")));
    out.push((Row::Refresh, action("Look for devices again", "")));
    out.push((Row::Close, action("Close settings", "Close, MENU or Esc")));
    out
}

/// Whether the MIDI input and output chosen are one port: input and output ids differ, so the
/// names are compared.
pub fn same_midi_port(m: &Model) -> bool {
    let s = &m.settings;
    let on = |k: &str| s.get(k).is_some_and(|v| v != "off");
    let name = |k: &str| s.get(k).map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty());
    on("midi.input")
        && on("midi.output")
        && name("midi.label").is_some()
        && name("midi.label") == name("midi.output_label")
}

fn buffer(m: &Model) -> Option<u32> {
    m.settings.number("output.buffer").map(|v| v as u32).filter(|v| BUFFERS.contains(&Some(*v)))
}

fn buffer_text(b: Option<u32>) -> String {
    b.map_or("device default".into(), |b| format!("{b} frames"))
}

fn input_channels(m: &Model) -> u16 {
    let id = m.settings.get("input.device");
    m.devices.inputs.iter().find(|d| Some(d.id.as_str()) == id).map_or(2, |d| d.channels.max(1))
}

fn channels(m: &Model) -> String {
    let first = m.settings.number("input.first").unwrap_or(1.0) as u16;
    if input_channels(m) == 1 { "1".into() } else { format!("{}-{}", first, first + 1) }
}

/// Opens the output the settings name. A chosen device that is missing is reported, never
/// replaced by another.
pub fn apply_output(m: &mut Model) {
    let opts =
        OutputOptions { device: super::tablet::output(m), buffer_frames: buffer(m), channels: super::outs::asked(m) };
    super::mixdown::output_changing(m);
    m.audio = m.host.open_output(&opts);
    m.sent_slices = [None; reel_dsp::sampler::SLICES];
    m.sent_tones = [None; reel_dsp::sampler::SLICES];
    m.samples.clear();
    m.sent_sample = None;
    if m.audio.is_ok() {
        super::controllers::resend(m);
        midi_set::resend(m);
        m.send_sound();
        super::tape::attach(m);
    }
    super::sequencer::attach(m);
    super::sampling::reopen(m);
    super::intake::reopen(m);
    if m.audio.is_ok() && m.settings.get("midi.output").is_some_and(|v| v != "off") {
        apply_midi_out(m);
    }
}

/// Opens the MIDI input the settings name, if any.
/// The MIDI channel listened to, 0 to 15; none means every channel.
pub fn midi_channel(m: &Model) -> Option<u8> {
    m.settings.number("midi.channel").filter(|c| (1.0..=16.0).contains(c)).map(|c| c as u8 - 1)
}

fn channel_text(c: Option<u8>) -> String {
    c.map_or("every channel".into(), |c| (c + 1).to_string())
}

/// What the status says when a note arrives on a channel other than the one chosen.
pub fn ignored_text(m: &Model, channel: u8) -> String {
    let listening = channel_text(midi_channel(m));
    format!("MIDI on channel {} ignored: listening on {listening}. MENU, Settings, MIDI channel", channel + 1)
}

/// Says a note was kept out, once for a run of notes on the same channel.
pub fn tell_ignored(m: &mut Model, channel: u8) {
    if m.midi_told.is_some_and(|(c, t)| c == channel && (0.0..IGNORED_AGAIN).contains(&(m.now - t))) {
        return;
    }
    m.midi_told = Some((channel, m.now));
    m.status = ignored_text(m, channel);
}

/// A MIDI port's name without the address the system gave it this time ("24:0" on Linux), so
/// a keyboard is known again when it comes back at another address.
pub fn port_name(label: &str) -> &str {
    let label = label.trim();
    let label = match label.rfind(" [") {
        Some(i) if label.ends_with(']') => &label[..i],
        _ => label,
    };
    match label.rsplit_once(' ') {
        Some((name, addr)) if is_address(addr) => name.trim_end(),
        _ => label,
    }
}

fn is_address(s: &str) -> bool {
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    s.split_once(':').is_some_and(|(a, b)| digits(a) && digits(b))
}

/// The chosen MIDI input as listed now: the port at its id if it is the same keyboard, else the
/// same keyboard at another id. Another keyboard at its old id is never taken for it.
fn find_chosen<'a>(list: &'a [DeviceEntry], id: &str, label: Option<&str>) -> Option<&'a DeviceEntry> {
    let want = label.map(port_name);
    let same = |d: &&DeviceEntry| want.is_none_or(|w| port_name(&d.label) == w);
    list.iter().find(|d| d.id == id && same(d)).or_else(|| want.and_then(|_| list.iter().find(same)))
}

/// Follows the chosen MIDI keyboard being unplugged and plugged in again, every MIDI_LOOK
/// seconds: closed when it goes, opened again when it is back, at whatever address it gets.
pub fn follow_midi(m: &mut Model) {
    if m.midi_looked.is_some_and(|t| (0.0..MIDI_LOOK).contains(&(m.now - t))) {
        return;
    }
    m.midi_looked = Some(m.now);
    super::tablet::first_keyboard(m);
    follow_midi_out(m);
    let Some(id) = m.settings.get("midi.input").filter(|v| *v != "off").map(str::to_string) else { return };
    let Ok(list) = m.host.list_midi() else { return };
    let label = m.settings.get("midi.label").map(str::to_string);
    let name = label.as_deref().map_or(id.as_str(), port_name).to_string();
    let open = matches!(m.midi, Some(Ok(_)));
    match find_chosen(&list, &id, label.as_deref()).cloned() {
        None if open => {
            m.host.close_midi();
            m.midi = Some(Err(MIDI_MISSING.into()));
            m.status = format!("MIDI keyboard {name} unplugged; it plays again when it is back");
        }
        None => {}
        Some(d) if open && d.id == id => {}
        Some(d) => {
            if d.id != id {
                m.settings.set("midi.input", Some(&d.id));
                m.settings.set("midi.label", Some(&d.label));
                m.changed();
            }
            apply_midi(m);
            if let Some(Ok(name)) = &m.midi {
                m.status = format!("MIDI keyboard: {name}; play it");
            }
        }
    }
}

pub fn apply_midi(m: &mut Model) {
    midi_set::apply(m);
    m.midi = match m.settings.get("midi.input").filter(|v| *v != "off").map(str::to_string) {
        None => {
            m.host.close_midi();
            None
        }
        Some(id) => {
            let channel = midi_channel(m);
            Some(m.host.open_midi(&id, channel))
        }
    };
}

/// Sends notes on to the MIDI output the settings name, if any.
pub fn apply_midi_out(m: &mut Model) {
    midi_set::apply(m);
    m.midi_out = match m.settings.get("midi.output").filter(|v| *v != "off").map(str::to_string) {
        None => {
            m.host.close_midi_out();
            None
        }
        Some(id) => Some(m.host.open_midi_out(&id)),
    };
}

/// The MIDI keyboard by id and name, or none. True when a newly chosen one is heard on every
/// channel in place of the one set for the last.
pub(super) fn choose_midi(m: &mut Model, to: Option<(String, String)>) -> bool {
    let id = to.as_ref().map_or("off", |t| t.0.as_str());
    let reset = to.is_some() && m.settings.get("midi.input") != Some(id) && midi_channel(m).is_some();
    if reset {
        m.settings.set("midi.channel", Some("all"));
    }
    m.settings.set("midi.input", Some(id));
    m.settings.set("midi.auto", None);
    m.settings.set("midi.label", to.as_ref().map(|t| t.1.as_str()));
    apply_midi(m);
    reset
}

pub(super) fn choose_midi_out(m: &mut Model, to: Option<(String, String)>) {
    m.settings.set("midi.output", Some(to.as_ref().map_or("off", |t| t.0.as_str())));
    m.settings.set("midi.output_label", to.as_ref().map(|t| t.1.as_str()));
    apply_midi_out(m);
}

/// Follows the chosen MIDI output as `follow_midi` does the keyboard.
fn follow_midi_out(m: &mut Model) {
    let Some(id) = m.settings.get("midi.output").filter(|v| *v != "off").map(str::to_string) else { return };
    if m.audio.is_err() {
        return;
    }
    let Ok(list) = m.host.list_midi_outputs() else { return };
    let label = m.settings.get("midi.output_label").map(str::to_string);
    let name = label.as_deref().map_or(id.as_str(), port_name).to_string();
    let open = matches!(m.midi_out, Some(Ok(_)));
    match find_chosen(&list, &id, label.as_deref()).cloned() {
        None if open => {
            m.host.close_midi_out();
            m.midi_out = Some(Err("the chosen MIDI output is not connected".into()));
            m.status = format!("MIDI output {name} unplugged; it is played again when it is back");
        }
        Some(d) if !open || d.id != id => {
            choose_midi_out(m, Some((d.id, d.label)));
            m.changed();
            if let Some(Ok(name)) = &m.midi_out {
                m.status = format!("Notes played and sequenced go to {name} again");
            }
        }
        _ => {}
    }
}

pub fn activate(m: &mut Model, i: usize) {
    let Some((row, r)) = rows(m).get(i).cloned() else { return };
    match row {
        Row::Output(id) => {
            let was = super::outs::laid(m);
            m.settings.set("output.device", id.as_deref());
            m.settings.set("output.label", id.as_ref().map(|_| r.label.as_str()));
            apply_output(m);
            m.status = match &m.audio {
                Ok(info) => {
                    let what = super::outs::opened(m, was).unwrap_or("play a key to hear it".into());
                    format!("Sound output: {} at {} Hz; {what}", info.device, info.sample_rate)
                }
                Err(e) => format!("No sound: {e}"),
            };
        }
        Row::Midi(id) => {
            let reset = choose_midi(m, id.map(|id| (id, r.label.clone())));
            let every = if reset { "; listening on every channel" } else { "" };
            m.status = match &m.midi {
                None => "MIDI input off".into(),
                Some(Ok(name)) => format!("MIDI keyboard: {name}{every}; play it"),
                Some(Err(e)) => format!("MIDI: {e}"),
            };
        }
        Row::MidiOut(id) => {
            choose_midi_out(m, id.map(|id| (id, r.label.clone())));
            m.status = match &m.midi_out {
                None => "MIDI output off".into(),
                Some(Ok(name)) => format!("Notes played and sequenced go to {name} too"),
                Some(Err(e)) => format!("MIDI output: {e}"),
            };
        }
        Row::Input(id) => {
            let none = super::tablet::is(m).then_some(super::tablet::NO_INPUT);
            m.settings.set("input.device", id.as_deref().or(none));
            m.settings.set("input.label", id.as_ref().map(|_| r.label.as_str()));
            m.settings.set("input.first", Some("1"));
            m.status = match id {
                Some(_) => format!("Sound input: {}; SAMPLE records from it", r.label),
                None => "No sound input: SAMPLE can still record the output or load a file".into(),
            };
            super::sampling::input_changed(m);
            super::intake::input_changed(m);
        }
        Row::Refresh => {
            m.devices = m.host.list();
            m.status = "Device lists read again".into();
        }
        Row::Close => {
            m.overlay = None;
            m.status = "Settings closed".into();
        }
        Row::Buffer
        | Row::InputChannels
        | Row::MidiChannel
        | Row::KeyVelocity
        | Row::TouchVelocity
        | Row::Takeover
        | Row::Item(_)
        | Row::Look
        | Row::Ease(_) => change(m, i, 1),
        Row::Bluetooth => m.status = format!("Bluetooth MIDI: {}", super::com::BLUETOOTH),
        Row::Heading | Row::OutputState => m.status = "This row only shows what is in use".into(),
    }
    m.changed();
}

pub fn change(m: &mut Model, i: usize, d: i32) {
    let Some((row, _)) = rows(m).get(i).cloned() else { return };
    let step = |n: usize, at: usize| (at as i64 + d as i64).clamp(0, n as i64 - 1) as usize;
    match row {
        Row::Buffer => {
            let at = BUFFERS.iter().position(|b| *b == buffer(m)).unwrap_or(0);
            let next = BUFFERS[step(BUFFERS.len(), at)];
            m.settings.set("output.buffer", Some(&next.map_or("default".into(), |b| b.to_string())));
            apply_output(m);
            m.status = match &m.audio {
                Ok(info) => {
                    format!("Buffer {}; the device gave {}", buffer_text(next), buffer_text(info.buffer_frames))
                }
                Err(e) => format!("No sound: {e}"),
            };
        }
        Row::InputChannels => {
            let pairs = input_channels(m).div_ceil(2).max(1) as usize;
            let at = (m.settings.number("input.first").unwrap_or(1.0) as usize).saturating_sub(1) / 2;
            let first = 2 * step(pairs, at) + 1;
            m.settings.set("input.first", Some(&first.to_string()));
            m.status = format!("Input channels {}", channels(m));
            super::sampling::input_changed(m);
            super::intake::input_changed(m);
        }
        Row::MidiChannel => {
            let at = midi_channel(m).map_or(0, |c| c as i64 + 1);
            let next = (at + d as i64).rem_euclid(17);
            m.settings.set("midi.channel", Some(&if next == 0 { "all".to_string() } else { next.to_string() }));
            apply_midi(m);
            m.status = format!("MIDI channel: {}", channel_text(midi_channel(m)));
        }
        Row::KeyVelocity => {
            let v = ((m.key_velocity() * 10.0).round() as i32 + d).clamp(1, 10) * 10;
            m.settings.set("keys.velocity", Some(&v.to_string()));
            m.status = format!("Computer keys play at velocity {v}");
        }
        Row::TouchVelocity => {
            let next = if m.touch_velocity() == TouchVelocity::Full { "position" } else { "full" };
            m.settings.set("touch.velocity", Some(next));
            m.status = if next == "full" {
                "Every touch and click plays at full velocity".into()
            } else {
                "Higher on a key plays louder; the lowest point plays at 25".into()
            };
        }
        Row::Look => {
            let all = super::types::Skin::ALL;
            let at = all.iter().position(|k| *k == m.skin()).unwrap_or(0);
            let next = all[(at as i64 + d as i64).rem_euclid(all.len() as i64) as usize];
            m.settings.set("panel.skin", Some(next.id()));
            m.status = format!("Panel look: {}", next.label());
        }
        Row::Ease(k) => super::ease::toggle(m, k),
        Row::Item(i) => i.turn(m, d),
        Row::Takeover => {
            let at = Takeover::ALL.iter().position(|t| *t == m.takeover()).unwrap_or(0);
            let next = Takeover::ALL[(at as i64 + d as i64).rem_euclid(3) as usize];
            m.settings.set("takeover", Some(next.name()));
            m.status = format!("MIDI knobs: {}", next.name());
        }
        _ => m.status = "Left and Right change values; choose this row with a second tap or Enter".into(),
    }
    m.changed();
}
