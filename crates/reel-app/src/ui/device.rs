//! The hardware look: light keys with drawn icons on an aluminium body, the speaker, the volume
//! knob and the colour encoders. On the grid every key sits where the hardware has it; in
//! portrait the same keys follow the studio arrangement.

use super::layout::Layout;
use super::paint::{Pen, SCREEN, TEXT, hue};
use crate::panel::{Control, Hue, Light, Mode, View, note_name};
use egui::{Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use std::f32::consts::PI;

pub const DESK: Color32 = Color32::from_rgb(40, 41, 44);
const FRAME: Color32 = Color32::from_rgb(200, 201, 203);
const FRAME_EDGE: Color32 = Color32::from_rgb(169, 170, 173);
const TILE: Color32 = Color32::from_rgb(230, 228, 224);
const CAP: Color32 = Color32::from_rgb(242, 241, 238);
const RIM: Color32 = Color32::from_rgb(206, 204, 199);
const INK: Color32 = Color32::from_rgb(74, 74, 74);
const FAINT: Color32 = Color32::from_rgb(160, 160, 160);
const LIT: Color32 = Color32::from_rgb(255, 226, 186);
const RED: Color32 = Color32::from_rgb(240, 74, 35);
const BLACK: Color32 = Color32::from_rgb(21, 21, 21);
const STRIP: Color32 = Color32::from_rgb(52, 54, 58);

/// The encoders' caps, left to right.
const CAPS: [Color32; 4] = [
    Color32::from_rgb(34, 48, 90),
    Color32::from_rgb(178, 145, 95),
    Color32::from_rgb(156, 156, 156),
    Color32::from_rgb(226, 90, 43),
];

/// The legends of keys 1-8 in tape and mixer mode: the tape's tricks.
const TRICKS: [&str; 8] = ["IN", "OUT", "LOOP", "BREAK", "REV", "CHOP", "M1", "M2"];

fn line(p: &Painter, pts: Vec<Pos2>, w: f32, c: Color32) {
    p.add(Shape::line(pts, Stroke::new(w, c)));
}

/// The cell size the keys are drawn at: the grid's, or the smaller side of a key.
fn cell(l: &Layout, r: Rect) -> f32 {
    if l.grid() { l.keyboard.height() / 3.0 } else { r.width().min(r.height()) }
}

pub fn draw(pen: &mut Pen, l: &Layout, v: &View, badge: Option<&str>) {
    pen.painter.rect_filled(l.screen, CornerRadius::ZERO, DESK);
    if l.grid() {
        body(pen, l, v);
    }
    top(pen, l, v, badge);
    if let Some(b) = v.banner.as_ref().filter(|_| l.grid()) {
        let n = l.notice;
        let at =
            if b.big { n } else { Rect::from_min_max(pos2(n.left(), (n.bottom() - l.unit * 6.0).max(n.top())), n.max) };
        super::banner::draw(pen, at, b, l.unit, v.time);
    }
    for (c, r) in l.controls() {
        key(pen, l, v, c, r);
    }
    super::draw::display(pen, l, v);
    for (i, r) in l.encoders.iter().enumerate() {
        encoder(pen, l, *r, v, i);
    }
    keyboard(pen, l, v);
    if let Some(help) = v.help.as_ref().filter(|_| l.grid()) {
        help_boxes(pen, l, v, help);
    }
}

/// Each encoder's job, over the encoder and up into the strip above it.
fn help_boxes(pen: &mut Pen, l: &Layout, v: &View, help: &[String; 4]) {
    for (i, text) in help.iter().enumerate() {
        let e = l.encoders[i];
        let r = Rect::from_min_max(pos2(e.left() + 2.0, l.coach.top()), pos2(e.right() - 2.0, e.bottom()));
        pen.painter.rect(
            r,
            CornerRadius::same(6),
            Color32::from_rgb(52, 54, 58),
            Stroke::new(2.0, CAPS[i]),
            egui::StrokeKind::Inside,
        );
        let body = r.shrink2(vec2(8.0, 6.0));
        let name = &v.encoders[i].name;
        let said = if name.is_empty() { text.clone() } else { format!("{name}: {text}") };
        pen.text(body, &said, l.unit, TEXT, Align2::LEFT_TOP, 8);
    }
}

fn body(pen: &mut Pen, l: &Layout, v: &View) {
    let p = pen.painter;
    let s = cell(l, l.keyboard);
    p.rect(l.body, CornerRadius::same((s * 0.3) as u8), FRAME, Stroke::new(2.0, FRAME_EDGE), egui::StrokeKind::Inside);
    let grid = Rect::from_min_max(l.speaker.min, l.keyboard.max);
    p.rect_filled(grid, CornerRadius::same((s * 0.12) as u8), Color32::from_rgb(185, 184, 181));
    let strip_left = grid.right() + s * 0.25;
    let meter = Rect::from_min_max(
        pos2(strip_left + s * 0.3, grid.top() + s * 1.2),
        pos2(strip_left + s * 0.42, grid.bottom() - s * 1.6),
    );
    p.rect_filled(meter, CornerRadius::same(3), Color32::from_rgb(90, 92, 96));
    let lit = (v.level * 2.0).clamp(0.0, 1.0) * meter.height();
    if v.audio_ok && lit > 0.5 {
        let bar = Rect::from_min_max(pos2(meter.left(), meter.bottom() - lit), meter.max);
        p.rect_filled(bar, CornerRadius::same(3), hue(Hue::Blue));
    }
    for i in 0..=10 {
        let y = meter.bottom() - meter.height() * i as f32 / 10.0;
        line(p, vec![pos2(meter.right() + 3.0, y), pos2(meter.right() + s * 0.12, y)], 1.0, FRAME_EDGE);
    }
    p.circle_filled(pos2(strip_left + s * 0.36, grid.top() + s * 0.5), s * 0.05, Color32::from_rgb(60, 60, 62));
    tile(p, l.speaker, s);
    let g = l.speaker.shrink(s * 0.28);
    let (cols, rows) = (13, 13);
    for y in 0..rows {
        for x in 0..cols {
            let at = pos2(
                g.left() + g.width() * x as f32 / (cols - 1) as f32,
                g.top() + g.height() * y as f32 / (rows - 1) as f32,
            );
            let corner = (x == 0 || x == cols - 1) && (y == 0 || y == rows - 1);
            if !corner {
                p.circle_filled(at, s * 0.03, Color32::from_rgb(120, 120, 120));
            }
        }
    }
    let knob = l.volume.union(l.menu);
    tile(p, knob, s);
    let c = l.volume.center();
    p.circle_filled(c, s * 0.3, RIM);
    p.circle_filled(c, s * 0.25, CAP);
    let a = 0.75 * PI + 1.5 * PI * v.volume.clamp(0.0, 1.0);
    line(p, vec![c + vec2(a.cos(), a.sin()) * s * 0.08, c + vec2(a.cos(), a.sin()) * s * 0.22], 2.0, INK);
}

fn tile(p: &Painter, r: Rect, s: f32) {
    p.rect_filled(r.shrink(s * 0.03), CornerRadius::same((s * 0.12) as u8), TILE);
}

fn top(pen: &mut Pen, l: &Layout, v: &View, badge: Option<&str>) {
    let u = l.unit;
    let mut c = super::learn::coach_rect(l, v);
    if let Some(text) = badge {
        let w = (c.width() * 0.35).min(u * 16.0);
        let r = Rect::from_min_max(pos2(c.right() - w, c.top()), c.max);
        c.max.x = r.left() - 6.0;
        pen.painter.rect_filled(r, CornerRadius::same(6), SCREEN);
        pen.text(r.shrink2(vec2(8.0, 2.0)), text, u * 0.85, FAINT, Align2::RIGHT_CENTER, 2);
    }
    pen.painter.rect_filled(c, CornerRadius::same(8), STRIP);
    let inner = c.shrink2(vec2(12.0, 6.0));
    if l.grid() && super::learn::lesson(v) {
        pen.text(inner, &v.coach, u * 1.1, TEXT, Align2::LEFT_CENTER, 3);
    } else if l.grid() {
        let half = inner.top() + inner.height() * 0.5;
        let coach = Rect::from_min_max(inner.min, pos2(inner.right(), half - 2.0));
        let status = Rect::from_min_max(pos2(inner.left(), half + 2.0), inner.max);
        pen.text(coach, &v.coach, u * 1.1, TEXT, Align2::LEFT_CENTER, 3);
        let warn = v.status.starts_with("No sound") || v.status.starts_with("Cannot");
        let colour = if warn { RED } else { Color32::from_rgb(196, 200, 206) };
        pen.text(status, &v.status, u, colour, Align2::LEFT_CENTER, 3);
    } else {
        let said = v.coach_for(false, !l.list_keys.is_positive());
        pen.text(inner, said, u * 1.1, TEXT, Align2::LEFT_CENTER, 3);
    }
    pen.painter.rect_filled(l.readout, CornerRadius::same(8), SCREEN);
    if !l.grid() {
        let r = l.readout.shrink2(vec2(8.0, 1.0));
        let rows = if r.height() > u * 2.5 { 2 } else { 1 };
        pen.text(r, &v.readout, u * 0.95, TEXT, Align2::LEFT_CENTER, rows);
        return;
    }
    let r = l.readout.shrink2(vec2(10.0, 6.0));
    let half = r.top() + r.height() * 0.5;
    let name = super::draw::display_name(v);
    pen.text(Rect::from_min_max(r.min, pos2(r.right(), half - 2.0)), &name, u, TEXT, Align2::LEFT_CENTER, 2);
    let readout = Rect::from_min_max(pos2(r.left(), half + 2.0), r.max);
    pen.text(readout, &v.readout, u * 0.95, FAINT, Align2::LEFT_CENTER, 2);
}

fn key(pen: &mut Pen, l: &Layout, v: &View, c: Control, r: Rect) {
    let s = cell(l, r);
    let p = pen.painter;
    if c != Control::Menu || !l.grid() {
        tile(p, r, s);
    }
    let light = match c {
        Control::Mode(Mode::Tape) if v.tape_combo => Light::Armed,
        _ => v.light(c),
    };
    let centre = r.center();
    let rad = if c == Control::Menu && l.grid() { s * 0.2 } else { s * 0.34 };
    let (cap, ink) = match light {
        Light::Lit => (LIT, INK),
        Light::Armed => (Color32::from_rgb(255, 196, 170), INK),
        Light::Dim => (CAP, FAINT),
        Light::Off => (CAP, INK),
    };
    if c == Control::Menu && l.grid() {
        let sq = Rect::from_center_size(centre, vec2(rad * 2.0, rad * 2.0));
        p.rect(sq, CornerRadius::same(3), cap, Stroke::new(1.5, RIM), egui::StrokeKind::Inside);
    } else {
        p.circle(centre, rad, cap, Stroke::new(1.5, RIM));
    }
    if v.pulse.contains(&c) {
        super::banner::pulse_ring(p, centre, rad, v.time);
    }
    let d = rad * 0.55;
    let w = (s * 0.035).max(1.5);
    icon(pen, l, v, c, centre, d, w, ink);
    let worded = matches!(c, Control::OctaveDown | Control::OctaveUp | Control::Shift | Control::Output);
    if (v.help.is_some() || !l.grid()) && !worded {
        let name = Rect::from_min_max(pos2(r.left() + 2.0, r.bottom() - l.unit * 1.2), r.max - vec2(2.0, 1.0));
        pen.text(name, &c.label(), l.unit * 0.7, INK, Align2::CENTER_BOTTOM, 1);
    }
}

#[allow(clippy::too_many_arguments)]
fn icon(pen: &mut Pen, l: &Layout, v: &View, c: Control, o: Pos2, d: f32, w: f32, ink: Color32) {
    let p = pen.painter;
    let at = |x: f32, y: f32| o + vec2(x * d, y * d);
    match c {
        Control::Mode(Mode::Synth) => {
            let pts =
                (0..=24).map(|i| i as f32 / 24.0).map(|t| at(-1.0 + 2.0 * t, -0.5 * (t * 2.0 * PI).sin())).collect();
            line(p, pts, w, ink);
        }
        Control::Mode(Mode::Drum) => {
            p.circle_stroke(at(0.0, 0.2), d * 0.6, Stroke::new(w, ink));
            line(p, vec![at(0.35, -0.2), at(0.9, -0.9)], w, ink);
        }
        Control::Mode(Mode::Tape) => reels(p, o, d, w, ink),
        Control::Mode(Mode::Mixer) => {
            for (i, h) in [0.9f32, 0.4, 1.3, 0.7].into_iter().enumerate() {
                let x = -0.75 + 0.5 * i as f32;
                line(p, vec![at(x, 0.8), at(x, 0.8 - h)], w * 1.4, ink);
            }
        }
        Control::T(i) => {
            numeral(pen, o - vec2(0.0, d * 0.25), d, &(i + 1).to_string(), ink);
            let bar = Rect::from_center_size(o + vec2(0.0, d * 1.05), vec2(d * 1.3, (d * 0.22).max(3.0)));
            pen.painter.rect_filled(bar, CornerRadius::same(2), hue(Hue::ALL[i.min(3)]));
            pen.painter.rect_stroke(bar, CornerRadius::same(2), Stroke::new(1.0, FAINT), egui::StrokeKind::Outside);
        }
        Control::Sound(i) => {
            let small = (d * 0.6).max(10.0);
            let big = (d * 1.1).max(12.0);
            let top = Rect::from_center_size(o - vec2(0.0, small * 0.5), vec2(d * 3.0, big * 1.2));
            pen.text(top, &(i + 1).to_string(), big, ink, Align2::CENTER_CENTER, 1);
            let r = Rect::from_center_size(o + vec2(0.0, big * 0.55), vec2(d * 4.4, small * 1.25));
            let legend = if matches!(v.mode, Mode::Tape | Mode::Mixer) { ink } else { FAINT };
            pen.text(r, TRICKS[i.min(7)], small, legend, Align2::CENTER_CENTER, 1);
        }
        Control::Seq => {
            for (x, y) in [(-0.8, -0.5), (-0.2, 0.4), (0.3, -0.7), (0.7, 0.2), (0.0, -0.1), (-0.6, 0.8)] {
                p.circle_filled(at(x, y), d * 0.14, ink);
            }
        }
        Control::Lift | Control::Drop => {
            line(p, vec![at(-0.9, 0.3), at(-0.9, 0.9), at(0.9, 0.9), at(0.9, 0.3)], w, ink);
            let (from, to) = if c == Control::Lift { (0.5, -0.9) } else { (-0.9, 0.5) };
            line(p, vec![at(0.0, from), at(0.0, to)], w, ink);
            let tip = if c == Control::Lift { -0.9 } else { 0.5 };
            let back = if c == Control::Lift { -0.45 } else { 0.05 };
            line(p, vec![at(-0.4, back), at(0.0, tip), at(0.4, back)], w, ink);
        }
        Control::Split => {
            p.circle_stroke(at(-0.55, 0.6), d * 0.3, Stroke::new(w, ink));
            p.circle_stroke(at(0.55, 0.6), d * 0.3, Stroke::new(w, ink));
            line(p, vec![at(-0.35, 0.35), at(0.5, -0.9)], w, ink);
            line(p, vec![at(0.35, 0.35), at(-0.5, -0.9)], w, ink);
        }
        Control::Rec => {
            p.circle_filled(o, d * 0.75, RED);
        }
        Control::Play => {
            p.add(Shape::convex_polygon(vec![at(-0.55, -0.75), at(0.8, 0.0), at(-0.55, 0.75)], ink, Stroke::NONE));
        }
        Control::Stop => {
            p.rect_filled(Rect::from_center_size(o, vec2(d * 1.3, d * 1.3)), CornerRadius::ZERO, ink);
        }
        Control::OctaveDown | Control::OctaveUp => {
            let k = if c == Control::OctaveUp { 1.0 } else { -1.0 };
            let y = -0.45;
            line(p, vec![at(-0.7 * k, y), at(0.7 * k, y)], w, ink);
            line(p, vec![at(0.25 * k, y - 0.45), at(0.7 * k, y), at(0.25 * k, y + 0.45)], w, ink);
            let small = (d * 0.6).max(10.0);
            let r = Rect::from_center_size(at(0.0, 0.75), vec2(d * 4.4, small * 1.25));
            pen.text(r, &v.oct_labels[usize::from(c == Control::OctaveUp)], small, ink, Align2::CENTER_CENTER, 1);
        }
        Control::Shift => {
            let r = Rect::from_center_size(o, vec2(d * 2.6, d * 1.4));
            pen.text(r, "shift", l.unit * 0.8, ink, Align2::CENTER_CENTER, 1);
        }
        Control::Help => {
            let b = Rect::from_center_size(at(0.0, -0.15), vec2(d * 1.8, d * 1.2));
            p.rect_stroke(b, CornerRadius::same((d * 0.4) as u8), Stroke::new(w, ink), egui::StrokeKind::Middle);
            line(p, vec![at(-0.3, 0.45), at(-0.55, 0.95), at(0.1, 0.45)], w, ink);
        }
        Control::Tempo => {
            line(p, vec![at(-0.6, 0.9), at(-0.25, -0.9), at(0.25, -0.9), at(0.6, 0.9), at(-0.6, 0.9)], w, ink);
            line(p, vec![at(0.0, 0.6), at(0.55, -0.5)], w, ink);
        }
        Control::Sample => {
            let m = Rect::from_center_size(at(0.0, -0.35), vec2(d * 0.7, d * 1.1));
            p.rect_filled(m, CornerRadius::same((d * 0.35) as u8), RED);
            let arc = (0..=12).map(|i| PI * i as f32 / 12.0).map(|a| at(0.6 * a.cos(), -0.2 + 0.6 * a.sin())).collect();
            line(p, arc, w, RED);
            line(p, vec![at(0.0, 0.4), at(0.0, 0.9)], w, RED);
        }
        Control::Output => {
            p.circle_stroke(at(0.0, -0.15), d * 0.7, Stroke::new(w, ink));
            p.circle_filled(at(0.0, -0.15), d * 0.2, ink);
            let r = Rect::from_center_size(at(0.0, 1.25), vec2(d * 3.0, (l.unit * 0.8).max(13.0)));
            pen.text(r, "COM", l.unit * 0.55, ink, Align2::CENTER_CENTER, 1);
        }
        Control::Menu => {
            for y in [-0.45, 0.0, 0.45] {
                line(p, vec![at(-0.55, y), at(0.55, y)], w * 0.8, ink);
            }
        }
        _ => {
            let r = Rect::from_center_size(o, vec2(d * 3.0, d * 1.6));
            pen.text(r, &c.label(), l.unit * 0.75, ink, Align2::CENTER_CENTER, 1);
        }
    }
}

fn reels(p: &Painter, o: Pos2, d: f32, w: f32, ink: Color32) {
    let (a, b) = (o + vec2(-0.5 * d, -0.1 * d), o + vec2(0.5 * d, -0.1 * d));
    p.circle_stroke(a, d * 0.4, Stroke::new(w, ink));
    p.circle_stroke(b, d * 0.4, Stroke::new(w, ink));
    line(p, vec![a + vec2(0.0, d * 0.4), o + vec2(0.0, d * 0.75), b + vec2(0.0, d * 0.4)], w, ink);
}

fn numeral(pen: &mut Pen, o: Pos2, d: f32, text: &str, ink: Color32) {
    let r = Rect::from_center_size(o, vec2(d * 2.0, d * 2.0));
    pen.text(r, text, (d * 1.7).max(10.0), ink, Align2::CENTER_CENTER, 1);
}

fn encoder(pen: &mut Pen, l: &Layout, r: Rect, v: &View, i: usize) {
    let e = &v.encoders[i];
    let s = r.width().min(r.height());
    let p = pen.painter;
    tile(p, r, s / 2.0);
    let u = l.unit;
    if let Some(help) = v.help.as_ref().filter(|_| !l.grid()) {
        let inner = r.shrink(6.0);
        let name = Rect::from_min_size(inner.min, vec2(inner.width(), u * 1.3));
        pen.text(name, &e.name, u, INK, Align2::LEFT_TOP, 1);
        let body = Rect::from_min_max(pos2(inner.left(), name.bottom() + 2.0), inner.max);
        pen.text(body, &help[i], u * 0.9, INK, Align2::LEFT_TOP, 6);
        return;
    }
    let text_h = u * 2.5;
    let c = pos2(r.center().x, r.top() + (r.height() - text_h) * 0.5 + s * 0.02);
    let ring = (r.height() - text_h) * 0.4;
    p.circle_stroke(c, ring, Stroke::new(1.5, RIM));
    let colour = if e.dead { FAINT } else { CAPS[i.min(3)] };
    let (a0, a1) = (0.75 * PI, 2.25 * PI);
    if !e.dead && e.position > 0.005 {
        let to = a0 + (a1 - a0) * e.position.clamp(0.0, 1.0);
        let n = 40;
        let pts = (0..=n).map(|k| a0 + (to - a0) * k as f32 / n as f32).map(|a| c + vec2(a.cos(), a.sin()) * ring);
        line(p, pts.collect(), (s * 0.03).max(2.0), colour);
    }
    p.circle_filled(c, ring * 0.58, Color32::from_rgb(250, 250, 248));
    p.circle_stroke(c, ring * 0.58, Stroke::new(1.0, RIM));
    p.circle_filled(c, ring * 0.36, colour);
    let a = a0 + (a1 - a0) * e.position.clamp(0.0, 1.0);
    line(p, vec![c + vec2(a.cos(), a.sin()) * ring * 0.4, c + vec2(a.cos(), a.sin()) * ring * 0.56], 2.0, INK);
    let text =
        Rect::from_min_max(pos2(r.left() + s * 0.02, r.bottom() - text_h - s * 0.03), r.max - vec2(s * 0.02, s * 0.03));
    let label = if e.value.is_empty() { e.name.clone() } else { format!("{} {}", e.name, e.value) };
    pen.text(text, &label, (u * 0.8).max(10.0), if e.dead { FAINT } else { INK }, Align2::CENTER_CENTER, 2);
}

fn keyboard(pen: &mut Pen, l: &Layout, v: &View) {
    let keys = l.keys();
    let p = pen.painter;
    for black in [false, true] {
        for (k, r, b) in keys.iter().rev().filter(|(_, _, b)| *b == black) {
            let s = if l.grid() { r.width() } else { r.width().min(l.keyboard.height() / 3.0) };
            let held = v.held.contains(&((v.base_note + k).clamp(0, 127) as u8));
            if *b {
                let c = if l.grid() { r.center() } else { pos2(r.center().x, r.top() + r.height() * 0.45) };
                let rad = if l.grid() { s * 0.28 } else { (r.width() * 0.45).min(r.height() * 0.3) };
                p.circle_filled(c, rad, if held { hue(Hue::Blue) } else { BLACK });
                continue;
            }
            let col = if l.grid() {
                tile(p, Rect::from_min_size(r.min, vec2(s, s)), s);
                Rect::from_min_max(pos2(r.left(), r.top() + s), r.max)
            } else {
                *r
            };
            tile(p, col, s);
            let pill = Rect::from_center_size(col.center(), vec2(s * 0.5, col.height() - s * 0.25));
            let fill = if held { hue(Hue::Blue) } else { CAP };
            p.rect(pill, CornerRadius::same((s * 0.25) as u8), fill, Stroke::new(1.5, RIM), egui::StrokeKind::Inside);
            if k.rem_euclid(12) == 0 {
                let label = Rect::from_min_max(pos2(col.left(), col.bottom() - l.unit * 1.5), col.max);
                pen.text(label, &note_name(v.base_note + k), l.unit * 0.7, INK, Align2::CENTER_CENTER, 1);
            }
        }
    }
}
