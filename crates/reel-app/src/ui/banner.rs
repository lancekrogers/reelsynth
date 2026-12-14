//! Large words over the display about the tape, and the pulsing ring round the key to press
//! next.

use super::paint::{Pen, SCREEN, TEXT};
use crate::panel::record::{Banner, Tone};
use egui::{Align2, Color32, CornerRadius, Painter, Rect, Stroke, StrokeKind, pos2, vec2};

pub const REC_RED: Color32 = Color32::from_rgb(232, 52, 40);
pub const PULSE: Color32 = Color32::from_rgb(255, 170, 40);
const AMBER: Color32 = Color32::from_rgb(250, 196, 60);
const INFO: Color32 = Color32::from_rgb(40, 46, 58);

fn beat(time: f64) -> f32 {
    0.5 + 0.5 * (time * std::f64::consts::TAU * 1.2).sin() as f32
}

fn colours(t: Tone) -> (Color32, Color32) {
    match t {
        Tone::Rec => (REC_RED, Color32::WHITE),
        Tone::Armed => (AMBER, Color32::from_rgb(20, 20, 22)),
        Tone::Info => (INFO, TEXT),
        Tone::Warn => (Color32::from_rgb(120, 30, 24), Color32::WHITE),
    }
}

pub fn draw(pen: &mut Pen, inner: Rect, b: &Banner, unit: f32, time: f64) {
    let (fill, ink) = colours(b.tone);
    if b.big {
        let box_ = inner.shrink2(vec2(inner.width() * 0.04, inner.height() * 0.08));
        pen.painter.rect_filled(inner.expand(2.0), CornerRadius::same(6), SCREEN);
        pen.painter.rect(box_, CornerRadius::same(8), fill, Stroke::new(2.0, ink), StrokeKind::Inside);
        let pad = box_.shrink2(vec2(8.0, 4.0));
        let parts = |k: f32| {
            let split = pad.top() + pad.height() * k;
            (
                Rect::from_min_max(pad.min, pos2(pad.right(), split)),
                Rect::from_min_max(pos2(pad.left(), split), pad.max),
            )
        };
        let (wide, tight) = (parts(0.5), parts(0.32));
        let (title, sub, rows) = if pen.fits(wide.1, &b.sub, 3) {
            (wide.0, Some(wide.1), 1)
        } else if pen.fits(tight.1, &b.sub, 5) {
            (tight.0, Some(tight.1), 1)
        } else {
            (pad, None, 2)
        };
        pen.text(title, &b.title, (unit * 2.6).min(title.height()), ink, Align2::CENTER_CENTER, rows);
        if let Some(sub) = sub {
            pen.text(sub, &b.sub, unit * 0.95, ink, Align2::CENTER_CENTER, 5);
        }
        return;
    }
    let h = if b.slim { (unit * 1.6).min(inner.height() * 0.3) } else { (unit * 3.0).min(inner.height() * 0.5) };
    let band = Rect::from_min_size(inner.min, vec2(inner.width(), h));
    pen.painter.rect_filled(band, CornerRadius::same(6), fill);
    let mut pad = band.shrink2(vec2(8.0, 2.0));
    if b.tone == Tone::Rec {
        let r = h * 0.22;
        let c = pos2(pad.left() + r, if b.slim { band.center().y } else { pad.top() + h * 0.3 });
        pen.painter.circle_filled(c, r, Color32::WHITE.gamma_multiply(0.5 + 0.5 * beat(time)));
        pad.min.x += 2.0 * r + 6.0;
    }
    let split = pad.top() + pad.height() * 0.55;
    let title = Rect::from_min_max(pad.min, pos2(pad.right(), split));
    let sub = Rect::from_min_max(pos2(pad.left(), split), pad.max);
    if b.slim {
        pen.text(pad, &b.title, unit * 1.2, ink, Align2::LEFT_CENTER, 1);
    } else if pen.fits(sub, &b.sub, 2) {
        pen.text(title, &b.title, unit * 1.4, ink, Align2::LEFT_CENTER, 1);
        pen.text(sub, &b.sub, unit * 0.85, ink, Align2::LEFT_CENTER, 2);
    } else {
        pen.text(pad, &b.title, unit * 1.4, ink, Align2::LEFT_CENTER, 2);
    }
}

#[cfg(not(feature = "release"))]
/// A ring round a round key, brighter and darker with the beat but always there.
pub fn pulse_ring(p: &Painter, centre: egui::Pos2, rad: f32, time: f64) {
    let k = beat(time);
    p.circle_stroke(centre, rad + 3.0 + 2.0 * k, Stroke::new(3.0 + 2.0 * k, PULSE.gamma_multiply(0.55 + 0.45 * k)));
}

pub fn pulse_rect(p: &Painter, r: Rect, time: f64) {
    let k = beat(time);
    let s = Stroke::new(3.0 + 2.0 * k, PULSE.gamma_multiply(0.55 + 0.45 * k));
    p.rect_stroke(r.expand(1.0), CornerRadius::same(7), s, StrokeKind::Outside);
}
