//! What a person can read of a drawn frame: every piece of text that shows, whichever way it was
//! drawn, how large it is, and whether it runs into another.

use egui::{Context, Pos2, RawInput, Rect, Shape, ViewportId, epaint::ClippedShape, pos2, vec2};
use reel_app::panel::View;
use reel_app::ui::Panel;

/// The smallest text a display may use, in points.
pub const READABLE: f32 = 10.0;

#[derive(Clone, Debug)]
pub struct Seen {
    pub text: String,
    pub size: f32,
    pub rect: Rect,
    /// A word of it is cut in two by the end of a line.
    pub cut: bool,
}

/// The text of the panel's frame at `size` that nothing drawn later hides.
pub fn seen(p: &mut Panel, size: [f32; 2]) -> Vec<Seen> {
    let ctx = Context::default();
    let mut shapes = Vec::new();
    for i in 0..2 {
        let mut raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))),
            time: Some(1.0 + i as f64 * 0.016),
            ..RawInput::default()
        };
        raw.viewports.entry(ViewportId::ROOT).or_default().native_pixels_per_point = Some(1.0);
        let mut out = ctx.run_ui(raw, |ui| p.show(ui));
        out.textures_delta.clear();
        shapes = out.shapes;
    }
    let mut out = Vec::new();
    for ClippedShape { clip_rect, shape, .. } in shapes {
        walk(shape, clip_rect, &mut out);
    }
    out
}

fn walk(s: Shape, clip: Rect, out: &mut Vec<Seen>) {
    match s {
        Shape::Vec(v) => v.into_iter().for_each(|s| walk(s, clip, out)),
        Shape::Rect(r) if r.fill.is_opaque() => hide(out, r.rect.intersect(clip)),
        Shape::Text(t) if !t.galley.text().trim().is_empty() => {
            let rect = t.visual_bounding_rect().intersect(clip);
            let size = t.galley.job.sections.iter().map(|s| s.format.font_id.size).fold(f32::MAX, f32::min);
            if rect.is_positive() {
                let ends = |r: &egui::epaint::text::PlacedRow| {
                    let of = |g: Option<&egui::epaint::text::Glyph>| g.is_some_and(|g| g.chr.is_alphanumeric());
                    (of(r.glyphs.first()), of(r.glyphs.last()))
                };
                let cut = t.galley.rows.windows(2).any(|w| ends(&w[0]).1 && ends(&w[1]).0 && !w[0].ends_with_newline);
                out.push(Seen { text: t.galley.text().into(), size, rect, cut });
            }
        }
        _ => {}
    }
}

/// Takes what lies under `cover` away from the text drawn before it.
fn hide(out: &mut Vec<Seen>, cover: Rect) {
    out.retain_mut(|t| {
        let r = t.rect;
        let (tall, wide) = (r.y_range(), r.x_range());
        let spans_height = cover.top() <= tall.min && cover.bottom() >= tall.max;
        let spans_width = cover.left() <= wide.min && cover.right() >= wide.max;
        if spans_height && cover.intersects(r) {
            t.rect = match cover.left() <= wide.min {
                true => Rect::from_min_max(pos2(cover.right(), r.top()), r.max),
                false => Rect::from_min_max(r.min, pos2(cover.left(), r.bottom())),
            };
        } else if spans_width && cover.intersects(r) {
            t.rect = match cover.top() <= tall.min {
                true => Rect::from_min_max(pos2(r.left(), cover.bottom()), r.max),
                false => Rect::from_min_max(r.min, pos2(r.right(), cover.top())),
            };
        }
        t.rect.is_positive()
    });
}

/// A note's name, a rest or a step's number: the sequencers draw these inside a step, a bar or
/// beside a ball, as large as there is room for.
fn is_step(t: &str) -> bool {
    let name = t.trim_start_matches(['A', 'B', 'C', 'D', 'E', 'F', 'G']).trim_start_matches('#');
    t == "rest" || (t.len() <= 4 && name.trim_start_matches('-').parse::<u8>().is_ok())
}

/// What is wrong with the text of the panel at `size`: too small to read, a word cut in two on the
/// display, or two pieces that run into each other.
pub fn faults(p: &mut Panel, size: [f32; 2]) -> Vec<String> {
    let all = seen(p, size);
    let picture = p.layout.as_ref().map(|l| l.display).filter(|_| View::of(&p.model).seq.is_some());
    let own_step = |t: &Seen| picture.is_some_and(|d| d.contains(t.rect.center())) && is_step(&t.text);
    let mut out: Vec<String> = all
        .iter()
        .filter(|t| t.size < READABLE - 0.01 && !own_step(t))
        .map(|t| format!("{:.1} pt: {:?}", t.size, t.text))
        .collect();
    let display = p.layout.as_ref().map(|l| l.display);
    let cut = all.iter().filter(|t| t.cut && display.is_some_and(|d| d.contains(t.rect.center())));
    out.extend(cut.map(|t| format!("a word is cut in two: {:?}", t.text)));
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            let both = a.rect.intersect(b.rect);
            if both.width() > 0.75 && both.height() > 0.75 {
                out.push(format!("{:?} runs into {:?}", a.text, b.text));
            }
        }
    }
    out
}
