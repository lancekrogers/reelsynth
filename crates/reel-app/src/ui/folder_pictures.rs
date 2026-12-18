//! The hardware display while the list of sounds is open: the place shown, what LIFT, DROP and
//! SHIFT with T1 do, and over each T key its job.

use super::com_pictures::{line, split};
use super::paint::{ARMED, DIM, KEY, Pen, TEXT, hue};
use crate::panel::Hue;
use crate::panel::folders::FoldersView;
use egui::{Align2, CornerRadius, Rect, pos2, vec2};

/// The height one line needs.
const ROW: f32 = 13.0;

pub fn draw(pen: &mut Pen, r: Rect, v: &FoldersView, unit: f32) {
    let r = r.shrink2(vec2(2.0, 0.0));
    let foot = Rect::from_min_max(pos2(r.left(), r.bottom() - (unit * 2.1).max(24.0)), r.max);
    let room = foot.top() - 2.0 - r.top();
    let small = room < 4.0 * ROW;
    let h = room / if small { 3.0 } else { 4.0 };
    let row = |i: usize| Rect::from_min_size(pos2(r.left(), r.top() + i as f32 * h), vec2(r.width(), h));
    line(pen, row(0), &v.place, unit, hue(Hue::Blue), Align2::LEFT_CENTER);
    if small {
        line(pen, row(1), "LIFT copies, DROP pastes", unit * 0.9, TEXT, Align2::LEFT_CENTER);
        line(pen, row(2), "SHIFT T1: new folder", unit * 0.9, TEXT, Align2::LEFT_CENTER);
    }
    for (i, (key, job)) in v.jobs.iter().enumerate().filter(|_| !small) {
        let (a, b) = split(row(i + 1), 0.36, 4.0);
        line(pen, a, key, unit * 0.9, DIM, Align2::LEFT_CENTER);
        line(pen, b, job, unit * 0.9, TEXT, Align2::LEFT_CENTER);
    }
    let w = foot.width() / 4.0;
    for (i, name) in v.t_names.iter().enumerate() {
        let cell = Rect::from_min_size(pos2(foot.left() + i as f32 * w, foot.top()), vec2(w, foot.height()));
        let asked = v.asked == Some(i);
        if i > 0 {
            let x = cell.left();
            pen.painter.line_segment([pos2(x, cell.top() + 2.0), pos2(x, cell.bottom())], (1.0, KEY));
        }
        if asked {
            pen.painter.rect_filled(cell.shrink(1.0), CornerRadius::same(3), ARMED);
        }
        let said = if asked { "press again" } else { name };
        let ink = if asked { super::paint::DARK_TEXT } else { TEXT };
        pen.text(cell.shrink2(vec2(2.0, 0.0)), said, unit * 0.8, ink, Align2::CENTER_CENTER, 2);
    }
}
