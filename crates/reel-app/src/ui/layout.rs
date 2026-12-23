use crate::panel::{Control, EXTRA, Mode, Skin, TRANSPORT};
use egui::{Pos2, Rect, pos2, vec2};

/// The smallest side of anything a finger presses, in points.
pub const MIN_TARGET: f32 = 44.0;
const LIST_KEY_GAP: f32 = 4.0;
const WHITE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];

/// Where everything sits for one window size.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub screen: Rect,
    pub coach: Rect,
    pub display: Rect,
    pub t_keys: [Rect; 4],
    pub modes: [Rect; 4],
    pub encoders: [Rect; 4],
    pub shift: Rect,
    pub menu: Rect,
    pub help: Rect,
    pub oct_down: Rect,
    pub oct_up: Rect,
    pub sounds: [Rect; 8],
    pub keyboard: Rect,
    /// REC, PLAY, STOP, LIFT, DROP, SPLIT.
    pub transport: [Rect; 6],
    /// SAMPLE, TEMPO, SEQ.
    pub extra: [Rect; 3],
    /// The tape's position, speed and loop, always shown.
    pub readout: Rect,
    /// Where MENU, choosers and settings are drawn.
    pub sheet: Rect,
    /// The sheet's close button, in its title row.
    pub sheet_close: Rect,
    /// Where choosers open instead, when that leaves the T keys and encoders in reach.
    pub chooser_sheet: Option<Rect>,
    /// Buttons under the list of sounds where it covers the panel's keys; else nothing.
    pub list_keys: Rect,
    /// The list's first row, the place it shows, takes the title's row of a low sheet.
    pub place_on_top: bool,
    /// Text size in points.
    pub unit: f32,
    pub portrait: bool,
    pub skin: Skin,
    /// The output key, the volume knob, the speaker and the panel's body: the hardware layout's.
    pub output: Rect,
    pub volume: Rect,
    pub speaker: Rect,
    pub body: Rect,
    /// Where the tape's notices and the lesson cards go: above the panel in the hardware layout,
    /// so they never cover its screen. Nothing in the other layouts, which draw them on the display.
    pub notice: Rect,
}

/// `n` rects side by side across `r` with `gap` between them.
fn across<const N: usize>(r: Rect, gap: f32) -> [Rect; N] {
    let w = (r.width() - gap * (N as f32 - 1.0)) / N as f32;
    std::array::from_fn(|i| Rect::from_min_size(pos2(r.left() + i as f32 * (w + gap), r.top()), vec2(w, r.height())))
}

fn down<const N: usize>(r: Rect, gap: f32) -> [Rect; N] {
    let h = (r.height() - gap * (N as f32 - 1.0)) / N as f32;
    std::array::from_fn(|i| Rect::from_min_size(pos2(r.left(), r.top() + i as f32 * (h + gap)), vec2(r.width(), h)))
}

/// Cuts `h` off the top of `r`, returning (top, rest).
fn cut_top(r: Rect, h: f32, gap: f32) -> (Rect, Rect) {
    (
        Rect::from_min_max(r.min, pos2(r.right(), r.top() + h)),
        Rect::from_min_max(pos2(r.left(), r.top() + h + gap), r.max),
    )
}

fn cut_bottom(r: Rect, h: f32, gap: f32) -> (Rect, Rect) {
    (
        Rect::from_min_max(pos2(r.left(), r.bottom() - h), r.max),
        Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - h - gap)),
    )
}

impl Layout {
    pub fn new(screen: Rect, skin: Skin) -> Layout {
        Layout::sized(screen, skin, false)
    }

    /// With `roomy`, as on a tablet, an upright panel's keys grow with the screen.
    pub fn sized(screen: Rect, skin: Skin, roomy: bool) -> Layout {
        let wide = screen.width() >= screen.height();
        let mut l = match skin {
            #[cfg(not(feature = "release"))]
            Skin::Device if wide => super::grid::layout(screen),
            _ if wide => Layout::landscape(screen),
            _ => Layout::portrait(screen, roomy),
        };
        l.skin = skin;
        let s = l.sheet;
        l.sheet_close = Rect::from_min_size(pos2(s.right() - 96.0, s.top()), vec2(96.0, l.sheet_title()));
        l
    }

    /// Height of the sheet's title row, which holds the close button.
    pub fn sheet_title(&self) -> f32 {
        (self.unit * 2.0).max(MIN_TARGET)
    }

    /// Columns a list is drawn in: two where the sheet is wide.
    pub fn sheet_columns(&self) -> usize {
        if self.sheet.width() >= 640.0 || self.place_on_top { 2 } else { 1 }
    }

    fn landscape(screen: Rect) -> Layout {
        let (w, h) = (screen.width(), screen.height());
        let g = 6.0;
        let inner = screen.shrink(g);
        let unit = (h / 42.0).clamp(12.0, 18.0);
        let (coach, rest) = cut_top(inner, (unit * 2.0).max(28.0), g);
        let (keyboard, rest) = cut_bottom(rest, (h * 0.24).clamp(96.0, 220.0), g);
        let (tape_row, rest) = cut_bottom(rest, 48.0, g);
        let (buttons, middle) = cut_bottom(rest, 48.0, g);
        let tw = 9.0 * (w * 0.075).clamp(56.0, 110.0) + 8.0 * g;
        let readout = Rect::from_min_max(tape_row.min, pos2(tape_row.right() - tw - g, tape_row.bottom()));
        let nine: [Rect; 9] = across(Rect::from_min_max(pos2(tape_row.right() - tw, tape_row.top()), tape_row.max), g);
        let extra = [nine[0], nine[1], nine[2]];
        let transport = std::array::from_fn(|i| nine[3 + i]);
        let row: [Rect; 13] = across(buttons, g);
        let mode_w = (w * 0.1).clamp(64.0, 140.0);
        let modes_r = Rect::from_min_size(middle.min, vec2(mode_w, middle.height()));
        let enc_w = w * 0.34;
        let enc_r = Rect::from_min_max(pos2(middle.right() - enc_w, middle.top()), middle.max);
        let centre =
            Rect::from_min_max(pos2(modes_r.right() + g, middle.top()), pos2(enc_r.left() - g, middle.bottom()));
        let (t_row, display) = cut_bottom(centre, 48.0, g);
        let [top, bottom]: [Rect; 2] = down(enc_r, g);
        let [e0, e1]: [Rect; 2] = across(top, g);
        let [e2, e3]: [Rect; 2] = across(bottom, g);
        Layout {
            screen,
            coach,
            display,
            t_keys: across(t_row, g),
            modes: down(modes_r, g),
            encoders: [e0, e1, e2, e3],
            shift: row[0],
            sounds: std::array::from_fn(|i| row[1 + i]),
            oct_down: row[9],
            oct_up: row[10],
            help: row[11],
            menu: row[12],
            keyboard,
            transport,
            extra,
            readout,
            sheet: Rect::from_min_max(pos2(inner.left(), middle.top()), pos2(inner.right(), keyboard.top() - g)),
            sheet_close: Rect::NOTHING,
            chooser_sheet: Some(display),
            list_keys: Rect::NOTHING,
            place_on_top: false,
            unit,
            portrait: false,
            skin: Skin::Studio,
            output: Rect::NOTHING,
            volume: Rect::NOTHING,
            speaker: Rect::NOTHING,
            body: Rect::NOTHING,
            notice: Rect::NOTHING,
        }
    }

    fn portrait(screen: Rect, roomy: bool) -> Layout {
        let h = screen.height();
        let (unit_most, row_most, display_most, encoders_most) =
            if roomy { (22.0, 84.0, 380.0, 200.0) } else { (16.0, 48.0, 320.0, 160.0) };
        let g = 4.0;
        let inner = screen.shrink(g);
        let unit = (h / 60.0).clamp(12.0, unit_most);
        let row = (h * 0.06).clamp(48.0, row_most);
        let (coach, rest) = cut_top(inner, unit * 3.4, g);
        let (mode_row, rest) = cut_top(rest, row, g);
        let (display, rest) = cut_top(rest, (h * 0.26).clamp(140.0, display_most), g);
        let (t_row, rest) = cut_top(rest, row, g);
        let (enc_row, rest) = cut_top(rest, (h * 0.14).clamp(96.0, encoders_most), g);
        let (row_a, rest) = cut_top(rest, row, g);
        let (row_b, rest) = cut_top(rest, row, g);
        let (tape_row, rest) = cut_top(rest, row, g);
        let (readout, keyboard) = cut_top(rest, unit * 1.6, g);
        let a: [Rect; 8] = across(row_a, g);
        Layout {
            screen,
            coach,
            display,
            t_keys: across(t_row, g),
            modes: across(mode_row, g),
            encoders: across(enc_row, g),
            shift: a[0],
            oct_down: a[1],
            oct_up: a[2],
            help: a[3],
            menu: a[4],
            extra: [a[5], a[6], a[7]],
            sounds: across(row_b, g),
            keyboard,
            transport: across(tape_row, g),
            readout,
            sheet: Rect::from_min_max(mode_row.min, pos2(enc_row.right(), keyboard.top() - g)),
            sheet_close: Rect::NOTHING,
            chooser_sheet: None,
            list_keys: Rect::NOTHING,
            place_on_top: false,
            unit,
            portrait: true,
            skin: Skin::Studio,
            output: Rect::NOTHING,
            volume: Rect::NOTHING,
            speaker: Rect::NOTHING,
            body: Rect::NOTHING,
            notice: Rect::NOTHING,
        }
    }

    /// Every button with its control.
    pub fn controls(&self) -> Vec<(Control, Rect)> {
        let mut v: Vec<(Control, Rect)> =
            Mode::ALL.iter().zip(self.modes).map(|(m, r)| (Control::Mode(*m), r)).collect();
        v.extend(self.t_keys.iter().enumerate().map(|(i, r)| (Control::T(i), *r)));
        v.extend(self.sounds.iter().enumerate().map(|(i, r)| (Control::Sound(i), *r)));
        v.extend([
            (Control::Shift, self.shift),
            (Control::Menu, self.menu),
            (Control::Help, self.help),
            (Control::OctaveDown, self.oct_down),
            (Control::OctaveUp, self.oct_up),
        ]);
        v.extend(TRANSPORT.iter().zip(self.transport).map(|(c, r)| (*c, r)));
        v.extend(EXTRA.iter().zip(self.extra).map(|(c, r)| (*c, r)));
        if self.output.is_positive() {
            v.push((Control::Output, self.output));
        }
        v
    }

    /// Whether this is the hardware's grid, with its keys where the hardware has them.
    pub fn grid(&self) -> bool {
        #[cfg(not(feature = "release"))]
        if self.skin == Skin::Device && !self.portrait {
            return true;
        }
        false
    }

    pub fn control_at(&self, p: Pos2) -> Option<Control> {
        self.controls().into_iter().find(|(_, r)| r.contains(p)).map(|(c, _)| c)
    }

    pub fn encoder_at(&self, p: Pos2) -> Option<usize> {
        let knob = self.volume.contains(p).then_some(crate::panel::VOLUME);
        self.encoders.iter().position(|r| r.contains(p)).or(knob)
    }

    /// The keys of the strip: semitones above its first C, the rect, and whether it is black.
    /// Black keys are listed first so they win where they overlap white keys.
    pub fn keys(&self) -> Vec<(i32, Rect, bool)> {
        #[cfg(not(feature = "release"))]
        if self.grid() {
            return super::grid::keys(self);
        }
        let k = self.keyboard;
        let whites = ((k.width() / 70.0).floor() as usize).clamp(7, 15);
        let w = k.width() / whites as f32;
        let mut black = Vec::new();
        let mut white = Vec::new();
        for i in 0..whites {
            let semis = 12 * (i / 7) as i32 + WHITE[i % 7];
            let r = Rect::from_min_size(pos2(k.left() + i as f32 * w, k.top()), vec2(w, k.height()));
            white.push((semis, r, false));
            if matches!(i % 7, 0 | 1 | 3 | 4 | 5) && i + 1 < whites {
                let bw = w * 0.62;
                let b = Rect::from_min_size(
                    pos2(k.left() + (i + 1) as f32 * w - bw / 2.0, k.top()),
                    vec2(bw, k.height() * 0.6),
                );
                black.push((semis + 1, b, true));
            }
        }
        black.extend(white);
        black
    }

    /// The key under `p` and where on it, 0 top to 1 bottom.
    pub fn key_at(&self, p: Pos2) -> Option<(i32, f32)> {
        self.keys()
            .into_iter()
            .find(|(_, r, _)| r.contains(p))
            .map(|(k, r, _)| (k, ((p.y - r.top()) / r.height()).clamp(0.0, 1.0)))
    }

    /// Where the display draws its picture (the tape's lanes in tape mode).
    pub fn picture(&self) -> Rect {
        if self.grid() {
            let inner = self.display.shrink(4.0);
            let (top, bottom) = (inner.top() + self.unit * 1.2, inner.bottom() - self.unit * 1.9);
            return Rect::from_min_max(pos2(inner.left(), top), pos2(inner.right(), bottom.max(top)));
        }
        let inner = self.display.shrink(8.0);
        let top = inner.top() + self.unit * 1.5 + 4.0;
        let bottom = inner.bottom() - self.unit * 2.7 - 4.0;
        Rect::from_min_max(pos2(inner.left(), top), pos2(inner.right(), bottom.max(top)))
    }

    /// The tape lane under `p` and how far across the picture it is, 0 to 1.
    /// Where the tape's four lanes are drawn: the picture, or under the reels on the grid.
    pub fn lanes(&self) -> Rect {
        let r = self.picture();
        if !self.grid() {
            return r;
        }
        Rect::from_min_max(pos2(r.left(), r.top() + r.height() * 0.6), r.max)
    }

    pub fn lane_at(&self, p: Pos2) -> Option<(usize, f32)> {
        let r = self.lanes();
        if !r.contains(p) || r.height() <= 20.0 {
            return None;
        }
        let lane = (((p.y - r.top()) / r.height()) * 4.0).floor().clamp(0.0, 3.0) as usize;
        Some((lane, ((p.x - r.left()) / r.width()).clamp(0.0, 1.0)))
    }

    /// Row height of lists.
    pub fn row_height(&self) -> f32 {
        (self.unit * 3.0).max(MIN_TARGET + 4.0)
    }

    /// Where the sheet for typing a name is drawn: over the lists' place and the keyboard.
    pub fn type_area(&self) -> Rect {
        Rect::from_min_max(self.sheet.min, pos2(self.sheet.right(), self.keyboard.bottom()))
    }

    /// This layout with a chooser's sheet in place of the lists' one, where it has one.
    pub fn for_chooser(&self) -> Layout {
        let mut l = self.clone();
        if let Some(s) = l.chooser_sheet {
            l.sheet = s;
            l.sheet_close = Rect::from_min_size(pos2(s.right() - 96.0, s.top()), vec2(96.0, l.sheet_title()));
        }
        l
    }

    /// This layout with the list of sounds open, which needs SHIFT, LIFT and DROP in reach: on the
    /// grid it lies over the keyboard alone, and where a list covers all keys, buttons for their
    /// jobs go under it. A low sheet also takes the mode keys' place, for two columns of sounds.
    pub fn for_sounds(&self) -> Layout {
        let mut l = self.for_chooser();
        let mut s = l.sheet;
        if self.grid() {
            s.min.x = self.keyboard.left() + 2.0;
        } else if self.chooser_sheet.is_none() {
            let (keys, rest) = cut_bottom(s, 2.0 * MIN_TARGET + LIST_KEY_GAP, 2.0 * LIST_KEY_GAP);
            l.list_keys = keys;
            s = rest;
        } else if s.height() < l.sheet_title() + 4.0 * l.row_height() {
            s.min.x = self.modes[0].left();
            l.place_on_top = true;
        }
        l.sheet = s;
        l.sheet_close = Rect::from_min_size(pos2(s.right() - 96.0, s.top()), vec2(96.0, l.sheet_title()));
        l
    }

    /// Where the ten buttons under the list of sounds are, in two rows.
    pub fn list_key_rects(&self) -> [Rect; 10] {
        let [a, b]: [Rect; 2] = down(self.list_keys, LIST_KEY_GAP);
        let (a, b): ([Rect; 5], [Rect; 5]) = (across(a, LIST_KEY_GAP), across(b, LIST_KEY_GAP));
        std::array::from_fn(|i| if i < 5 { a[i] } else { b[i - 5] })
    }

    /// The line showing the name being typed.
    pub fn type_field(&self) -> Rect {
        let a = self.type_area();
        Rect::from_min_size(pos2(a.left(), a.top() + self.sheet_title()), vec2(a.width(), MIN_TARGET + 4.0))
    }

    /// The keys of the typing sheet: what each types, its label, and where it is.
    pub fn type_keys(&self, caps: bool) -> Vec<TypeKey> {
        use crate::panel::naming::{BACKSPACE, CANCEL, CAPS, DONE};
        let a = self.type_area();
        let cols = if a.width() >= 640.0 { 10 } else { 8 };
        let mut rows: Vec<Vec<(char, String, usize)>> = vec![Vec::new()];
        let put = |rows: &mut Vec<Vec<(char, String, usize)>>, c: char, label: String, w: usize| {
            let used: usize = rows.last().map_or(0, |r| r.iter().map(|k| k.2).sum());
            if used + w > cols {
                rows.push(Vec::new());
            }
            if let Some(r) = rows.last_mut() {
                r.push((c, label, w));
            }
        };
        for c in ('a'..='z').chain(['-', '.']) {
            let c = if caps { c.to_ascii_uppercase() } else { c };
            put(&mut rows, c, c.to_string(), 1);
        }
        put(&mut rows, ' ', "Space".into(), 2);
        rows.push(Vec::new());
        for c in '0'..='9' {
            put(&mut rows, c, c.to_string(), 1);
        }
        rows.push(Vec::new());
        let quarter = cols / 4;
        let caps_label = if caps { "abc" } else { "ABC" };
        put(&mut rows, CAPS, caps_label.into(), quarter);
        put(&mut rows, BACKSPACE, "Delete".into(), quarter);
        put(&mut rows, CANCEL, "Cancel".into(), (cols - 2 * quarter) / 2);
        put(&mut rows, DONE, "Done".into(), cols - 2 * quarter - (cols - 2 * quarter) / 2);
        let top = self.type_field().bottom() + 4.0;
        let g = 4.0;
        let h = ((a.bottom() - top - g * rows.len() as f32) / rows.len() as f32).min(64.0);
        let w = (a.width() - g * (cols as f32 - 1.0)) / cols as f32;
        let mut out = Vec::new();
        for (r, row) in rows.iter().enumerate() {
            let mut col = 0;
            for (c, label, span) in row {
                let x = a.left() + col as f32 * (w + g);
                let y = top + r as f32 * (h + g);
                let width = *span as f32 * w + (*span as f32 - 1.0) * g;
                out.push(TypeKey {
                    ch: *c,
                    label: label.clone(),
                    rect: Rect::from_min_size(pos2(x, y), vec2(width, h)),
                });
                col += span;
            }
        }
        out
    }
}

/// A key of the on-screen keyboard for names.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeKey {
    pub ch: char,
    pub label: String,
    pub rect: Rect,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upright_panel_grows_on_a_tablet_only() {
        let tall = Rect::from_min_size(pos2(0.0, 0.0), vec2(1024.0, 1366.0));
        let (computer, tablet) = (Layout::new(tall, Skin::Studio), Layout::sized(tall, Skin::Studio, true));
        assert_eq!((computer.modes[0].height(), computer.unit), (48.0, 16.0));
        assert!(tablet.modes[0].height() > 80.0);
    }
}
