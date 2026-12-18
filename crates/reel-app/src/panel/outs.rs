//! How many channels go out and what each pair carries: the main out alone, the four tracks
//! each on a pair of its own, or both. Kept for the one output it was chosen on.

use super::com::Mark;
use super::model::Model;
use super::types::Hue;
use reel_audio::OutputInfo;
use reel_core::outs::{Layout, Outs};
use reel_tape::TRACKS;
use reel_tape::live::STOPPED;

const CHANNELS: &str = "output.channels";
const FOR: &str = "output.channels_on";

/// What was chosen for the output in the settings. Another output starts with the main out, and
/// so does the system's default, which can change to an output with fewer channels.
pub fn chosen(m: &Model) -> Layout {
    let on = m.settings.get("output.device");
    if on.is_none() || m.settings.get(FOR) != on {
        return Layout::Main;
    }
    let n = m.settings.number(CHANNELS).unwrap_or(0.0) as usize;
    Layout::ALL.into_iter().find(|l| l.channels() == n).unwrap_or_default()
}

/// What goes out: what was chosen, or the main out where the output has too few channels.
pub fn laid(m: &Model) -> Layout {
    let fits = |l: &Layout| m.audio.as_ref().is_ok_and(|o| l.fits(o.channels as usize));
    Some(chosen(m)).filter(fits).unwrap_or_default()
}

/// What the instrument is to be told; nothing new while the main out goes out alone.
pub(super) fn wanted(m: &Model) -> Outs {
    match laid(m) {
        Layout::Main => Outs::default(),
        layout => Outs { layout, track: super::tape::track(m) },
    }
}

/// The channels to ask the output for as it opens.
pub(super) fn asked(m: &Model) -> Option<u16> {
    Some(chosen(m)).filter(|l| *l != Layout::Main).map(|l| l.channels() as u16)
}

/// Whether the output has to be opened again to carry `to`.
fn reopens(o: &OutputInfo, to: Layout) -> bool {
    let need = to.channels() as u16;
    if to == Layout::Main { o.widened } else { o.channels < need && o.widest >= need }
}

pub(super) fn turn(m: &mut Model, d: i32) {
    let all = Layout::ALL;
    let now = chosen(m);
    let at = all.iter().position(|l| *l == now).unwrap_or(0) as i32;
    let mut next = all[(at + d).clamp(0, 2) as usize];
    let no_eight = m.tempo.click() && next == Layout::Tracks;
    if no_eight {
        next = if d > 0 { Layout::MainAndTracks } else { Layout::Main };
    }
    if next == now {
        m.status = said(m);
        return;
    }
    let Ok(output) = &m.audio else {
        m.status = "No sound output is open: choose one first".into();
        return;
    };
    let Some(device) = m.settings.get("output.device").map(str::to_string) else {
        m.status = "Choose the output by name in Settings first: the system's default can change to one with 2".into();
        return;
    };
    let again = reopens(output, next);
    if again && (m.tape.live.state != STOPPED || m.mixdown.recording) {
        m.status = "Stop the tape first: the output has to open again for this".into();
        return;
    }
    let on = next != Layout::Main;
    m.settings.set(CHANNELS, on.then(|| next.channels().to_string()).as_deref());
    m.settings.set(FOR, on.then_some(device.as_str()));
    if again {
        super::settings_page::apply_output(m);
    }
    m.status = match &m.audio {
        Err(why) => format!("No sound: {why}"),
        Ok(_) if no_eight => format!("Not 8 with click sync on, which needs the main out. {}", said(m)),
        Ok(_) => said(m),
    };
    m.changed();
}

fn pair(first: usize) -> String {
    format!("{}-{}", first + 1, first + 2)
}

fn device(m: &Model) -> (String, usize) {
    m.audio.as_ref().map_or(("none".into(), 0), |o| (o.device.clone(), o.channels as usize))
}

/// What goes where, in a sentence.
fn said(m: &Model) -> String {
    let (name, has) = device(m);
    match (chosen(m), laid(m)) {
        (Layout::Main, _) => "2 channels: the main out, the same on every pair the output has".into(),
        (want, Layout::Main) => {
            let n = want.channels();
            format!("{name} has {}, not {n}, so it plays the main out in stereo", counted(has))
        }
        (_, Layout::Tracks) => "Track 1 on 1-2, 2 on 3-4, 3 on 5-6, 4 on 7-8, from before the mixer".into(),
        (_, Layout::MainAndTracks) => {
            "Main on 1-2, tracks from before the mixer: 1 on 3-4, 2 on 5-6, 3 on 7-8, 4 on 9-10".into()
        }
    }
}

fn counted(n: usize) -> String {
    if n == 1 { "1 channel".into() } else { format!("{n} channels") }
}

/// What to add when an output has been opened: where the tracks are, or that they no longer are
/// where `was` had them.
pub fn opened(m: &Model, was: Layout) -> Option<String> {
    if m.audio.is_err() {
        return None;
    }
    match chosen(m) {
        Layout::Main if was != Layout::Main => Some("2 channels here: the tracks no longer go out apart".into()),
        Layout::Main => None,
        _ => Some(said(m)),
    }
}

/// The number chosen, on the encoder.
pub(super) fn text(m: &Model) -> String {
    chosen(m).channels().to_string()
}

/// What the settings list says.
pub(super) fn detail(m: &Model) -> String {
    let (_, has) = device(m);
    match (chosen(m), laid(m)) {
        (Layout::Main, _) => "2: the main out".into(),
        (want, Layout::Main) => format!("{} set, the output has {has}: stereo", want.channels()),
        (_, Layout::Tracks) => "8: tracks 1 to 4 on 1-2, 3-4, 5-6, 7-8".into(),
        (_, Layout::MainAndTracks) => "10: main on 1-2, tracks on 3-4, 5-6, 7-8, 9-10".into(),
    }
}

pub(super) fn position(m: &Model) -> f32 {
    Layout::ALL.iter().position(|l| *l == chosen(m)).unwrap_or(0) as f32 / 2.0
}

/// Said in the mixer while its settings do not reach what goes out.
pub(super) fn past_mixer(m: &Model) -> Option<String> {
    let out = if m.skin() == super::types::Skin::Studio { "MENU, Settings" } else { "SHIFT, the output key, T1" };
    (laid(m) == Layout::Tracks)
        .then(|| format!("8 channels: tracks go out before the mixer, which shapes mixdowns only; {out} changes it"))
}

/// What is drawn: what each pair of the output carries.
#[derive(Clone, Debug, PartialEq)]
pub struct OutsView {
    pub names: Vec<(String, Mark)>,
    pub at: usize,
    pub output: String,
    pub input: String,
    /// The channels of each pair, what it carries, and whether the keys go with it.
    pub pairs: Vec<(String, String, bool)>,
    /// What was chosen and cannot be, in full and in few words.
    pub short: Option<[String; 2]>,
    /// In full, and in few words.
    pub foot: [String; 2],
}

pub(super) fn view(m: &Model, names: Vec<(String, Mark)>, at: usize) -> OutsView {
    let (output, has) = device(m);
    let (want, now) = (chosen(m), laid(m));
    let with = m.tape.live.recording.unwrap_or(super::tape::track(m));
    let mut pairs = Vec::new();
    if now != Layout::Tracks {
        let first = if now == Layout::Main && has != 2 { "all".into() } else { pair(0) };
        pairs.push((if has == 1 { "1".into() } else { first }, "main".into(), true));
    }
    pairs.extend((0..TRACKS).filter_map(|t| {
        let first = now.first_channel(t)?;
        Some((pair(first), format!("T{}", t + 1), now == Layout::Tracks && t == with))
    }));
    let short = (want != now).then(|| {
        let n = want.channels();
        [format!("{n} set, but this output has {}: all in stereo", counted(has)), format!("{n} set, has {has}: stereo")]
    });
    let foot = match now {
        Layout::Main => ["press an encoder for the list of all settings".into(), "press: all settings".into()],
        Layout::Tracks => [
            format!("keys, clicks and mixdowns go with track {}; mixer and volume change nothing here", with + 1),
            format!("keys go with T{}", with + 1),
        ],
        Layout::MainAndTracks => {
            ["mixer and volume change main only; the tracks go out as on the tape".into(), "tracks: no mixer".into()]
        }
    };
    let input = m.settings.get("input.label").unwrap_or("none").to_string();
    OutsView { names, at, output, input, pairs, short, foot }
}

pub(super) fn coach() -> String {
    format!("Turn {} for 2, 8 or 10 channels out; a press lists all settings; T1 goes back", Hue::Orange.name())
}
