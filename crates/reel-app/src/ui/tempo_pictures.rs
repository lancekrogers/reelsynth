//! The tempo screen's picture: the tempo, its link to the tape's speed, the beat, and the two
//! sides of the output while click sync splits it.

use super::paint::{ARMED, DIM, KEY, MIN_SIZE, SCREEN, TEXT, hue};
use crate::panel::{Hue, Link, TempoView};
use egui::{Align2, Color32, CornerRadius, FontId, Painter, Rect, Stroke, StrokeKind, pos2, vec2};

/// Draws `text` on one line inside `r`, smaller if it must be, and returns what it covers;
/// text that does not fit at `MIN_SIZE` is left out.
fn word(p: &Painter, r: Rect, text: &str, size: f32, c: Color32, align: Align2) -> Rect {
    let mut s = size.max(MIN_SIZE);
    loop {
        let g = p.layout_no_wrap(text.to_string(), FontId::proportional(s), c);
        if g.size().x <= r.width() && g.size().y <= r.height() + 1.0 {
            let at = align.align_size_within_rect(g.size(), r);
            p.galley(at.min, g, c);
            return at;
        }
        if s <= MIN_SIZE {
            return Rect::from_min_size(r.min, vec2(0.0, 0.0));
        }
        s = (s - 0.5).max(MIN_SIZE);
    }
}

fn rows(r: Rect, shares: [f32; 3]) -> [Rect; 3] {
    let mut y = r.top();
    shares.map(|s| {
        let row = Rect::from_min_max(pos2(r.left(), y), pos2(r.right(), y + s * r.height()));
        y = row.bottom();
        row.shrink2(vec2(0.0, 1.0))
    })
}

fn low(r: Rect) -> bool {
    r.height() < 7.0 * MIN_SIZE
}

pub fn draw(p: &Painter, r: Rect, t: &TempoView, unit: f32) {
    let r = r.shrink(4.0);
    // A low display gives the rows of words the height they need before the number's.
    let [top, middle, bottom] = rows(
        r,
        match (t.split.is_some() || t.offer, low(r)) {
            (true, false) => [0.3, 0.18, 0.52],
            (false, false) => [0.42, 0.2, 0.38],
            (true, true) => [0.26, 0.23, 0.51],
            (false, true) => [0.36, 0.23, 0.41],
        },
    );
    word(
        p,
        top,
        &format!("{:.1}", t.bpm),
        (top.height() * 0.95).min(unit * 3.2),
        hue(Hue::Blue),
        Align2::CENTER_CENTER,
    );
    link(p, middle, t, unit);
    if t.split.is_some() || t.offer {
        sides(p, bottom, t, unit);
    } else {
        beat(p, bottom, t, unit);
    }
}

/// "BPM", the chain and the tape's speed. The chain is whole and in the colour of what leads, or
/// open and dim when tempo and speed are apart.
fn link(p: &Painter, r: Rect, t: &TempoView, unit: f32) {
    let c = r.center();
    let h = (r.height() * 0.26).min(unit * 0.35);
    let (colour, whole) = match t.link {
        Link::None => (DIM, false),
        Link::Own => (hue(Hue::Green), true),
        Link::Clock(follows) => (hue(Hue::Orange), follows),
    };
    let half = h * 1.7;
    let apart = if whole { half * 0.75 } else { half * 1.35 };
    for x in [-apart, apart] {
        let ring = Rect::from_center_size(c + vec2(x, 0.0), vec2(half * 2.0, h * 2.0));
        p.rect_stroke(ring, CornerRadius::same(h as u8), Stroke::new(1.5, colour), StrokeKind::Inside);
    }
    let room = apart + half + 5.0;
    let left = match (t.link, t.set) {
        (Link::Clock(_), _) => "MIDI BPM".into(),
        (_, Some(set)) => format!("BPM, {set:.1} set"),
        _ => "BPM".into(),
    };
    let size = unit * 0.8;
    let side = |a: f32, b: f32| Rect::from_min_max(pos2(a, r.top()), pos2(b, r.bottom()));
    word(p, side(r.left(), c.x - room), &left, size, hue(Hue::Blue), Align2::RIGHT_CENTER);
    let tape = format!("tape {}", t.speed);
    word(p, side(c.x + room, r.right()), &tape, size, hue(Hue::Violet), Align2::LEFT_CENTER);
}

fn beat(p: &Painter, r: Rect, t: &TempoView, unit: f32) {
    let [lights, words, _] = rows(r, if r.height() < 3.0 * MIN_SIZE { [0.42, 0.58, 0.0] } else { [0.48, 0.52, 0.0] });
    let rad = (lights.height() * 0.4).min(r.width() / 18.0);
    for i in 0..4u64 {
        let c = pos2(r.left() + r.width() * (0.2 + 0.2 * i as f32), lights.center().y);
        let col = match t.beat % 4 == i {
            true if i == 0 => ARMED,
            true => hue(Hue::Green),
            false => KEY,
        };
        p.circle(c, rad, col, Stroke::new(1.0, DIM));
    }
    let click = if t.metronome > 0.0 { format!("click {:.0}", t.metronome * 100.0) } else { "click off".into() };
    word(p, words, &click, unit * 0.7, hue(Hue::Orange), Align2::CENTER_BOTTOM);
}

/// What each side of the output carries: solid while it is split, an outline while click sync
/// only waits for a tap.
fn sides(p: &Painter, r: Rect, t: &TempoView, unit: f32) {
    let on = t.split.is_some();
    let gap = 6.0;
    let w = (r.width() - gap) / 2.0;
    let lead = hue(Hue::Green);
    let boxes = [0.0, w + gap].map(|x| Rect::from_min_size(r.min + vec2(x, 0.0), vec2(w, r.height())));
    for b in boxes {
        p.rect(b, CornerRadius::same(5), if on { KEY } else { SCREEN }, Stroke::new(1.5, lead), StrokeKind::Inside);
    }
    let words =
        [("LEFT", t.split.map_or("loud pulse".into(), |s| format!("pulse {s}"))), ("RIGHT", "all sound".into())];
    let inside = |b: Rect| b.shrink2(vec2(4.0, if b.height() < 4.0 * MIN_SIZE { 1.0 } else { 4.0 }));
    for (b, (side, what)) in boxes.into_iter().zip(words) {
        let [name, carries, _] = rows(inside(b), [0.5, 0.5, 0.0]);
        word(p, name, side, unit * 0.95, TEXT, Align2::CENTER_CENTER);
        word(p, carries, &what, unit * 0.85, if on { lead } else { DIM }, Align2::CENTER_CENTER);
    }
    let Some(note) = t.split else { return };
    let n = if note == "1/16" { 4 } else { 2 };
    let name = rows(inside(boxes[0]), [0.5, 0.5, 0.0])[0];
    for k in 0..n {
        let edge = (k as f32 + 0.5) / n as f32 * name.width() * 0.22;
        for x in [name.left() + edge, name.right() - edge] {
            let top = name.center().y - name.height() * 0.28;
            p.line_segment([pos2(x, top), pos2(x, name.center().y + name.height() * 0.28)], Stroke::new(1.5, lead));
        }
    }
}
