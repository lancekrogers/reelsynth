//! LEARN on screen: the first launch's offer (above the panel in the hardware layout, over the
//! display otherwise), the lesson's Back, Skip step
//! and Quit beside the coach line, and the pulse around encoders a step needs.

use egui::{Align2, Color32, CornerRadius, Rect, Stroke, pos2, vec2};

use super::layout::Layout;
use super::paint::{DARK_TEXT, Pen, SCREEN, TEXT};
use crate::panel::View;
use crate::panel::learn::Nav;

const CARD: Color32 = Color32::from_rgb(28, 58, 96);
const BUTTON: Color32 = Color32::from_rgb(236, 238, 242);
const EDGE: Color32 = Color32::from_rgb(120, 170, 230);

pub fn lesson(v: &View) -> bool {
    v.learn.iter().any(|(n, _)| *n == Nav::Quit)
}

/// The part of the coach line the lesson's buttons take.
pub fn strip(l: &Layout, v: &View) -> Option<Rect> {
    if !lesson(v) {
        return None;
    }
    let c = l.coach;
    let w = (c.width() * 0.3).min(l.unit * 18.0);
    Some(Rect::from_min_max(pos2(c.right() - w, c.top()), c.max).shrink(3.0))
}

/// The coach line less the lesson's buttons.
pub fn coach_rect(l: &Layout, v: &View) -> Rect {
    let mut c = l.coach;
    if let Some(s) = strip(l, v) {
        c.max.x = s.left() - 4.0;
    }
    c
}

fn offer_card(l: &Layout) -> Rect {
    if l.grid() { l.notice } else { l.display.shrink(l.unit * 0.4) }
}

/// The offer's buttons: a row on the right of the strip above the panel, or along the bottom
/// of the card on the display.
fn offer_row(l: &Layout) -> Rect {
    let c = offer_card(l);
    if l.grid() {
        let h = (c.height() - 12.0).min(l.unit * 3.2);
        let w = (c.width() * 0.45).min(l.unit * 30.0);
        return Rect::from_min_max(
            pos2(c.right() - 8.0 - w, c.center().y - h / 2.0),
            pos2(c.right() - 8.0, c.center().y + h / 2.0),
        );
    }
    let h = (c.height() * 0.3).min(l.unit * 3.2);
    Rect::from_min_max(pos2(c.left() + 8.0, c.bottom() - h - 8.0), pos2(c.right() - 8.0, c.bottom() - 8.0))
}

/// Each LEARN button with its words and where it is.
pub fn buttons(l: &Layout, v: &View) -> Vec<(Nav, &'static str, Rect)> {
    if v.learn.is_empty() || v.list.is_some() || v.naming.is_some() {
        return Vec::new();
    }
    let row = match strip(l, v) {
        Some(s) => s,
        None => offer_row(l),
    };
    let n = v.learn.len() as f32;
    let gap = 6.0;
    let w = (row.width() - gap * (n - 1.0)) / n;
    v.learn
        .iter()
        .enumerate()
        .map(|(i, (nav, words))| {
            let x = row.left() + i as f32 * (w + gap);
            (*nav, *words, Rect::from_min_size(pos2(x, row.top()), vec2(w, row.height())))
        })
        .collect()
}

/// Where the LEARN button `nav` is, if it shows.
pub fn button(l: &Layout, v: &View, nav: Nav) -> Option<Rect> {
    buttons(l, v).into_iter().find(|(n, _, _)| *n == nav).map(|(_, _, r)| r)
}

pub fn at(l: &Layout, v: &View, p: egui::Pos2) -> Option<Nav> {
    buttons(l, v).into_iter().find(|(_, _, r)| r.contains(p)).map(|(n, _, _)| n)
}

pub fn draw(pen: &mut Pen, l: &Layout, v: &View) {
    for (i, r) in l.encoders.iter().enumerate() {
        if v.pulse.contains(&crate::panel::Control::Encoder(i)) {
            super::banner::pulse_rect(pen.painter, *r, v.time);
        }
    }
    let bs = buttons(l, v);
    if bs.is_empty() {
        return;
    }
    if !lesson(v) {
        let c = offer_card(l);
        pen.painter.rect(c, CornerRadius::same(8), CARD, Stroke::new(2.0, EDGE), egui::StrokeKind::Inside);
        let row = bs[0].2.union(bs[bs.len() - 1].2);
        let words = if l.grid() {
            Rect::from_min_max(c.min + vec2(12.0, 6.0), pos2(row.left() - 12.0, c.bottom() - 6.0))
        } else {
            Rect::from_min_max(c.min + vec2(12.0, 8.0), pos2(c.right() - 12.0, row.top() - 6.0))
        };
        let title = "New here? Learn the panel";
        let say = "Eight short lessons on a practice tape: your own tapes and sounds stay as they are";
        if words.height() < l.unit * 3.5 {
            pen.text(words, title, l.unit * 1.6, TEXT, Align2::LEFT_CENTER, 1);
        } else {
            let (top, sub) = words.split_top_bottom_at_fraction(0.45);
            pen.text(top, title, l.unit * 1.6, TEXT, Align2::LEFT_CENTER, 2);
            pen.text(sub, say, l.unit, TEXT, Align2::LEFT_TOP, 3);
        }
    } else if let Some(s) = strip(l, v) {
        pen.painter.rect_filled(s.expand(3.0), CornerRadius::same(6), SCREEN);
    }
    for (_, words, r) in bs {
        pen.button(r, words, BUTTON, DARK_TEXT, l.unit * 0.9);
    }
}
