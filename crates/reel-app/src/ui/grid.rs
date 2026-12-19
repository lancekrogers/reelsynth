//! The hardware's key grid: seventeen square cells across and six down, each key where the
//! hardware has it. The coach line and the status sit above the panel; lists open over the
//! top three rows, and choosers over the bottom three, leaving the encoders and T keys in reach.

use super::layout::{Layout, MIN_TARGET};
use crate::panel::Skin;
use egui::{Rect, pos2, vec2};

/// Cells across the panel's body: the key grid, the frame at the left and the strip at the right.
const BODY_COLS: f32 = 17.85;
const BODY_ROWS: f32 = 6.5;
/// The frame around the grid, in cells.
pub const FRAME: f32 = 0.25;

/// The cell at column `c` (0 to 16) and row `r` (1 to 6).
pub fn cell(origin: egui::Pos2, size: f32, c: usize, r: usize) -> Rect {
    Rect::from_min_size(pos2(origin.x + c as f32 * size, origin.y + (r - 1) as f32 * size), vec2(size, size))
}

fn span(origin: egui::Pos2, size: f32, c0: usize, r0: usize, c1: usize, r1: usize) -> Rect {
    cell(origin, size, c0, r0).union(cell(origin, size, c1, r1))
}

pub fn layout(screen: Rect) -> Layout {
    let (w, h) = (screen.width(), screen.height());
    let m = 6.0;
    let unit = (h / 42.0).clamp(12.0, 18.0);
    let strip = unit * 3.4;
    let size = ((w - 2.0 * m) / BODY_COLS).min((h - 2.0 * m - strip - m) / BODY_ROWS).floor().max(MIN_TARGET);
    let body_w = BODY_COLS * size;
    let body_h = BODY_ROWS * size;
    let left = (screen.left() + ((w - body_w) / 2.0).max(m)).round();
    let strip_h = strip;
    let y0 = (screen.top() + ((h - strip_h - m - body_h) / 2.0).max(m)).round();
    let body = Rect::from_min_size(pos2(left, y0 + strip_h + m), vec2(body_w, body_h));
    let o = (body.min + vec2(FRAME * size, FRAME * size)).round();
    let at = |c: usize, r: usize| cell(o, size, c, r);
    let row = |r: usize, from: usize| -> [Rect; 4] { std::array::from_fn(|i| at(from + i, r)) };
    let top = Rect::from_min_max(pos2(body.left(), y0), pos2(body.right(), body.top() - m));
    let readout_w = (top.width() * 0.34).min(unit * 22.0);
    let readout = Rect::from_min_max(pos2(top.right() - readout_w, top.top()), top.max);
    let coach = Rect::from_min_max(top.min, pos2(readout.left() - m, top.bottom()));
    let above = Rect::from_min_max(pos2(body.left(), screen.top() + m), pos2(body.right(), top.top() - m));
    let notice = if above.height() >= unit * 3.0 { above } else { coach };
    let display = span(o, size, 4, 1, 7, 2);
    let sheet = Rect::from_min_max(screen.min + vec2(m, m), pos2(screen.right() - m, at(16, 3).bottom()));
    let chooser_sheet = Some(Rect::from_min_max(pos2(screen.left() + m, at(0, 4).top()), screen.max - vec2(m, m)));
    let close_h = (unit * 2.0).max(MIN_TARGET);
    let sheet_close = Rect::from_min_size(pos2(sheet.right() - 2.0 * size, sheet.top()), vec2(2.0 * size, close_h));
    Layout {
        screen,
        coach,
        display,
        t_keys: row(3, 4),
        modes: row(3, 0),
        encoders: std::array::from_fn(|i| span(o, size, 8 + 2 * i, 1, 9 + 2 * i, 2)),
        shift: at(2, 6),
        menu: at(3, 1),
        help: at(2, 2),
        oct_down: at(0, 6),
        oct_up: at(1, 6),
        sounds: std::array::from_fn(|i| at(8 + i, 3)),
        keyboard: span(o, size, 3, 4, 16, 6),
        transport: [at(0, 5), at(1, 5), at(2, 5), at(0, 4), at(1, 4), at(2, 4)],
        extra: [at(16, 1), at(3, 2), at(16, 3)],
        readout,
        sheet,
        sheet_close,
        chooser_sheet,
        list_keys: Rect::NOTHING,
        place_on_top: false,
        unit,
        portrait: false,
        skin: Skin::Device,
        output: at(16, 2),
        volume: at(2, 1),
        speaker: span(o, size, 0, 1, 1, 2),
        body,
        notice,
    }
}

/// Semitones above the C at the start of the computer's keyboard row, for the fourteen white
/// keys from F to E.
const WHITES: [i32; 14] = [-7, -5, -3, -1, 0, 2, 4, 5, 7, 9, 11, 12, 14, 16];

/// The cell size of a grid layout.
pub fn size(l: &Layout) -> f32 {
    l.keyboard.height() / 3.0
}

/// The keyboard: a round black key on the edge between two white keys in the top row, a white
/// key in each column below it. A white key is hit over its whole column, a black key over the
/// cell centred on its edge; black keys come first so they win.
pub fn keys(l: &Layout) -> Vec<(i32, Rect, bool)> {
    let s = size(l);
    let k = l.keyboard;
    let mut black = Vec::new();
    let mut white = Vec::new();
    for (i, semis) in WHITES.into_iter().enumerate() {
        let col = Rect::from_min_size(pos2(k.left() + i as f32 * s, k.top()), vec2(s, k.height()));
        white.push((semis, col, false));
        if i + 1 < WHITES.len() && WHITES[i + 1] - semis == 2 {
            let edge = k.left() + (i + 1) as f32 * s;
            black.push((semis + 1, Rect::from_min_size(pos2(edge - s / 2.0, k.top()), vec2(s, s)), true));
        }
    }
    black.extend(white);
    black
}
