use crate::panel::Hue;
use egui::{Align2, Color32, CornerRadius, FontId, Painter, Rect, Stroke, StrokeKind, pos2};

pub const BG: Color32 = Color32::from_rgb(24, 26, 31);
pub const KEY: Color32 = Color32::from_rgb(46, 50, 58);
pub const KEY_LIT: Color32 = Color32::from_rgb(222, 224, 228);
pub const SCREEN: Color32 = Color32::from_rgb(8, 10, 14);
pub const TEXT: Color32 = Color32::from_rgb(232, 234, 238);
pub const DIM: Color32 = Color32::from_rgb(120, 124, 132);
pub const DARK_TEXT: Color32 = Color32::from_rgb(20, 22, 26);
pub const ARMED: Color32 = Color32::from_rgb(242, 196, 64);
pub const WARN: Color32 = Color32::from_rgb(236, 98, 84);

#[cfg(not(feature = "release"))]
thread_local! {
    static HARDWARE_HUES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The screen colours that follow the hardware layout's encoders, for what is drawn next.
#[cfg(not(feature = "release"))]
pub fn hardware_hues(on: bool) {
    HARDWARE_HUES.with(|h| h.set(on));
}

/// Whether what is drawn now is in the hardware layout, whose screen pictures follow the
/// hardware's; the studio look keeps its own.
pub fn hardware() -> bool {
    #[cfg(not(feature = "release"))]
    return HARDWARE_HUES.with(|c| c.get());
    #[cfg(feature = "release")]
    false
}

pub fn hue(h: Hue) -> Color32 {
    if hardware() {
        return match h {
            Hue::Blue => Color32::from_rgb(86, 128, 255),
            Hue::Green => Color32::from_rgb(226, 182, 96),
            Hue::Violet => Color32::from_rgb(208, 208, 210),
            Hue::Orange => Color32::from_rgb(255, 108, 52),
        };
    }
    match h {
        Hue::Blue => Color32::from_rgb(64, 132, 236),
        Hue::Green => Color32::from_rgb(76, 184, 104),
        Hue::Violet => Color32::from_rgb(160, 110, 226),
        Hue::Orange => Color32::from_rgb(240, 144, 52),
    }
}

/// A piece of text as drawn: what, where it had to fit, and the size it took.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLog {
    pub text: String,
    pub rect: Rect,
    pub width: f32,
    pub height: f32,
    pub size: f32,
    pub rows: usize,
}

/// Draws text and remembers each piece so tests can check that it fits and that the font has
/// every character.
pub struct Pen<'a> {
    pub painter: &'a Painter,
    pub log: &'a mut Vec<TextLog>,
}

/// Smallest text size a piece of text is shrunk to before it wraps.
pub(super) const MIN_SIZE: f32 = 10.0;

impl Pen<'_> {
    /// Draws `text` inside `rect`, wrapping to its width and shrinking toward `MIN_SIZE` until
    /// it fits; `max_rows` caps how many lines it may take before it shrinks.
    pub fn text(&mut self, rect: Rect, text: &str, size: f32, color: Color32, align: Align2, max_rows: usize) {
        if text.is_empty() || rect.width() <= 1.0 {
            return;
        }
        let mut s = size.max(MIN_SIZE);
        let galley = loop {
            let g = self.painter.layout(text.to_string(), FontId::proportional(s), color, rect.width());
            let fits =
                g.rows.len() <= max_rows && g.size().y <= rect.height() + 0.5 && g.size().x <= rect.width() + 0.5;
            if fits || s <= MIN_SIZE {
                break g;
            }
            s = (s - 1.0).max(MIN_SIZE);
        };
        let size2 = galley.size();
        self.log.push(TextLog {
            text: text.to_string(),
            rect,
            width: size2.x,
            height: size2.y,
            size: s,
            rows: galley.rows.len(),
        });
        let pos = align.align_size_within_rect(size2, rect).min;
        self.painter.galley(pos, galley, color);
    }

    /// Whether `text` fits `rect` in `max_rows` at the smallest size `text` shrinks to.
    pub fn fits(&self, rect: Rect, text: &str, max_rows: usize) -> bool {
        let g = self.painter.layout(text.to_string(), FontId::proportional(MIN_SIZE), Color32::WHITE, rect.width());
        g.rows.len() <= max_rows && g.size().y <= rect.height() + 0.5 && g.size().x <= rect.width() + 0.5
    }

    pub fn button(&mut self, r: Rect, label: &str, fill: Color32, text: Color32, unit: f32) {
        self.painter.rect_filled(r, CornerRadius::same(6), fill);
        let rows = if label.contains(' ') { 2 } else { 1 };
        self.text(r.shrink(2.0), label, unit, text, Align2::CENTER_CENTER, rows);
    }

    pub fn frame(&self, r: Rect, fill: Color32, edge: Color32) {
        self.painter.rect(r, CornerRadius::same(8), fill, Stroke::new(1.5, edge), StrokeKind::Inside);
    }

    /// An arc from the bottom left round to the bottom right, filled to `pos` (0 to 1).
    pub fn ring(&self, centre: egui::Pos2, radius: f32, pos: f32, color: Color32, dead: bool) {
        let (a0, a1) = (0.75 * std::f32::consts::PI, 2.25 * std::f32::consts::PI);
        let pts = |to: f32| -> Vec<egui::Pos2> {
            let n = 40;
            (0..=n)
                .map(|i| {
                    let a = a0 + (to - a0) * i as f32 / n as f32;
                    pos2(centre.x + radius * a.cos(), centre.y + radius * a.sin())
                })
                .collect()
        };
        self.painter.add(egui::Shape::line(pts(a1), Stroke::new(radius * 0.18, KEY)));
        if !dead {
            let to = a0 + (a1 - a0) * pos.clamp(0.0, 1.0);
            if pos > 0.005 {
                self.painter.add(egui::Shape::line(pts(to), Stroke::new(radius * 0.18, color)));
            }
            let tip = pos2(centre.x + radius * to.cos(), centre.y + radius * to.sin());
            self.painter.circle_filled(tip, radius * 0.16, TEXT);
        }
        self.painter.circle_filled(centre, radius * 0.55, if dead { KEY } else { color.gamma_multiply(0.85) });
    }
}
