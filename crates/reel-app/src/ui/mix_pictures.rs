//! The mixer's pictures: a strip per track with its meter, level and sound; the EQ's curve; the
//! master out's meters and the drive's reduction; the sound path.

use super::paint::{ARMED, DIM, KEY, TEXT, WARN, hue};
use crate::panel::Hue;
use crate::panel::mixer::{MixerView, Stage};
use egui::{Align2, Color32, FontId, Painter, Rect, Shape, Stroke, pos2, vec2};
use reel_dsp::mix::{EQ_HZ, EQ_RANGE_DB, MAX_LEVEL, UNITY_LEVEL};

/// Meters show -48 dB to +6 dB.
const FLOOR_DB: f32 = -48.0;
const TOP_DB: f32 = 6.0;

fn meter_frac(peak: f32) -> f32 {
    if peak <= 0.0 {
        return 0.0;
    }
    ((20.0 * peak.log10() - FLOOR_DB) / (TOP_DB - FLOOR_DB)).clamp(0.0, 1.0)
}

fn meter(p: &Painter, r: Rect, peak: f32, col: Color32) {
    p.rect_filled(r, 2.0, KEY);
    let f = meter_frac(peak);
    if f > 0.0 {
        let top = r.bottom() - f * r.height();
        let over = peak >= 1.0;
        let c = if over { WARN } else { col };
        p.rect_filled(Rect::from_min_max(pos2(r.left(), top), r.max), 2.0, c);
    }
    let zero = r.bottom() - meter_frac(1.0) * r.height();
    p.line_segment([pos2(r.left(), zero), pos2(r.right(), zero)], Stroke::new(1.0, TEXT.gamma_multiply(0.5)));
}

fn small(unit: f32) -> FontId {
    FontId::proportional(unit * 0.62)
}

pub fn draw(p: &Painter, r: Rect, v: &MixerView, unit: f32, t: f32) {
    if let Some(stages) = &v.path {
        return path(p, r, stages, unit);
    }
    match v.page {
        0 if super::paint::hardware() => strips(p, r, v, unit),
        0 => studio_strips(p, r, v, unit),
        1 => eq(p, r, v, unit),
        2 => super::module_pictures::effect(p, r, &v.fx, t),
        _ => master(p, r, v, unit),
    }
}

/// The hardware layout's strips: a needle meter, the pan and the level as a number.
fn strips(p: &Painter, r: Rect, v: &MixerView, unit: f32) {
    let r = r.shrink(6.0);
    let name_h = unit * 0.9;
    let w = r.width() / 5.0;
    for (i, s) in v.strips.iter().enumerate() {
        let col = if s.mute { DIM } else { hue(Hue::ALL[i]) };
        let x0 = r.left() + w * i as f32;
        let cell = Rect::from_min_max(pos2(x0 + w * 0.06, r.top()), pos2(x0 + w * 0.94, r.bottom() - name_h));
        let dial = Rect::from_min_max(cell.min, pos2(cell.right(), cell.top() + cell.height() * 0.42));
        needle(p, dial, s.meter, col, i);
        let pan_y = dial.bottom() + cell.height() * 0.12;
        let font = small(unit);
        p.text(pos2(cell.left() + w * 0.12, pan_y), Align2::LEFT_CENTER, "L", font.clone(), DIM);
        p.text(pos2(cell.right() - w * 0.12, pan_y), Align2::RIGHT_CENTER, "R", font, DIM);
        let pan_x = cell.center().x + s.pan * w * 0.24;
        p.circle_filled(pos2(pan_x, pan_y), unit * 0.18, col);
        let num_h = (cell.bottom() - pan_y - unit * 0.4).min(w * 0.55).max(unit * 0.6);
        let number = format!("{:02.0}", s.level.clamp(0.0, MAX_LEVEL));
        p.text(pos2(cell.center().x, cell.bottom()), Align2::CENTER_BOTTOM, number, FontId::proportional(num_h), col);
        let label = if s.mute { format!("{} muted", i + 1) } else { format!("{} {}", i + 1, s.name) };
        let at = pos2(x0 + w * 0.5, r.bottom());
        let c = if s.mute { ARMED } else { TEXT };
        let mut job = egui::text::LayoutJob::simple_singleline(label, small(unit), c);
        job.wrap =
            egui::text::TextWrapping { max_width: w * 0.96, max_rows: 1, break_anywhere: true, ..Default::default() };
        let text = p.layout_job(job);
        p.galley(at - vec2(text.size().x / 2.0, text.size().y), text, c);
    }
    out_meters(p, Rect::from_min_max(pos2(r.left() + w * 4.0, r.top() + name_h), r.max), v, unit);
}

/// The studio look's strips: a bar meter and a fader per track.
fn studio_strips(p: &Painter, r: Rect, v: &MixerView, unit: f32) {
    let r = r.shrink(6.0);
    let name_h = unit * 0.9;
    let w = r.width() / 5.0;
    for (i, s) in v.strips.iter().enumerate() {
        let col = hue(Hue::ALL[i]);
        let x0 = r.left() + w * i as f32;
        let body = Rect::from_min_max(pos2(x0 + w * 0.12, r.top() + name_h), pos2(x0 + w * 0.88, r.bottom() - name_h));
        let m = Rect::from_min_max(body.min, pos2(body.left() + body.width() * 0.32, body.bottom()));
        meter(p, m, s.meter, if s.mute { DIM } else { col });
        let fader = Rect::from_min_max(pos2(body.right() - body.width() * 0.4, body.top()), body.max);
        p.rect_filled(Rect::from_center_size(fader.center(), vec2(3.0, fader.height())), 1.0, KEY);
        let y = fader.bottom() - (s.level / MAX_LEVEL) * fader.height();
        let unity = fader.bottom() - (UNITY_LEVEL / MAX_LEVEL) * fader.height();
        p.line_segment([pos2(fader.left(), unity), pos2(fader.right(), unity)], Stroke::new(1.0, DIM));
        let cap = Rect::from_center_size(pos2(fader.center().x, y), vec2(fader.width(), unit * 0.35));
        p.rect_filled(cap, 2.0, if s.mute { DIM } else { col });
        let pan_y = r.top() + name_h * 0.35;
        let pan_x = x0 + w * 0.5 + s.pan * w * 0.38;
        p.line_segment([pos2(x0 + w * 0.12, pan_y), pos2(x0 + w * 0.88, pan_y)], Stroke::new(1.0, KEY));
        p.circle_filled(pos2(pan_x, pan_y), unit * 0.16, col);
        let label = if s.mute { format!("{} muted", i + 1) } else { format!("{} {}", i + 1, s.name) };
        let at = pos2(x0 + w * 0.5, r.bottom());
        let c = if s.mute { ARMED } else { TEXT };
        let mut job = egui::text::LayoutJob::simple_singleline(label, small(unit), c);
        job.wrap =
            egui::text::TextWrapping { max_width: w * 0.96, max_rows: 1, break_anywhere: true, ..Default::default() };
        let text = p.layout_job(job);
        p.galley(at - vec2(text.size().x / 2.0, text.size().y), text, c);
    }
    out_meters(p, Rect::from_min_max(pos2(r.left() + w * 4.0, r.top() + name_h), r.max), v, unit);
}

/// The needle's swing either side of straight up, in radians.
const SWING: f32 = 0.9;

/// A needle meter: a scale on an arc, red past 0 dB, and a needle from a pivot under it that
/// rests at the left end when the track is silent and swings with its level.
fn needle(p: &Painter, r: Rect, peak: f32, col: Color32, track: usize) {
    let rad = (r.height() * 0.95).min(r.width() * 0.5);
    let pivot = pos2(r.center().x, r.top() + rad * 1.02);
    let at = |frac: f32, len: f32| {
        let a = -SWING + 2.0 * SWING * frac;
        pivot + vec2(a.sin(), -a.cos()) * len
    };
    let zero = meter_frac(1.0);
    let arc = |from: f32, to: f32| (0..=16).map(|k| at(from + (to - from) * k as f32 / 16.0, rad * 0.9)).collect();
    p.add(Shape::line(arc(0.0, zero), Stroke::new(1.0, TEXT.gamma_multiply(0.7))));
    p.add(Shape::line(arc(zero, 1.0), Stroke::new(2.0, WARN)));
    for k in 0..=6 {
        let f = k as f32 / 6.0;
        p.line_segment([at(f, rad * 0.9), at(f, rad * 0.78)], Stroke::new(1.0, TEXT.gamma_multiply(0.6)));
    }
    p.text(
        at(0.5, rad * 0.55),
        Align2::CENTER_CENTER,
        format!("{}", track + 1),
        FontId::proportional((rad * 0.3).max(6.0)),
        DIM,
    );
    let f = meter_frac(peak);
    let c = if peak >= 1.0 { WARN } else { col };
    p.line_segment([pivot, at(f, rad * 0.95)], Stroke::new(1.5, c));
}

fn out_meters(p: &Painter, r: Rect, v: &MixerView, unit: f32) {
    let r = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - unit * 0.9));
    let mw = r.width() * 0.22;
    for (k, peak) in v.out.iter().enumerate() {
        let x = r.left() + r.width() * (0.22 + 0.34 * k as f32);
        meter(p, Rect::from_min_max(pos2(x, r.top()), pos2(x + mw, r.bottom())), *peak, hue(Hue::Green));
    }
    p.text(pos2(r.center().x, r.bottom() + unit * 0.1), Align2::CENTER_TOP, "out L R", small(unit), DIM);
}

fn eq(p: &Painter, r: Rect, v: &MixerView, unit: f32) {
    let r = r.shrink(10.0);
    let x_of = |hz: f32| r.left() + ((hz / 20.0).log10() / 3.0).clamp(0.0, 1.0) * r.width();
    let y_of = |db: f32| r.center().y - db / (EQ_RANGE_DB * 1.25) * r.height() * 0.5;
    p.line_segment([pos2(r.left(), y_of(0.0)), pos2(r.right(), y_of(0.0))], Stroke::new(1.0, DIM));
    let shape = |hz: f32, band: usize| -> f32 {
        let (db, _) = v.eq[band];
        let o = (hz / EQ_HZ[band]).log2();
        match band {
            0 => db / (1.0 + (o * 2.0).exp()),
            2 => db / (1.0 + (-o * 2.0).exp()),
            _ => db * (-o * o * 1.6).exp(),
        }
    };
    let pts: Vec<_> = (0..=120)
        .map(|k| {
            let hz = 20.0 * 1000f32.powf(k as f32 / 120.0);
            pos2(x_of(hz), y_of((0..3).map(|b| shape(hz, b)).sum()))
        })
        .collect();
    p.add(Shape::line(pts, Stroke::new(2.5, TEXT)));
    for (b, hz) in EQ_HZ.iter().enumerate() {
        let (db, on) = v.eq[b];
        let c = if on { hue(Hue::ALL[b]) } else { DIM };
        p.circle_filled(pos2(x_of(*hz), y_of(db)), unit * 0.3, c);
        let label = format!("{:.0} Hz{}", hz, if on { "" } else { " off" });
        p.text(pos2(x_of(*hz), r.bottom()), Align2::CENTER_BOTTOM, label, small(unit), c);
    }
}

fn master(p: &Painter, r: Rect, v: &MixerView, unit: f32) {
    let r = r.shrink(10.0);
    let half = r.width() * 0.5;
    for (k, peak) in v.out.iter().enumerate() {
        let x = r.left() + half * (0.15 + 0.4 * k as f32);
        let m = Rect::from_min_max(pos2(x, r.top()), pos2(x + half * 0.25, r.bottom() - unit));
        meter(p, m, *peak, hue(Hue::ALL[k]));
        let side = if k == 0 { "L" } else { "R" };
        let label = format!("{side} {:.0}", v.out_levels[k]);
        p.text(pos2(m.center().x, r.bottom()), Align2::CENTER_BOTTOM, label, small(unit), TEXT);
    }
    let g = Rect::from_min_max(pos2(r.left() + half * 1.2, r.top()), pos2(r.left() + half * 1.45, r.bottom() - unit));
    p.rect_filled(g, 2.0, KEY);
    let depth = (v.reduction / 24.0).clamp(0.0, 1.0);
    if depth > 0.0 {
        p.rect_filled(Rect::from_min_max(g.min, pos2(g.right(), g.top() + depth * g.height())), 2.0, hue(Hue::Violet));
    }
    let label = if v.drive <= 0.0 { "drive off".into() } else { format!("-{:.1} dB", v.reduction) };
    p.text(pos2(g.center().x, r.bottom()), Align2::CENTER_BOTTOM, label, small(unit), hue(Hue::Violet));
}

fn path(p: &Painter, r: Rect, stages: &[Stage], unit: f32) {
    let r = r.shrink(6.0);
    let chain_h = (r.height() * 0.3).min(unit * 1.6);
    let chain = Rect::from_min_size(r.min, vec2(r.width(), chain_h));
    let n = stages.len() as f32;
    let gap = unit * 0.25;
    let w = (chain.width() - gap * (n - 1.0)) / n;
    let font = FontId::proportional((chain_h * 0.42).min(w * 0.3).max(8.0));
    for (k, s) in stages.iter().enumerate() {
        let cell = Rect::from_min_size(pos2(chain.left() + (w + gap) * k as f32, chain.top()), vec2(w, chain_h));
        let (fill, text) = if s.stops { (WARN, TEXT) } else { (KEY, TEXT) };
        p.rect_filled(cell, 3.0, fill);
        p.text(cell.center(), Align2::CENTER_CENTER, &s.short, font.clone(), text);
    }
    let list = Rect::from_min_max(pos2(r.left(), chain.bottom() + gap * 2.0), r.max);
    let shown: Vec<&Stage> = stages.iter().filter(|s| s.stops).collect();
    let rows: Vec<&Stage> = if shown.is_empty() { stages.iter().collect() } else { shown };
    let h = (list.height() / rows.len().max(1) as f32).min(unit * 1.1);
    let font = FontId::proportional((h * 0.7).min(unit * 0.8));
    for (k, s) in rows.iter().enumerate() {
        let y = list.top() + h * (k as f32 + 0.5);
        let col = if s.stops { WARN } else { DIM };
        let words =
            if s.stops { format!("{}: {} - no sound", s.name, s.value) } else { format!("{}: {}", s.name, s.value) };
        p.text(pos2(list.left(), y), Align2::LEFT_CENTER, words, font.clone(), col);
    }
}
