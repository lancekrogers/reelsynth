use super::layout::Layout;
use super::paint::*;
use super::pictures;
use crate::panel::{Control, Light, ListRow, ListView, Mode, View, note_name};
use egui::{Align2, Color32, CornerRadius, Rect, Stroke, pos2, vec2};

fn colours(l: Light) -> (Color32, Color32) {
    match l {
        Light::Lit => (KEY_LIT, DARK_TEXT),
        Light::Armed => (ARMED, DARK_TEXT),
        Light::Dim => (KEY.gamma_multiply(0.6), DIM),
        Light::Off => (KEY, TEXT),
    }
}

/// The panel; `badge` is the touch path's note, shown at the right end of the coach line.
pub fn draw(pen: &mut Pen, l: &Layout, v: &View, list_scroll: f32, badge: Option<&str>) {
    #[cfg(not(feature = "release"))]
    if l.skin == crate::panel::Skin::Device {
        hardware_hues(true);
        super::device::draw(pen, l, v, badge);
        overlays(pen, l, v, list_scroll);
        hardware_hues(false);
        return;
    }
    pen.painter.rect_filled(l.screen, CornerRadius::ZERO, BG);
    coach(pen, l, v, badge);
    for (c, r) in l.controls() {
        let (fill, text) = colours(v.light(c));
        let label = match c {
            Control::T(i) => format!("T{} {}", i + 1, v.page_names[i]),
            Control::Sound(i) if matches!(v.mode, Mode::Tape | Mode::Mixer) => format!("{} {}", i + 1, v.sound_keys[i]),
            Control::OctaveDown => v.oct_labels[0].clone(),
            Control::OctaveUp => v.oct_labels[1].clone(),
            _ => c.label(),
        };
        pen.button(r, &label, fill, text, l.unit);
        if v.pulse.contains(&c) {
            super::banner::pulse_rect(pen.painter, r, v.time);
        }
    }
    display(pen, l, v);
    pen.painter.rect_filled(l.readout, CornerRadius::same(6), SCREEN);
    let rows = if l.readout.height() > l.unit * 2.5 { 2 } else { 1 };
    pen.text(l.readout.shrink2(vec2(8.0, 1.0)), &v.readout, l.unit * 0.95, TEXT, Align2::LEFT_CENTER, rows);
    for (i, r) in l.encoders.iter().enumerate() {
        encoder(pen, *r, v, i, l.unit);
    }
    keyboard(pen, l, v);
    overlays(pen, l, v, list_scroll);
}

fn overlays(pen: &mut Pen, l: &Layout, v: &View, list_scroll: f32) {
    super::learn::draw(pen, l, v);
    if let Some(list) = &v.list {
        sheet(pen, l, list, list_scroll);
        if l.list_keys.is_positive() {
            list_keys(pen, l, v);
        }
    }
    if let Some(n) = &v.naming {
        type_sheet(pen, l, n);
    }
}

fn list_keys(pen: &mut Pen, l: &Layout, v: &View) {
    pen.painter.rect_filled(l.list_keys.expand2(vec2(1.0, 8.0)), CornerRadius::ZERO, BG);
    for (k, r) in v.list_keys.iter().zip(l.list_key_rects()) {
        let (fill, text) = colours(k.light);
        pen.button(r, &k.label, fill, text, l.unit);
    }
}

fn type_sheet(pen: &mut Pen, l: &Layout, n: &crate::panel::naming::Naming) {
    let a = l.type_area();
    pen.painter.rect_filled(a.expand(1.0), CornerRadius::ZERO, BG);
    pen.painter.rect_filled(a, CornerRadius::same(8), Color32::from_rgb(30, 34, 42));
    let title = Rect::from_min_size(a.min + vec2(12.0, 0.0), vec2(a.width() - 24.0, l.sheet_title()));
    pen.text(title, &n.title(), l.unit * 1.1, TEXT, Align2::LEFT_CENTER, 1);
    let field = l.type_field().shrink2(vec2(8.0, 2.0));
    pen.frame(field, SCREEN, hue(crate::panel::Hue::Blue));
    pen.text(field.shrink2(vec2(10.0, 4.0)), &format!("{}_", n.buf), l.unit * 1.3, TEXT, Align2::LEFT_CENTER, 1);
    for k in l.type_keys(n.caps) {
        let lit = k.ch == crate::panel::naming::DONE;
        let (fill, text) = if lit { (KEY_LIT, DARK_TEXT) } else { (KEY, TEXT) };
        pen.button(k.rect, &k.label, fill, text, l.unit * 1.4);
    }
}

fn coach(pen: &mut Pen, l: &Layout, v: &View, badge: Option<&str>) {
    let rows = if l.portrait { 3 } else { 1 };
    let mut line = super::learn::coach_rect(l, v);
    if let Some(text) = badge {
        let w = (line.width() * 0.4).min(l.unit * 18.0);
        let r = Rect::from_min_max(pos2(line.right() - w, line.top()), line.max);
        line.max.x = r.left() - 6.0;
        pen.painter.rect_filled(r, CornerRadius::same(6), SCREEN);
        pen.text(r.shrink2(vec2(8.0, 2.0)), text, l.unit * 0.85, DIM, Align2::RIGHT_CENTER, rows.max(2));
    }
    pen.painter.rect_filled(line, CornerRadius::same(6), Color32::from_rgb(38, 44, 58));
    let said = v.coach_for(false, !l.list_keys.is_positive());
    pen.text(line.shrink2(vec2(10.0, 2.0)), said, l.unit * 1.1, TEXT, Align2::LEFT_CENTER, rows);
}

/// The sound or the lifted take named beside the display's title.
pub(super) fn display_name(v: &View) -> String {
    match &v.tape {
        Some(t) => t.lifted.clone(),
        None if v.selected_sound.is_some() || v.mode.has_sounds() => v.sound_name.clone(),
        None => String::new(),
    }
}

/// A screen's title without the word for its page, for when it shares its row. The master effect
/// says either that it is the master or that it is off.
fn short_title(t: &str) -> String {
    if let Some(track) = t.strip_prefix("Tape, t") {
        return format!("T{track}");
    }
    if let Some(effect) = t.strip_prefix("Master ") {
        return if effect.ends_with(" (off)") {
            effect[..1].to_uppercase() + &effect[1..]
        } else {
            t.replace(" (on)", "")
        };
    }
    [" engine", " effect", " modulator"].iter().fold(t.to_string(), |t, w| t.replacen(w, "", 1))
}

pub(super) fn display(pen: &mut Pen, l: &Layout, v: &View) {
    let d = l.display;
    pen.frame(d, SCREEN, KEY);
    let inner = d.shrink(if l.grid() { 4.0 } else { 8.0 });
    let head_h = l.unit * 1.5;
    let head = Rect::from_min_size(inner.min, vec2(inner.width(), head_h));
    let (left, right) = (
        Rect::from_min_max(head.min, pos2(head.center().x - 4.0, head.bottom())),
        Rect::from_min_max(pos2(head.center().x + 4.0, head.top()), head.max),
    );
    if l.grid() && v.audio_ok {
        pen.text(head, &v.title, l.unit, TEXT, Align2::LEFT_CENTER, 1);
    } else if l.grid() {
        let warn = Rect::from_min_max(pos2(head.right() - l.unit * 4.0, head.top()), head.max);
        let title = Rect::from_min_max(head.min, pos2(warn.left() - 4.0, head.bottom()));
        pen.text(title, &short_title(&v.title), l.unit, TEXT, Align2::LEFT_CENTER, 1);
        pen.text(warn, "no output", l.unit * 0.85, WARN, Align2::RIGHT_CENTER, 1);
    } else {
        pen.text(left, &v.title, l.unit * 1.05, TEXT, Align2::LEFT_CENTER, 1);
    }
    if !l.grid() {
        if v.split {
            pen.text(right, "CLICK SYNC: TEMPO ends it", l.unit * 0.9, WARN, Align2::RIGHT_CENTER, 1);
        } else {
            pen.text(right, &display_name(v), l.unit * 0.9, DIM, Align2::RIGHT_CENTER, 1);
        }
    }
    let foot_h = l.unit * 2.7;
    let foot = Rect::from_min_max(pos2(inner.left(), inner.bottom() - foot_h), inner.max);
    let mut pic = l.picture();
    let recording = v.wave.is_some() && v.tempo.is_none() && v.seq.is_none();
    let com = v.com.as_ref();
    let path = v.mixer.as_ref().and_then(|m| m.path.as_ref());
    let labelled = match v.mode {
        Mode::Mixer => v.mixer.as_ref().is_some_and(|m| m.page < 2),
        Mode::Tape => false,
        _ => v.picture_page == 0 && v.sound.engine == reel_dsp::Kind::Phase,
    };
    let cramped = labelled && pic.height() < 5.0 * MIN_SIZE;
    if l.grid() && (recording || v.tempo.is_some() || com.is_some() || path.is_some() || cramped) {
        // These take the empty strip under the picture.
        pic.max.y = inner.bottom();
    }
    if let Some(f) = v.folders.as_ref().filter(|_| l.grid()) {
        super::folder_pictures::draw(pen, Rect::from_min_max(pic.min, inner.max), f, l.unit);
    } else if let Some(c) = com {
        super::com_pictures::draw(pen, pic, c, l.unit);
    } else if let Some(stages) = path {
        super::path_pictures::draw(pen, pic, stages, l.unit);
    } else if let Some(t) = v.tape.as_ref().filter(|_| l.grid() && v.tempo.is_none() && v.seq.is_none()) {
        let top = Rect::from_min_max(pic.min, pos2(pic.right(), l.lanes().top() - 2.0));
        let end = if v.audio_ok { head.right() } else { head.right() - l.unit * 4.0 - 4.0 };
        let counter = Rect::from_min_max(head.min, pos2(end, head.bottom()));
        pen.text(counter, &t.counter, l.unit, TEXT, Align2::RIGHT_CENTER, 1);
        pictures::reels(pen.painter, top, t, v.time as f32);
        pictures::lanes(pen.painter, l.lanes(), t);
    } else if pic.height() > 20.0 {
        pictures::draw(pen.painter, pic, v, l.unit);
    }
    // The title's row says the output is split; other notices leave that half of it free.
    if let Some(b) = v.banner.as_ref().filter(|b| !l.grid() && b.title != crate::panel::record::SPLIT) {
        // Only a large notice may cover the picture; any other keeps to the title's row.
        let b = crate::panel::record::Banner { slim: !b.big, ..b.clone() };
        let half = Rect::from_min_max(inner.min, pos2(left.right(), inner.bottom()));
        super::banner::draw(pen, if v.split && b.slim { half } else { inner }, &b, l.unit, v.time);
    }
    if l.grid() {
        return;
    }
    let vel_w = (inner.width() * 0.28).min(140.0);
    let status = Rect::from_min_max(foot.min, pos2(foot.right() - vel_w - 6.0, foot.bottom()));
    let vel = Rect::from_min_max(pos2(foot.right() - vel_w, foot.top()), foot.max);
    let colour = if v.status.starts_with("No sound") || v.status.starts_with("Cannot") { WARN } else { TEXT };
    pen.text(status, &v.status, l.unit * 0.92, colour, Align2::LEFT_BOTTOM, 2);
    let meter = if v.audio_ok { v.velocity.clone().unwrap_or_default() } else { "no output".into() };
    pen.text(vel, &meter, l.unit * 0.85, if v.audio_ok { DIM } else { WARN }, Align2::RIGHT_BOTTOM, 2);
    if v.audio_ok && v.level > 0.0005 {
        let h = (vel.height() * 0.3).max(3.0);
        let bar =
            Rect::from_min_size(pos2(vel.left(), vel.top()), vec2(vel.width() * (v.level * 2.0).min(1.0), h.min(4.0)));
        pen.painter.rect_filled(bar, CornerRadius::same(1), hue(crate::panel::Hue::Green));
    }
}

fn encoder(pen: &mut Pen, r: Rect, v: &View, i: usize, unit: f32) {
    let e = &v.encoders[i];
    let colour = hue(e.hue);
    pen.frame(r, KEY.gamma_multiply(0.7), if e.dead { KEY } else { colour.gamma_multiply(0.6) });
    let inner = r.shrink(6.0);
    if let Some(help) = &v.help {
        let (name_r, rest) = (Rect::from_min_size(inner.min, vec2(inner.width(), unit * 1.3)), inner);
        pen.text(name_r, &e.name, unit, colour, Align2::LEFT_TOP, 1);
        let body = Rect::from_min_max(pos2(rest.left(), name_r.bottom() + 2.0), rest.max);
        pen.text(body, &help[i], unit * 0.9, TEXT, Align2::LEFT_TOP, 6);
        return;
    }
    let text_h = unit * 2.6 + if e.other.is_some() { unit * 1.1 } else { 0.0 };
    let ring_area = Rect::from_min_max(inner.min, pos2(inner.right(), inner.bottom() - text_h));
    let radius = (ring_area.width().min(ring_area.height()) * 0.42).max(6.0);
    pen.ring(ring_area.center(), radius, e.position, colour, e.dead);
    let mut y = ring_area.bottom();
    let line = |y: f32, h: f32| Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), h));
    pen.text(line(y, unit * 1.3), &e.name, unit * 0.95, if e.dead { DIM } else { colour }, Align2::CENTER_CENTER, 1);
    y += unit * 1.3;
    pen.text(line(y, unit * 1.3), &e.value, unit * 1.05, if e.dead { DIM } else { TEXT }, Align2::CENTER_CENTER, 1);
    y += unit * 1.3;
    if let Some((n, val)) = &e.other {
        let (r, both) = (line(y, unit * 1.1), format!("{n} {val}"));
        let said = if pen.fits(r, &both, 1) { &both } else { n };
        pen.text(r, said, unit * 0.8, DIM, Align2::CENTER_CENTER, 1);
    }
}

fn keyboard(pen: &mut Pen, l: &Layout, v: &View) {
    let keys = l.keys();
    for black in [false, true] {
        for (k, r, b) in keys.iter().rev().filter(|(_, _, b)| *b == black) {
            let held = v.held.contains(&((v.base_note + k).clamp(0, 127) as u8));
            let fill = match (b, held) {
                (_, true) => hue(crate::panel::Hue::Blue),
                (false, false) => Color32::from_rgb(214, 216, 220),
                (true, false) => Color32::from_rgb(30, 32, 38),
            };
            pen.painter.rect(*r, CornerRadius::same(4), fill, Stroke::new(1.0, BG), egui::StrokeKind::Inside);
            if !b && k % 12 == 0 {
                let label = Rect::from_min_max(pos2(r.left(), r.bottom() - l.unit * 1.6), r.max);
                pen.text(label, &note_name(v.base_note + k), l.unit * 0.8, DARK_TEXT, Align2::CENTER_CENTER, 1);
            }
        }
    }
}

fn sheet(pen: &mut Pen, l: &Layout, list: &ListView, scroll: f32) {
    let s = l.sheet;
    pen.painter.rect_filled(s.expand(1.0), CornerRadius::ZERO, BG);
    pen.painter.rect_filled(s, CornerRadius::same(8), Color32::from_rgb(30, 34, 42));
    let inside = s.contains_rect(l.sheet_close);
    let right = if inside { l.sheet_close.left() - 6.0 } else { s.right() - 12.0 };
    let title = Rect::from_min_max(s.min + vec2(12.0, 0.0), pos2(right, s.top() + l.sheet_title()));
    if !l.place_on_top {
        pen.text(title, &list.title, l.unit * 1.1, TEXT, Align2::LEFT_CENTER, 1);
    } else if let Some(place) = list.rows.first() {
        row(pen, l, place, title.with_min_x(s.left() + 6.0).shrink2(vec2(0.0, 2.0)), KEY);
    }
    if inside {
        pen.button(l.sheet_close.shrink(4.0), "Close", KEY, TEXT, l.unit);
    }
    let body = Rect::from_min_max(pos2(s.left(), body_top(l)), s.max);
    let painter = pen.painter.with_clip_rect(body);
    let mut inner = Pen { painter: &painter, log: &mut *pen.log };
    for (i, (item, cell)) in list.rows.iter().zip(row_rects(l, list)).enumerate().skip(usize::from(l.place_on_top)) {
        let cell = cell.translate(vec2(body.left(), body.top() - scroll));
        if cell.bottom() < body.top() || cell.top() > body.bottom() {
            continue;
        }
        let r = Rect::from_min_max(cell.min + vec2(6.0, 0.0), cell.max - vec2(6.0, 4.0));
        if left_out(l, item) {
            continue;
        }
        if item.heading {
            let (colour, rows) = if item.tall { (TEXT, 3) } else { (DIM, 1) };
            inner.text(r.shrink2(vec2(6.0, 0.0)), &item.label, l.unit * 0.95, colour, Align2::LEFT_BOTTOM, rows);
            continue;
        }
        let fill = if i == list.sel { Color32::from_rgb(64, 74, 96) } else { KEY };
        row(&mut inner, l, item, r, fill);
    }
}

/// One row of a list: its mark, its words, and its detail at the right.
fn row(pen: &mut Pen, l: &Layout, row: &ListRow, r: Rect, fill: Color32) {
    pen.painter.rect_filled(r, CornerRadius::same(6), fill);
    let dot = pos2(r.left() + 14.0, r.center().y);
    if row.mark {
        pen.painter.circle_filled(dot, 6.0, if row.dim { WARN } else { hue(crate::panel::Hue::Green) });
    } else if row.choice {
        pen.painter.circle_stroke(dot, 6.0, Stroke::new(1.5, DIM));
    }
    let text_r = Rect::from_min_max(pos2(r.left() + 28.0, r.top() + 2.0), pos2(r.right() - 8.0, r.bottom() - 2.0));
    let colour = if row.dim { DIM } else { TEXT };
    if row.detail.is_empty() {
        pen.text(text_r, &row.label, l.unit, colour, Align2::LEFT_CENTER, 2);
        return;
    }
    let split = text_r.left() + text_r.width() * 0.55;
    let left = Rect::from_min_max(text_r.min, pos2(split - 6.0, text_r.bottom()));
    let right = Rect::from_min_max(pos2(split, text_r.top()), text_r.max);
    pen.text(left, &row.label, l.unit, colour, Align2::LEFT_CENTER, 2);
    let detail_colour = if row.value { hue(crate::panel::Hue::Green) } else { DIM };
    pen.text(right, &row.detail, l.unit * 0.85, detail_colour, Align2::RIGHT_CENTER, 2);
}

fn left_out(l: &Layout, r: &ListRow) -> bool {
    l.place_on_top && r.spare
}

/// Where each row of a list sits, relative to the top left of the list's body before scrolling.
/// Headings span the sheet; other rows fill the columns left to right. A place kept in the title's
/// row is above that corner.
pub fn row_rects(l: &Layout, list: &ListView) -> Vec<Rect> {
    let cols = l.sheet_columns();
    let w = l.sheet.width();
    let cw = w / cols as f32;
    let (mut y, mut col) = (0.0, 0);
    let mut out = Vec::with_capacity(list.rows.len());
    for (i, r) in list.rows.iter().enumerate() {
        if i == 0 && l.place_on_top {
            let h = l.sheet_title() + 2.0;
            out.push(Rect::from_min_size(pos2(0.0, -h), vec2(w, h)));
            continue;
        }
        if r.heading {
            if col > 0 {
                y += l.row_height();
                col = 0;
            }
            let h = match r {
                _ if left_out(l, r) => 0.0,
                r if r.tall => l.unit * 3.8,
                _ => l.unit * 1.8,
            };
            out.push(Rect::from_min_size(pos2(0.0, y), vec2(w, h)));
            y += h;
            continue;
        }
        // In a low sheet's narrow columns, a row with something to say takes the whole width.
        let wide = l.place_on_top && !r.detail.is_empty();
        if wide && col > 0 {
            y += l.row_height();
            col = 0;
        }
        out.push(Rect::from_min_size(pos2(col as f32 * cw, y), vec2(if wide { w } else { cw }, l.row_height())));
        col += 1;
        if wide || col == cols {
            col = 0;
            y += l.row_height();
        }
    }
    out
}

fn body_top(l: &Layout) -> f32 {
    l.sheet.top() + l.sheet_title() + 2.0
}

fn visible(l: &Layout) -> f32 {
    (l.sheet.bottom() - body_top(l)).max(l.row_height())
}

fn total(l: &Layout, list: &ListView) -> f32 {
    row_rects(l, list).iter().fold(0.0, |m, r| m.max(r.bottom()))
}

/// The list row under `p`, given the scroll offset.
pub fn row_at(l: &Layout, list: &ListView, scroll: f32, p: egui::Pos2) -> Option<usize> {
    if !l.sheet.contains(p) {
        return None;
    }
    if p.y < body_top(l) {
        return l.place_on_top.then_some(0);
    }
    let q = pos2(p.x - l.sheet.left(), p.y - body_top(l) + scroll);
    row_rects(l, list).iter().position(|r| r.contains(q))
}

/// Where row `i` is on screen now, if any of it is in view.
pub fn row_on_screen(l: &Layout, list: &ListView, scroll: f32, i: usize) -> Option<Rect> {
    if i == 0 && l.place_on_top {
        return Some(Rect::from_min_max(l.sheet.min, pos2(l.sheet_close.left(), body_top(l))));
    }
    let r = row_rects(l, list).get(i)?.translate(vec2(l.sheet.left(), body_top(l) - scroll));
    let body = Rect::from_min_max(pos2(l.sheet.left(), body_top(l)), l.sheet.max);
    let seen = r.intersect(body);
    (seen.height() > 0.0 && seen.width() > 0.0).then_some(seen)
}

/// The scroll offset that keeps row `sel` in view, with the heading above it where it fits.
pub fn follow(l: &Layout, list: &ListView, scroll: f32) -> f32 {
    let rects = row_rects(l, list);
    let Some(r) = rects.get(list.sel) else { return 0.0 };
    let heading = (0..list.sel).rev().find(|&k| list.rows[k].heading).map(|k| rects[k]);
    let top = heading.filter(|h| h.bottom() >= r.top() - 0.5).map_or(r.top(), |h| h.top());
    let vis = visible(l);
    let s = if top < scroll {
        top
    } else if r.bottom() > scroll + vis {
        r.bottom() - vis
    } else {
        scroll
    };
    clamp_scroll(l, list, s)
}

pub fn clamp_scroll(l: &Layout, list: &ListView, scroll: f32) -> f32 {
    scroll.clamp(0.0, (total(l, list) - visible(l)).max(0.0))
}
