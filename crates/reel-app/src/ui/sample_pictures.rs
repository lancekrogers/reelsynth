//! The samplers' pictures: the recording's outline with its points, and the level while
//! sampling.

use super::paint::{ARMED, DIM, KEY, TEXT, WARN, hue};
use crate::panel::WaveView;
use egui::{Align2, FontId, Painter, Rect, Stroke, pos2, vec2};

pub fn draw(p: &Painter, r: Rect, w: &WaveView, unit: f32) {
    let r = r.shrink(6.0);
    let font = FontId::proportional(unit);
    if !w.empty.is_empty() {
        p.text(r.center(), Align2::CENTER_CENTER, &w.empty, FontId::proportional(unit * 1.3), DIM);
        return;
    }
    let (wave, meter) = match w.meter {
        Some(_) => {
            let m = Rect::from_min_max(pos2(r.right() - (r.width() * 0.08).max(18.0), r.top()), r.max);
            (Rect::from_min_max(r.min, pos2(m.left() - 8.0, r.bottom())), Some(m))
        }
        None => (r, None),
    };
    let span = (w.window.1 - w.window.0).max(1e-6);
    let x = |f: f32| wave.left() + ((f - w.window.0) / span).clamp(0.0, 1.0) * wave.width();
    let shown = |f: f32| f >= w.window.0 && f <= w.window.1;
    for (a, b) in &w.others {
        let band = Rect::from_min_max(pos2(x(*a), wave.top()), pos2(x(*b).max(x(*a) + 1.0), wave.bottom()));
        p.rect_filled(band, 0.0, KEY.gamma_multiply(0.6));
    }
    if let Some((a, b)) = w.shade {
        let band = Rect::from_min_max(pos2(x(a), wave.top()), pos2(x(b).max(x(a) + 1.0), wave.bottom()));
        p.rect_filled(band, 0.0, KEY);
    }
    let mid = wave.center().y;
    p.line_segment([pos2(wave.left(), mid), pos2(wave.right(), mid)], Stroke::new(1.0, DIM.gamma_multiply(0.5)));
    let n = w.peaks.len().max(1) as f32;
    let col = if w.meter.is_some_and(|m| m.2) { WARN } else { TEXT };
    for (i, v) in w.peaks.iter().enumerate() {
        let px = wave.left() + (i as f32 + 0.5) / n * wave.width();
        let h = v.sqrt() * wave.height() * 0.48;
        p.line_segment([pos2(px, mid - h.max(0.5)), pos2(px, mid + h.max(0.5))], Stroke::new(1.5, col));
    }
    let flag = (wave.height() / 6.0).clamp(6.0, 12.0);
    for (i, (f, h)) in w.markers.iter().enumerate() {
        if shown(*f) {
            let mx = x(*f);
            p.line_segment([pos2(mx, wave.top()), pos2(mx, wave.bottom())], Stroke::new(2.0, hue(*h)));
            let y = wave.top() + flag * (0.5 + 1.1 * i as f32);
            let side = if *f > w.window.0 + 0.5 * span { -0.5 } else { 0.5 };
            let at = pos2(mx + side * flag, y);
            p.rect_filled(Rect::from_center_size(at, vec2(flag, flag)), 2.0, hue(*h));
        }
    }
    if !w.label.is_empty() {
        let galley = p.layout_no_wrap(w.label.clone(), font, TEXT);
        let at = pos2(wave.left() + 4.0, wave.bottom() - galley.size().y - 2.0);
        p.rect_filled(Rect::from_min_size(at, galley.size()).expand(2.0), 3.0, super::paint::SCREEN);
        p.galley(at, galley, TEXT);
    }
    if let (Some(m), Some((level, threshold, recording))) = (meter, w.meter) {
        p.rect_filled(m, 3.0, KEY);
        let y = |v: f32| m.bottom() - v.clamp(0.0, 1.0).sqrt() * m.height();
        let fill = if level >= 1.0 {
            WARN
        } else if recording {
            ARMED
        } else {
            hue(crate::panel::Hue::Green)
        };
        p.rect_filled(Rect::from_min_max(pos2(m.left(), y(level)), m.max), 3.0, fill);
        if threshold > 0.0 {
            let ty = y(threshold);
            p.line_segment([pos2(m.left() - 4.0, ty), pos2(m.right() + 4.0, ty)], Stroke::new(2.0, TEXT));
        }
    }
}
