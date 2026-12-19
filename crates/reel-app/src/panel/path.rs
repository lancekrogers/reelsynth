//! The sound path: every level from the keys to the output, which of them let nothing through,
//! and the same in words short enough for the display.

use super::mixer::{pan_text, track_label};
use super::model::Model;
use super::outs;
use super::params::effect_label;
use reel_core::outs::Layout;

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

impl Stage {
    /// The number of the track whose level this is.
    fn track(&self) -> Option<&str> {
        self.short.strip_prefix('T')
    }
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
        Ok(info) if outs::laid(m) == Layout::Main => info.device.clone(),
        Ok(info) => format!("{}, {} channels", info.device, outs::text(m)),
        Err(_) => "none chosen".into(),
    };
    v.push(st("sound output".into(), device, m.audio.is_err()));
    v
}

/// The levels that let nothing through, in a few words each; tracks alike share a line.
pub fn troubles(stages: &[Stage]) -> Vec<String> {
    let tracks = |muted: bool| -> Vec<&str> {
        let same = |s: &&Stage| s.stops && s.track().is_some() && (s.value == "muted") == muted;
        stages.iter().filter(same).filter_map(Stage::track).collect()
    };
    let mut out = Vec::new();
    for s in stages.iter().filter(|s| s.stops) {
        let Some(t) = s.track() else {
            out.push(match s.short.as_str() {
                "keys" => "keys at 0".into(),
                "output" => "no sound output".into(),
                _ => format!("{} at 0", s.name),
            });
            continue;
        };
        let muted = s.value == "muted";
        let all = tracks(muted);
        if all.first() == Some(&t) {
            let noun = if all.len() > 1 { "tracks" } else { "track" };
            out.push(format!("{noun} {} {}", all.join(" "), if muted { "muted" } else { "at 0" }));
        }
    }
    out
}

/// What the path is set to when all of it lets sound through, in at most `most` lines.
pub fn summary(stages: &[Stage], most: usize) -> Vec<String> {
    let of = |short: &str| stages.iter().find(|s| s.short == short).map_or("", |s| s.value.as_str());
    let levels: Vec<&str> =
        stages.iter().filter(|s| s.track().is_some()).filter_map(|s| s.value.split(',').next()).collect();
    let mut out = vec![
        "every level lets sound through".to_string(),
        format!("keys {}, record {}", of("keys").trim_start_matches("volume "), of("rec")),
        format!("tracks {}", levels.join(" ")),
        format!("{}, volume {}", of("out"), of("volume")),
        format!("EQ {}, effect {}", of("EQ"), of("effect")),
        format!("output: {}", of("output")),
    ];
    out.truncate(most);
    out
}
