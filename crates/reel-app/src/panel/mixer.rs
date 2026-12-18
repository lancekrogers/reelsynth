//! Mixer mode: each track's level, pan and mute; the three-band EQ; the master effect; the
//! master out with its drive. Every page shows the levels moving and which sound each track
//! holds.

use super::model::Model;
use super::params::{Param, effect_label};
use super::screens::Encoder;
use super::types::{Chooser, Hue, Mode};
use reel_core::mixer::Mix;
use reel_core::outs::Layout;
use reel_core::{Command, EffectKind, Module, Sound};
use reel_dsp::mix::{EQ_RANGE_DB, MAX_LEVEL, UNITY_LEVEL, level_db, release_seconds};
use reel_tape::TRACKS;
use std::path::PathBuf;

/// The file in a tape's folder naming the sound recorded on each track.
pub const NAMES_FILE: &str = "tracks.txt";
/// How fast a meter falls back each frame of the screen.
const METER_FALL: f32 = 0.85;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MixState {
    pub mix: Mix,
    /// The sound path screen is open.
    pub path: bool,
    /// Meter levels: each track after its gain, the master out, the drive's reduction in dB.
    pub tracks: [f32; TRACKS],
    pub out: [f32; 2],
    pub reduction: f32,
    /// Where the sampler's newest note is in its recording, 0 to 1, while one plays.
    pub sample_head: Option<f32>,
    /// The sound last recorded on each track, from the tape's folder.
    pub names: [String; TRACKS],
    names_from: Option<PathBuf>,
}

fn tokens(text: &str) -> Vec<f32> {
    text.split(',').map(|t| t.trim().parse::<f32>().unwrap_or(f32::NAN)).collect()
}

fn num(v: f32, lo: f32, hi: f32, or: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { or }
}

/// The mix as stored in settings; anything missing or damaged is left at its default.
pub fn from_settings(s: &crate::settings::Settings) -> Mix {
    let mut mix = Mix::default();
    for (t, tr) in mix.tracks.iter_mut().enumerate() {
        if let Some(v) = s.get(&format!("mix.track{}", t + 1)).map(tokens)
            && v.len() == 3
        {
            tr.level = num(v[0], 0.0, MAX_LEVEL, UNITY_LEVEL);
            tr.pan = num(v[1], -1.0, 1.0, 0.0);
            tr.mute = v[2] == 1.0;
        }
    }
    if let Some(v) = s.get("mix.eq").map(tokens)
        && v.len() == 7
    {
        mix.eq.values = [0, 1, 2].map(|i| num(v[i], 0.0, 1.0, 0.5));
        mix.eq.amount = num(v[3], 0.0, 1.0, 1.0);
        mix.eq.on = [4, 5, 6].map(|i| v[i] != 0.0);
    }
    if let Some(v) = s.get("mix.effect").map(tokens)
        && v.len() == 10
    {
        let kind = EffectKind::ALL[num(v[0], 0.0, (EffectKind::ALL.len() - 1) as f32, 1.0) as usize];
        mix.fx = Module {
            kind,
            on: v[1] == 1.0,
            params: [2, 3, 4, 5].map(|i| num(v[i], 0.0, 1.0, 0.5)),
            shifted: [6, 7, 8, 9].map(|i| num(v[i], 0.0, 1.0, 0.0)),
        };
    }
    if let Some(v) = s.get("mix.out").map(tokens)
        && v.len() == 5
    {
        let o = &mut mix.out;
        o.left = num(v[0], 0.0, MAX_LEVEL, UNITY_LEVEL);
        o.right = num(v[1], 0.0, MAX_LEVEL, UNITY_LEVEL);
        o.drive = num(v[2], 0.0, 1.0, 0.0);
        o.release = num(v[3], 0.0, 1.0, 0.5);
        o.link = v[4] != 0.0;
    }
    if let Some(v) = s.number("mix.volume") {
        mix.volume = num(v as f32, 0.0, MAX_LEVEL, UNITY_LEVEL);
    }
    mix
}

fn store(mix: &Mix, s: &mut crate::settings::Settings) {
    let b = |x: bool| if x { 1 } else { 0 };
    for (t, tr) in mix.tracks.iter().enumerate() {
        s.set(&format!("mix.track{}", t + 1), Some(&format!("{},{},{}", tr.level, tr.pan, b(tr.mute))));
    }
    let e = &mix.eq;
    let eq = format!(
        "{},{},{},{},{},{},{}",
        e.values[0],
        e.values[1],
        e.values[2],
        e.amount,
        b(e.on[0]),
        b(e.on[1]),
        b(e.on[2])
    );
    s.set("mix.eq", Some(&eq));
    let f = &mix.fx;
    let kind = EffectKind::ALL.iter().position(|k| *k == f.kind).unwrap_or(1);
    let p = f.params.map(|x| format!("{x}")).join(",");
    let sh = f.shifted.map(|x| format!("{x}")).join(",");
    s.set("mix.effect", Some(&format!("{kind},{},{p},{sh}", b(f.on))));
    let o = &mix.out;
    let out = format!("{},{},{},{},{}", o.left, o.right, o.drive, o.release, b(o.link));
    s.set("mix.out", Some(&out));
    s.set("mix.volume", Some(&mix.volume.to_string()));
}

/// Tells the callback the mix.
pub fn send(m: &mut Model) {
    let mix = super::memories::now(m).mix;
    m.send(Command::Mix(mix));
}

/// Keeps and sends the mix after a change made elsewhere.
pub fn stored(m: &mut Model) {
    changed(m);
}

fn changed(m: &mut Model) {
    if super::memories::storing(m) {
        return;
    }
    let mix = m.mixer.mix;
    store(&mix, &mut m.settings);
    send(m);
    m.changed();
}

/// Reads the levels since the last frame, and the track names when another tape is loaded.
pub fn tick(m: &mut Model) {
    let fall = |old: f32, new: f32| new.max(old * METER_FALL);
    if let Some(md) = m.host.mixdown() {
        let (tracks, out, red) = md.shared.take_levels();
        let s = &mut m.mixer;
        for (k, v) in s.tracks.iter_mut().zip(tracks) {
            *k = fall(*k, v);
        }
        for (k, v) in s.out.iter_mut().zip(out) {
            *k = fall(*k, v);
        }
        s.reduction = fall(s.reduction, red);
        s.sample_head = md.shared.sample_head();
    }
    load_names(m);
}

/// Reads the track names of the tape loaded now, if another tape was loaded since.
pub fn load_names(m: &mut Model) {
    let folder = m.tape.tape.folder().map(PathBuf::from);
    if folder != m.mixer.names_from {
        m.mixer.names = folder.as_deref().map(read_names).unwrap_or_default();
        m.mixer.names_from = folder;
    }
}

fn read_names(folder: &std::path::Path) -> [String; TRACKS] {
    let mut names: [String; TRACKS] = Default::default();
    let text = std::fs::read_to_string(folder.join(NAMES_FILE)).unwrap_or_default();
    for line in text.lines() {
        if let Some((t, name)) = line.split_once('\t')
            && let Ok(t) = t.trim().parse::<usize>()
            && (1..=TRACKS).contains(&t)
        {
            names[t - 1] = name.trim().chars().take(40).collect();
        }
    }
    names
}

/// Notes that `name` was recorded onto `track`, in the tape's folder too when it has one.
pub fn recorded(m: &mut Model, track: usize, name: &str) {
    let Some(slot) = m.mixer.names.get_mut(track) else { return };
    *slot = name.to_string();
    let Some(folder) = m.tape.tape.folder().map(PathBuf::from) else { return };
    let text: String = m.mixer.names.iter().enumerate().map(|(t, n)| format!("{}\t{n}\n", t + 1)).collect();
    if let Err(e) = reel_tape::store::atomic_write(&folder.join(NAMES_FILE), text.as_bytes()) {
        m.status = format!("{}; the track names were not saved: {e}", m.status);
    }
    m.mixer.names_from = Some(folder);
}

/// The track's name for the screen: its sound, or that it is empty.
pub fn track_label(m: &Model, t: usize) -> String {
    let empty = m.tape.tape.last_end(t) <= 0;
    match m.mixer.names.get(t).filter(|n| !n.is_empty()) {
        _ if empty => "empty".into(),
        Some(n) => n.clone(),
        None => "recorded".into(),
    }
}

fn db_text(db: f32) -> String {
    if db == f32::NEG_INFINITY { "silent".into() } else { format!("{db:+.1} dB") }
}

pub(super) fn pan_text(p: f32) -> String {
    match (p * 100.0).round() as i32 {
        0 => "centre".into(),
        v if v < 0 => format!("L {}", -v),
        v => format!("R {v}"),
    }
}

pub(super) fn band_db(v: f32) -> f32 {
    (v - 0.5) * 2.0 * EQ_RANGE_DB
}

const BANDS: [&str; 3] = ["low", "mid", "high"];

/// The master effect as a sound's effect, so the effect pages' names, values and pictures serve.
pub fn fx_sound(m: &Model) -> Sound {
    effect_of(m, &m.mixer.mix)
}

fn effect_of(m: &Model, mix: &Mix) -> Sound {
    let mut s = m.sound().clone();
    s.effect = mix.fx;
    s
}

fn enc(i: usize, name: &str, value: String, position: f32, help: String) -> Encoder {
    Encoder { hue: Hue::ALL[i], name: name.into(), value, position, other: None, dead: false, help }
}

fn dead(i: usize, why: &str) -> Encoder {
    Encoder { dead: true, ..enc(i, "-", "-".into(), 0.0, why.into()) }
}

/// The mixer's encoders on the page shown.
pub fn encoders(m: &Model, shift: bool) -> Option<[Encoder; 4]> {
    if m.mode != Mode::Mixer {
        return None;
    }
    let mix = &super::memories::now(m).mix;
    if m.mixer.path {
        return Some(std::array::from_fn(|i| dead(i, "the sound path only shows; MIXER goes back")));
    }
    Some(match (m.page(), shift) {
        (0, false) => std::array::from_fn(|t| {
            let tr = mix.tracks[t];
            let value = if tr.mute { "muted".into() } else { format!("{:.0}", tr.level) };
            let help = format!(
                "track {} ({}) level: {} at {:.0}; 80 leaves it as recorded; SHIFT pans, SHIFT + T{} mutes",
                t + 1,
                track_label(m, t),
                db_text(level_db(tr.level)),
                tr.level,
                t + 1
            );
            let mut e = enc(t, &format!("track {}", t + 1), value, tr.level / MAX_LEVEL, help);
            e.other = Some(("pan".into(), pan_text(tr.pan)));
            e
        }),
        (0, true) => std::array::from_fn(|t| {
            let tr = mix.tracks[t];
            let help = format!("track {} pan: where it sits from left to right", t + 1);
            let mut e = enc(t, &format!("pan {}", t + 1), pan_text(tr.pan), (tr.pan + 1.0) / 2.0, help);
            e.other = Some(("level".into(), format!("{:.0}", tr.level)));
            e
        }),
        (1, _) => std::array::from_fn(|i| {
            let e = &mix.eq;
            if i == 3 {
                let v = if e.amount <= 0.0 { "bypass".into() } else { format!("{:.0} %", e.amount * 100.0) };
                return enc(3, "amount", v, e.amount, "how much of the EQ is used; fully down, it is out".into());
            }
            let v = if e.on[i] { db_text(band_db(e.values[i]) * e.amount) } else { "off".into() };
            let help = format!(
                "{} band at {:.0} Hz, up to {EQ_RANGE_DB:.0} dB either way; SHIFT + T{} turns it off and on",
                BANDS[i],
                reel_dsp::mix::EQ_HZ[i],
                i + 1
            );
            enc(i, BANDS[i], v, e.values[i], help)
        }),
        (2, _) => {
            let s = effect_of(m, mix);
            std::array::from_fn(|i| {
                let p = Param::Effect(i);
                let help = format!("{}; tap T3 to turn the master effect on or off", p.name(&s));
                enc(i, p.name(&s), p.text(&s), p.position(&s), help)
            })
        }
        (_, false) => {
            let o = &mix.out;
            let drive = if o.drive <= 0.0 { "off".into() } else { format!("{:.0} %", o.drive * 100.0) };
            let release = release_seconds(o.release);
            let rel = if release < 1.0 { format!("{:.0} ms", release * 1000.0) } else { format!("{release:.1} s") };
            let mut out = [
                enc(0, "left", format!("{:.0}", o.left), o.left / MAX_LEVEL, "the left side's level".into()),
                enc(1, "right", format!("{:.0}", o.right), o.right / MAX_LEVEL, "the right side's level".into()),
                enc(2, "drive", drive, o.drive, "lifts quiet parts and holds the peaks: louder, denser".into()),
                enc(3, "release", rel, o.release, "how fast the drive lets go; long ones pump with the beat".into()),
            ];
            out[0].other = Some(("both".into(), String::new()));
            out[3].other = Some(("link".into(), if o.link { "on".into() } else { "off".into() }));
            out
        }
        (_, true) => {
            let o = &mix.out;
            let both = (o.left + o.right) / 2.0;
            let link = if o.link { "on" } else { "off" };
            [
                enc(0, "both", format!("{both:.0}"), both / MAX_LEVEL, "left and right together".into()),
                dead(1, "nothing on this encoder with SHIFT"),
                dead(2, "nothing on this encoder with SHIFT"),
                enc(3, "link", link.into(), o.link as u8 as f32, "on: both sides of the drive move together".into()),
            ]
        }
    })
}

/// A turn on a mixer page.
pub fn turn(m: &mut Model, i: usize, steps: i32, shift: bool) {
    if m.mixer.path {
        m.status = "The sound path only shows; MIXER (or Esc) goes back to the mixer".into();
        return;
    }
    let page = m.page();
    let fine = shift && matches!(page, 1 | 2);
    let s = steps as f32;
    if page == 2 {
        let mut snd = fx_sound(m);
        let p = Param::Effect(i);
        p.turn(&mut snd, steps, fine);
        m.mixer.mix.fx = snd.effect;
        let off = if snd.effect.on { "" } else { " (the master effect is off: tap T3 to hear it)" };
        let kind = effect_label(snd.effect.kind).to_lowercase();
        m.status = format!("Master {kind} {} {}{off}", p.name(&snd), p.text(&snd));
        changed(m);
        return;
    }
    let mix = &mut m.mixer.mix;
    let status = match (page, shift) {
        (0, false) => {
            let tr = &mut mix.tracks[i];
            tr.level = (tr.level + s).clamp(0.0, MAX_LEVEL);
            let muted = if tr.mute { "; it is muted: SHIFT + T to hear it" } else { "" };
            format!("Track {} level {:.0} ({}){muted}", i + 1, tr.level, db_text(level_db(tr.level)))
        }
        (0, true) => {
            let tr = &mut mix.tracks[i];
            tr.pan = ((tr.pan + s * 0.05) * 100.0).round().clamp(-100.0, 100.0) / 100.0;
            format!("Track {} pan {}", i + 1, pan_text(tr.pan))
        }
        (1, _) if i == 3 => {
            let e = &mut mix.eq;
            e.amount = (e.amount + s * if fine { 0.01 } else { 0.05 }).clamp(0.0, 1.0);
            if e.amount <= 0.0 {
                "EQ amount 0: the EQ is out".into()
            } else {
                format!("EQ amount {:.0} %", e.amount * 100.0)
            }
        }
        (1, _) => {
            let e = &mut mix.eq;
            let step = if fine { 0.1 } else { 0.5 } / (2.0 * EQ_RANGE_DB);
            e.values[i] = (e.values[i] + s * step).clamp(0.0, 1.0);
            let off = if e.on[i] { "" } else { " (the band is off: SHIFT + T to turn it on)" };
            format!("EQ {} {}{off}", BANDS[i], db_text(band_db(e.values[i])))
        }
        (_, true) if i == 0 => {
            let o = &mut mix.out;
            o.left = (o.left + s).clamp(0.0, MAX_LEVEL);
            o.right = (o.right + s).clamp(0.0, MAX_LEVEL);
            format!("Master out left {:.0}, right {:.0}", o.left, o.right)
        }
        (_, true) if i == 3 => {
            mix.out.link = steps > 0;
            if mix.out.link { "Drive link on: both sides move together" } else { "Drive link off" }.into()
        }
        (_, true) => "Nothing on this encoder with SHIFT".into(),
        (_, false) => {
            let o = &mut mix.out;
            match i {
                0 => {
                    o.left = (o.left + s).clamp(0.0, MAX_LEVEL);
                    format!("Master left {:.0} ({})", o.left, db_text(level_db(o.left)))
                }
                1 => {
                    o.right = (o.right + s).clamp(0.0, MAX_LEVEL);
                    format!("Master right {:.0} ({})", o.right, db_text(level_db(o.right)))
                }
                2 => {
                    o.drive = (o.drive + s * 0.02).clamp(0.0, 1.0);
                    if o.drive <= 0.0 { "Drive off".into() } else { format!("Drive {:.0} %", o.drive * 100.0) }
                }
                _ => {
                    o.release = (o.release + s * 0.02).clamp(0.0, 1.0);
                    format!("Drive release {:.2} s", release_seconds(o.release))
                }
            }
        }
    };
    m.status = status;
    changed(m);
}

/// Sets what encoder `i` changes to `v` (0 to 1), as a MIDI controller does.
pub fn set_position(m: &mut Model, i: usize, v: f32, shift: bool) {
    let v = v.clamp(0.0, 1.0);
    if m.mixer.path {
        return;
    }
    if m.page() == 2 {
        let mut snd = fx_sound(m);
        Param::Effect(i).set_position(&mut snd, v);
        m.mixer.mix.fx = snd.effect;
    } else {
        let page = m.page();
        let mix = &mut m.mixer.mix;
        let level = (v * MAX_LEVEL).round();
        match (page, shift, i) {
            (0, false, t) => mix.tracks[t].level = level,
            (0, true, t) => mix.tracks[t].pan = (v * 2.0 - 1.0).clamp(-1.0, 1.0),
            (1, _, 3) => mix.eq.amount = v,
            (1, _, b) => mix.eq.values[b] = v,
            (_, false, 0) => mix.out.left = level,
            (_, false, 1) => mix.out.right = level,
            (_, false, 2) => mix.out.drive = v,
            (_, false, _) => mix.out.release = v,
            (_, true, 0) => [mix.out.left, mix.out.right] = [level; 2],
            (_, true, _) => return,
        }
    }
    if let Some(e) = encoders(m, shift) {
        m.status = format!("{} {}", e[i].name, e[i].value);
    }
    changed(m);
}

/// The position of what encoder `i` changes, for MIDI takeover.
pub fn position(m: &Model, i: usize, shift: bool) -> Option<f32> {
    encoders(m, shift).map(|e| e[i.min(3)].position).filter(|_| !m.mixer.path)
}

/// T1 to T4 in mixer mode: pages; T3 again turns the master effect on or off; with SHIFT they
/// mute tracks, switch EQ bands, choose the master effect or link the drive.
pub fn t_key(m: &mut Model, i: usize, shift: bool) {
    let page = m.page();
    if shift && !m.mixer.path {
        match page {
            0 => {
                let tr = &mut m.mixer.mix.tracks[i];
                tr.mute = !tr.mute;
                let what = if tr.mute { "muted" } else { "heard again" };
                m.status = format!("Track {} ({}) {what}", i + 1, track_label(m, i));
            }
            1 if i < 3 => {
                let on = &mut m.mixer.mix.eq.on[i];
                *on = !*on;
                m.status = format!("EQ {} band {}", BANDS[i], if *on { "on" } else { "off" });
            }
            1 => {
                m.status = "Turn the EQ amount fully down to take the EQ out".into();
                return;
            }
            2 if i == 2 => {
                super::lists::open_chooser(m, Chooser::Effect);
                return;
            }
            3 if i == 3 => {
                let link = &mut m.mixer.mix.out.link;
                *link = !*link;
                m.status = format!("Drive link {}", if *link { "on" } else { "off" });
            }
            _ => {
                m.status = format!("SHIFT + T{} does nothing on this page", i + 1);
                return;
            }
        }
        changed(m);
        return;
    }
    m.overlay = None;
    let was_path = std::mem::take(&mut m.mixer.path);
    if page == i && !was_path {
        if i == 2 {
            let fx = &mut m.mixer.mix.fx;
            fx.on = !fx.on;
            let name = effect_label(fx.kind);
            m.status = format!("Master {name} {}", if fx.on { "on" } else { "off" });
            changed(m);
        } else {
            m.status = format!("This is the {} page", Mode::Mixer.pages()[i]);
        }
        return;
    }
    m.pages[Mode::Mixer.index()] = i;
    m.status = match i {
        0 => "Mixer: blue to orange set the tracks' levels; SHIFT pans, SHIFT + T1 to T4 mute".into(),
        1 => "EQ: low, mid, high and amount; SHIFT + T1 to T3 turn a band off".into(),
        2 => {
            let fx = m.mixer.mix.fx;
            let state = if fx.on { "on" } else { "off: tap T3 again to turn it on" };
            format!("Master {} {state}; SHIFT + T3 chooses another", effect_label(fx.kind).to_lowercase())
        }
        _ => "Master out: left, right, drive and release; SHIFT: both levels and the link".into(),
    };
    m.changed();
}

/// The chooser picked `kind` as the master effect.
pub fn choose_effect(m: &mut Model, kind: EffectKind) {
    let fx = &mut m.mixer.mix.fx;
    *fx = if fx.kind == kind { Module { on: true, ..*fx } } else { Module { on: true, ..Module::off(kind) } };
    m.pages[Mode::Mixer.index()] = 2;
    m.status = format!("Master effect: {} on", effect_label(kind));
    changed(m);
}

/// SHIFT + MIXER: the sound path, from the keys to the output.
pub fn open_path(m: &mut Model) {
    m.overlay = None;
    super::sequencer::close_screens(m);
    m.mode = Mode::Mixer;
    m.mixer.path = true;
    m.status = match problems(m).first() {
        Some(p) => format!("Sound path: {p}"),
        None => "Sound path: every level lets sound through".into(),
    };
}

/// A stage of the sound path as shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    /// A word or two for the chain on small screens.
    pub short: String,
    pub name: String,
    pub value: String,
    /// Nothing gets past this stage.
    pub stops: bool,
}

pub fn stages(m: &Model) -> Vec<Stage> {
    let st = |name: String, value: String, stops: bool| {
        let short = match name.split(':').next().unwrap_or("") {
            "keys" => "keys".into(),
            "record level" => "rec".into(),
            "master effect" => "effect".into(),
            "master out" => "out".into(),
            "sound output" => "output".into(),
            t if t.starts_with("track ") => t.replace("track ", "T"),
            other => other.to_string(),
        };
        Stage { short, name, value, stops }
    };
    let now = super::memories::now(m);
    let mix = &now.mix;
    let s = m.sound();
    let mut v =
        vec![st(format!("keys: {}", s.name), format!("volume {:.0}", s.play.volume * 100.0), s.play.volume <= 0.0)];
    v.push(st("record level".into(), format!("{:.0}", now.level * 100.0), now.level <= 0.0));
    for (t, tr) in mix.tracks.iter().enumerate() {
        let value = if tr.mute { "muted".into() } else { format!("{:.0}, {}", tr.level, pan_text(tr.pan)) };
        let stops = tr.mute || tr.level <= 0.0;
        v.push(st(format!("track {}: {}", t + 1, track_label(m, t)), value, stops));
    }
    let eq = if mix.eq.amount <= 0.0 { "out".into() } else { format!("{:.0} %", mix.eq.amount * 100.0) };
    v.push(st("EQ".into(), eq, false));
    let fx = if mix.fx.on { "on".into() } else { "off".into() };
    v.push(st(format!("master effect: {}", effect_label(mix.fx.kind).to_lowercase()), fx, false));
    let o = &mix.out;
    let out = format!("left {:.0}, right {:.0}", o.left, o.right);
    v.push(st("master out".into(), out, o.left <= 0.0 && o.right <= 0.0));
    v.push(st("volume".into(), format!("{:.0}", mix.volume), mix.volume <= 0.0));
    let device = match &m.audio {
        Ok(info) if super::outs::laid(m) == Layout::Main => info.device.clone(),
        Ok(info) => format!("{}, {} channels", info.device, super::outs::text(m)),
        Err(_) => "none chosen".into(),
    };
    v.push(st("sound output".into(), device, m.audio.is_err()));
    v
}

/// What stops sound, in words, from the keys to the output.
pub fn problems(m: &Model) -> Vec<String> {
    let now = super::memories::now(m);
    let mix = &now.mix;
    let mut out = Vec::new();
    if m.sound().play.volume <= 0.0 {
        out.push(format!("{}'s volume is 0: the keys are silent", m.sound().name));
    }
    if now.level <= 0.0 {
        out.push("the record level is 0: the keys are not heard or recorded".into());
    }
    if m.audio.is_ok() && super::outs::laid(m) == Layout::Tracks {
        return out;
    }
    for (t, tr) in mix.tracks.iter().enumerate() {
        if tr.mute {
            out.push(format!("track {} is muted", t + 1));
        } else if tr.level <= 0.0 {
            out.push(format!("track {}'s level is 0", t + 1));
        }
    }
    let o = &mix.out;
    match (o.left <= 0.0, o.right <= 0.0) {
        (true, true) => out.push("the master out is at 0 on both sides: nothing is heard".into()),
        (true, false) => out.push("the master out's left side is at 0".into()),
        (false, true) => out.push("the master out's right side is at 0".into()),
        _ => {}
    }
    if mix.volume <= 0.0 {
        out.push("the volume is 0: nothing is heard, though mixdowns still are made ([ and ] turn it)".into());
    }
    if m.audio.is_err() {
        out.push("no sound output is chosen".into());
    }
    out
}

pub fn title(m: &Model) -> Option<String> {
    if m.mode != Mode::Mixer || m.overlay.is_some() {
        return None;
    }
    if m.mixer.path {
        return Some("Sound path".into());
    }
    Some(match m.page() {
        0 => "Mixer".into(),
        1 => format!("EQ{}", if super::memories::now(m).mix.eq.amount <= 0.0 { " (out)" } else { "" }),
        2 => {
            let fx = m.mixer.mix.fx;
            format!("Master {} ({})", effect_label(fx.kind).to_lowercase(), if fx.on { "on" } else { "off" })
        }
        _ => "Master out".into(),
    })
}

pub fn coach(m: &Model) -> Option<String> {
    if m.mode != Mode::Mixer {
        return None;
    }
    if let Some(line) = super::memories::coach(m).filter(|_| !m.mixer.path) {
        return Some(line);
    }
    if let Some(line) = super::outs::past_mixer(m) {
        return Some(line);
    }
    if m.mixer.path {
        return Some(match problems(m).first() {
            Some(p) => format!("No sound because {p}; MIXER (or Esc) goes back"),
            None => "Nothing in the path is at 0; MIXER (or Esc) goes back to the mixer".into(),
        });
    }
    let mix = &m.mixer.mix;
    if let Some(t) = mix.tracks.iter().position(|t| t.mute).filter(|_| m.page() == 0) {
        return Some(format!("Track {} is muted: SHIFT + T{} brings it back", t + 1, t + 1));
    }
    if !m.tape.live.rolling() && m.page() == 0 {
        return Some("PLAY the tape to see and hear the levels; turn blue to orange for tracks 1 to 4".into());
    }
    Some(match m.page() {
        0 => "Blue to orange set tracks 1 to 4; SHIFT pans; SHIFT + T1 to T4 mute; T2 EQ, T3 effect, T4 out".into(),
        1 => "Turn low, mid and high; amount fully down takes the EQ out; SHIFT + T1 to T3 switch bands".into(),
        2 if !mix.fx.on => "Tap T3 again to turn the master effect on; SHIFT + T3 chooses another".into(),
        2 => "The master effect colours the whole mix; tap T3 to turn it off".into(),
        _ => "Drive makes the mix denser; long release pumps; MENU mixes down and exports".into(),
    })
}

/// One track's strip on the mixer picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub name: String,
    pub level: f32,
    pub pan: f32,
    pub mute: bool,
    pub meter: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixerView {
    pub page: usize,
    pub strips: [Strip; TRACKS],
    pub out: [f32; 2],
    pub out_levels: [f32; 2],
    pub reduction: f32,
    pub drive: f32,
    /// Each band's gain in dB as heard (0 when off), and whether it is on.
    pub eq: [(f32, bool); 3],
    pub fx: Sound,
    pub path: Option<Vec<Stage>>,
}

pub fn view(m: &Model) -> Option<MixerView> {
    if m.mode != Mode::Mixer || m.overlay.is_some() {
        return None;
    }
    let mix = &super::memories::now(m).mix;
    let strips = std::array::from_fn(|t| Strip {
        name: track_label(m, t),
        level: mix.tracks[t].level,
        pan: mix.tracks[t].pan,
        mute: mix.tracks[t].mute,
        meter: m.mixer.tracks[t],
    });
    let e = &mix.eq;
    Some(MixerView {
        page: m.page(),
        strips,
        out: m.mixer.out,
        out_levels: [mix.out.left, mix.out.right],
        reduction: m.mixer.reduction,
        drive: mix.out.drive,
        eq: std::array::from_fn(|i| (if e.on[i] { band_db(e.values[i]) * e.amount } else { 0.0 }, e.on[i])),
        fx: effect_of(m, mix),
        path: m.mixer.path.then(|| stages(m)),
    })
}
