//! What the sampler pictures show: the recording's outline, the points on it, and the level
//! while sampling.

use super::model::Model;
use super::types::Hue;
use reel_dsp::sampler::{DrumSlice, FadeEnd, SLICES};
use reel_dsp::{Frame, Kind};

const COLUMNS: usize = 240;
/// The most frames looked at for one outline.
const LOOKS: usize = 48_000;

/// A sampler picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveView {
    /// Loudest level per column, 0 to 1.
    pub peaks: Vec<f32>,
    /// The part of the recording shown, as fractions of its length.
    pub window: (f32, f32),
    /// Points on it, with the colour of the encoder that moves them.
    pub markers: Vec<(f32, Hue)>,
    /// The part that plays (the selected slice, or start to end).
    pub shade: Option<(f32, f32)>,
    /// How loud the slice plays along it: places and levels, where a fade or its SHIFT row shows.
    pub level: Vec<(f32, f32)>,
    /// Other keys' slices, drawn faint.
    pub others: Vec<(f32, f32)>,
    pub label: String,
    /// While sampling: the level, the threshold level, and whether a take is running.
    pub meter: Option<(f32, f32, bool)>,
    /// Shown when there is nothing to draw.
    pub empty: String,
    /// Where the newest note is playing, as a fraction of the recording.
    pub head: Option<f32>,
}

/// The loudest level in each of `columns` parts of `frames`.
pub fn outline(frames: &[Frame], columns: usize) -> Vec<f32> {
    if frames.is_empty() {
        return Vec::new();
    }
    let stride = (frames.len() / LOOKS).max(1);
    (0..columns)
        .map(|c| {
            let a = c * frames.len() / columns;
            let b = ((c + 1) * frames.len() / columns).max(a + 1).min(frames.len());
            frames[a..b].iter().step_by(stride).fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs())).min(1.0)
        })
        .collect()
}

/// The slice's level from its start to its end, with the fade on the side it is heard at.
fn level(sl: &DrumSlice, shift: bool) -> Vec<(f32, f32)> {
    if sl.end <= sl.start || sl.fade <= 0.0 && !shift {
        return Vec::new();
    }
    let (top, far) = (sl.level.min(1.0), sl.fade * (sl.end - sl.start));
    if sl.fade <= 0.0 {
        vec![(sl.start, top), (sl.end, top)]
    } else if (sl.fade_end == FadeEnd::Attack) != sl.reverse {
        vec![(sl.start, 0.0), (sl.start + far, top), (sl.end, top)]
    } else {
        vec![(sl.start, top), (sl.end - far, top), (sl.end, 0.0)]
    }
}

pub fn of(m: &Model) -> Option<WaveView> {
    let s = m.sound();
    if !m.mode.has_sounds() || !s.engine.samples() || m.page() != 0 {
        return None;
    }
    if let Some(sm) = &m.sampling {
        let take = outline(&sm.take, COLUMNS);
        let rate = sm.open.clone().unwrap_or(48_000) as f32;
        let label = match &sm.open {
            Ok(_) if sm.recording => format!("{:.1} s", sm.take.len() as f32 / rate),
            Ok(_) => format!("from {}", sm.label),
            Err(_) => String::new(),
        };
        return Some(WaveView {
            peaks: take,
            window: (0.0, 1.0),
            label,
            meter: Some((sm.meter, sm.threshold_shown(), sm.recording)),
            ..WaveView::default()
        });
    }
    let sample = s.sample.as_ref().and_then(|n| m.samples.get(n));
    let Some(sample) = sample.filter(|x| !x.is_empty()) else {
        let empty = if s.sample.is_some() { "Cannot be read" } else { "No recording yet" };
        return Some(WaveView { empty: empty.into(), ..WaveView::default() });
    };
    let len = sample.len();
    let (markers, shade, others, label) = if s.engine == Kind::Drums {
        let k = m.slice;
        let sl = s.slices[k];
        let others = (0..SLICES)
            .filter(|i| *i != k && super::sampler::slice_set(s, *i))
            .map(|i| (s.slices[i].start, s.slices[i].end))
            .collect();
        let state = if super::sampler::slice_set(s, k) { sl.mode.name() } else { "empty" };
        let stacked = if sl.stacked && m.shift() { ", stacked" } else { "" };
        let label = format!("{}: {state}{stacked}", super::sampler::key_name(m, k));
        (vec![(sl.start, Hue::Green), (sl.end, Hue::Violet)], Some((sl.start, sl.end)), others, label)
    } else {
        let p = s.params;
        let markers = (0..4).map(|i| (p[i], Hue::ALL[i])).collect();
        (markers, Some((p[0], p[3])), Vec::new(), format!("{:.2} s", sample.seconds()))
    };
    let zoom = m.zoom.filter(|i| s.engine != Kind::Drums || *i > 0);
    let window = match zoom {
        Some(i) => {
            let at = match s.engine {
                Kind::Drums if i == 2 => s.slices[m.slice].end,
                Kind::Drums => s.slices[m.slice].start,
                _ => s.params[i.min(3)],
            };
            let half = (0.5 / 32.0f32).max(240.0 / len as f32);
            let a = (at - half).clamp(0.0, (1.0 - 2.0 * half).max(0.0));
            (a, (a + 2.0 * half).min(1.0))
        }
        None => (0.0, 1.0),
    };
    let a = (window.0 * len as f32) as usize;
    let b = ((window.1 * len as f32) as usize).clamp(a, len);
    Some(WaveView {
        peaks: outline(&sample.frames[a..b], COLUMNS),
        window,
        markers,
        shade,
        level: if s.engine == Kind::Drums { level(&s.slices[m.slice], m.shift()) } else { Vec::new() },
        others,
        label: if zoom.is_some() { format!("{label}, zoomed") } else { label },
        meter: None,
        empty: String::new(),
        head: m.mixer.sample_head,
    })
}
