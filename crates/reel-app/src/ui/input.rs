//! Turns window events into panel actions. Each finger, the mouse and each key holds what it
//! pressed until it lets go. While fingers are on the screen, the mouse egui emulates from the
//! first finger is ignored, so a touch never plays twice.
//!
//! Fingers read straight from the touchscreen ([`PanelInput::direct`]) act the same way. While
//! they own touch, window touches are only counted: they grab nothing and their cancel
//! releases nothing.

use super::draw;
use super::layout::Layout;
use crate::panel::{Action, Control, RowAction, Source, View};
use crate::touch::Hand;
use crate::touch::log::Landed;
use egui::{Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, TouchPhase};
use std::collections::{HashMap, HashSet};

/// Points of vertical drag per encoder step.
pub const DRAG_STEP: f32 = 8.0;
/// Movement before a press counts as a drag rather than a tap.
pub const SLOP: f32 = 6.0;
/// Points of wheel scroll per encoder step.
pub const WHEEL_STEP: f32 = 24.0;
/// Seconds after the last touch during which mouse events are taken as the emulated finger.
const TOUCH_QUIET: f64 = 0.5;
/// Marks the touch ids of fingers read from the touchscreen itself, apart from the window's.
pub const DIRECT_TOUCH: u64 = 1 << 63;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    Key(i32),
    Control(Control),
    Encoder { i: usize, start: f32, steps: i32, moved: bool },
    List { start: f32, scroll: f32, moved: bool },
    Lane(usize),
    Nothing,
}

#[derive(Default)]
pub struct PanelInput {
    grabs: HashMap<Source, Grab>,
    keys: HashMap<Key, Source>,
    held_controls: HashMap<Key, Control>,
    shift: bool,
    command: bool,
    wheel: f32,
    /// The encoder the wheel's leftover movement belongs to.
    wheel_on: Option<usize>,
    last_touch: Option<f64>,
    hover: Option<Pos2>,
    pub list_scroll: f32,
    /// The direct path plays; window touches only calibrate.
    direct_owns: bool,
    /// Window touches down while the direct path plays.
    counted: HashSet<u64>,
    /// Where each direct finger was last, for a list tap at its lift.
    direct_at: HashMap<u64, Pos2>,
    /// The direct fingers that went down in the last `direct` call, and what each landed on.
    pub direct_downs: Vec<(u64, Landed)>,
}

/// What a touch lands on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Learn(crate::panel::learn::Nav),
    Typing(Option<char>),
    SheetClose,
    Sheet,
    ListKey(usize),
    Key(i32, f32),
    Encoder(usize),
    Control(Control),
    Step(usize),
    Lane(usize, f32),
}

fn target(l: &Layout, v: &View, p: Pos2) -> Option<Target> {
    if let Some(n) = &v.naming
        && l.type_area().contains(p)
    {
        return Some(Target::Typing(l.type_keys(n.caps).into_iter().find(|k| k.rect.contains(p)).map(|k| k.ch)));
    }
    if let Some(n) = super::learn::at(l, v, p) {
        return Some(Target::Learn(n));
    }
    let list = v.list.is_some();
    if list && l.sheet_close.contains(p) {
        return Some(Target::SheetClose);
    }
    if list && l.sheet.contains(p) {
        return Some(Target::Sheet);
    }
    if list && l.list_keys.contains(p) {
        let at = l.list_key_rects().iter().position(|r| r.contains(p)).filter(|i| *i < v.list_keys.len());
        return at.map(Target::ListKey);
    }
    if let Some((key, at)) = l.key_at(p) {
        return Some(Target::Key(key, at));
    }
    if let Some(i) = l.encoder_at(p) {
        return Some(Target::Encoder(i));
    }
    if let Some(c) = l.control_at(p) {
        return Some(Target::Control(c));
    }
    let steps = v.seq.as_ref().is_some_and(|s| s.kind == Some(reel_core::seq::SeqKind::Steps));
    if steps
        && !list
        && let Some(i) = super::seq_pictures::cell_at(l.picture(), p)
    {
        return Some(Target::Step(i));
    }
    if v.tape.is_some()
        && !list
        && let Some((lane, at)) = l.lane_at(p)
    {
        return Some(Target::Lane(lane, at));
    }
    None
}

/// What a touch at `p` lands on, named for the touch log; None for nothing.
pub fn hit_name(l: &Layout, v: &View, p: Pos2) -> Option<String> {
    Some(match target(l, v, p)? {
        Target::Learn(n) => format!("learn {n:?}"),
        Target::Typing(_) => "typing".into(),
        Target::SheetClose => Control::Menu.label(),
        Target::Sheet => "list".into(),
        Target::ListKey(i) => v.list_keys[i].label.clone(),
        Target::Key(k, _) => format!("key {k}"),
        Target::Encoder(i) => format!("encoder {}", i + 1),
        Target::Control(c) => c.label(),
        Target::Step(i) => format!("step {}", i + 1),
        Target::Lane(lane, _) => format!("lane {}", lane + 1),
    })
}

const NOTE_KEYS: [Key; 17] = [
    Key::A,
    Key::W,
    Key::S,
    Key::E,
    Key::D,
    Key::F,
    Key::T,
    Key::G,
    Key::Y,
    Key::H,
    Key::U,
    Key::J,
    Key::K,
    Key::O,
    Key::L,
    Key::P,
    Key::Semicolon,
];

const ENCODER_KEYS: [(Key, usize, i32); 8] = [
    (Key::C, 0, -1),
    (Key::V, 0, 1),
    (Key::B, 1, -1),
    (Key::N, 1, 1),
    (Key::M, 2, -1),
    (Key::Comma, 2, 1),
    (Key::Period, 3, -1),
    (Key::Slash, 3, 1),
];

/// The panel control a computer key stands for.
pub fn control_key(key: Key) -> Option<Control> {
    use crate::panel::Mode;
    Some(match key {
        Key::F1 => Control::T(0),
        Key::F2 => Control::T(1),
        Key::F3 => Control::T(2),
        Key::F4 => Control::T(3),
        Key::F5 => Control::Mode(Mode::Synth),
        Key::F6 => Control::Mode(Mode::Drum),
        Key::F7 => Control::Mode(Mode::Tape),
        Key::F8 => Control::Mode(Mode::Mixer),
        Key::Tab => Control::Menu,
        Key::Escape => Control::Back,
        Key::Backtick => Control::Help,
        Key::Z => Control::OctaveDown,
        Key::X => Control::OctaveUp,
        Key::Num1 => Control::Sound(0),
        Key::Num2 => Control::Sound(1),
        Key::Num3 => Control::Sound(2),
        Key::Num4 => Control::Sound(3),
        Key::Num5 => Control::Sound(4),
        Key::Num6 => Control::Sound(5),
        Key::Num7 => Control::Sound(6),
        Key::Num8 => Control::Sound(7),
        Key::Space => Control::Play,
        Key::R => Control::Rec,
        Key::Num9 => Control::Lift,
        Key::Num0 => Control::Drop,
        Key::Minus => Control::Split,
        Key::Home => Control::ToStart,
        Key::End => Control::ToEnd,
        Key::F9 => Control::Sample,
        Key::F10 => Control::Tempo,
        Key::F11 => Control::Seq,
        Key::Backslash => Control::Output,
        _ => return None,
    })
}

/// F12 opens the lessons, or leaves the one running; Page Up and Page Down go back a step
/// and skip one.
fn learn_key(key: Key, v: &View) -> Option<crate::panel::learn::Nav> {
    use crate::panel::learn::Nav;
    let lesson = v.learn.iter().any(|(n, _)| *n == Nav::Quit);
    match key {
        Key::F12 if lesson => Some(Nav::Quit),
        Key::F12 => Some(Nav::List),
        Key::PageUp if lesson => Some(Nav::Back),
        Key::PageDown if lesson => Some(Nav::Skip),
        _ => None,
    }
}

/// With Alt (Option), the number row stands for the hardware's row of keys from the left:
/// 1 to 4 the modes, 5 to 8 T1 to T4, 9 the sequencer.
pub fn row_key(key: Key) -> Option<Control> {
    use crate::panel::Mode;
    let digits = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
    let i = digits.iter().position(|k| *k == key)?;
    Some(match i {
        0..4 => Control::Mode(Mode::ALL[i]),
        4..8 => Control::T(i - 4),
        _ => Control::Seq,
    })
}

/// The semitone a note key plays above the strip's first C.
pub fn note_key(key: Key) -> Option<i32> {
    NOTE_KEYS.iter().position(|k| *k == key).map(|i| i as i32)
}

fn plain(m: &Modifiers) -> bool {
    !(m.ctrl || m.alt || m.command || m.mac_cmd || m.shift)
}

impl PanelInput {
    /// Lets go of everything held (focus lost).
    pub fn release_all(&mut self) -> Vec<Action> {
        let mut out = Vec::new();
        for (src, g) in self.grabs.drain() {
            match g {
                Grab::Key(_) => out.push(Action::KeyUp { source: src }),
                Grab::Control(c) => out.push(Action::Release(c)),
                _ => {}
            }
        }
        self.counted.clear();
        self.direct_at.clear();
        self.release_keys(&mut out);
        if self.shift {
            self.shift = false;
            out.push(Action::Release(Control::Shift));
        }
        out
    }

    pub fn handle(&mut self, events: &[Event], mods: Modifiers, now: f64, l: &Layout, v: &View) -> Vec<Action> {
        let mut out = Vec::new();
        let touching = events.iter().any(|e| matches!(e, Event::Touch { .. }));
        if touching {
            self.last_touch = Some(now);
        }
        let quiet = self.last_touch.is_some_and(|t| now - t < TOUCH_QUIET)
            || !self.counted.is_empty()
            || self.grabs.keys().any(|s| matches!(s, Source::Touch(_)));
        for e in events {
            if let Event::PointerMoved(p) | Event::PointerButton { pos: p, .. } | Event::Touch { pos: p, .. } = e {
                self.hover = Some(*p);
            }
            match e {
                Event::Touch { id, phase, pos, .. } => {
                    let src = Source::Touch(id.0);
                    if self.counted.contains(&id.0)
                        || (self.direct_owns && *phase == TouchPhase::Start && !self.grabs.contains_key(&src))
                    {
                        if matches!(phase, TouchPhase::End | TouchPhase::Cancel) {
                            self.counted.remove(&id.0);
                        } else {
                            self.counted.insert(id.0);
                        }
                        continue;
                    }
                    match phase {
                        TouchPhase::Start => self.down(src, *pos, l, v, &mut out),
                        TouchPhase::Move => self.moved(src, *pos, l, v, &mut out),
                        TouchPhase::End | TouchPhase::Cancel => self.up(src, *pos, l, v, &mut out),
                    }
                }
                Event::PointerButton { pos, button: PointerButton::Primary, pressed, .. } if !quiet => {
                    if *pressed {
                        self.down(Source::Mouse, *pos, l, v, &mut out);
                    } else {
                        self.up(Source::Mouse, *pos, l, v, &mut out);
                    }
                }
                Event::PointerMoved(pos) if !quiet => self.moved(Source::Mouse, *pos, l, v, &mut out),
                Event::PointerGone => match self.grabs.remove(&Source::Mouse) {
                    Some(Grab::Key(_)) => out.push(Action::KeyUp { source: Source::Mouse }),
                    Some(Grab::Control(c)) => out.push(Action::Release(c)),
                    _ => {}
                },
                Event::MouseWheel { unit, delta, modifiers, .. } => {
                    let dy = if delta.y == 0.0 && modifiers.shift { delta.x } else { delta.y };
                    self.wheel(*unit, dy, l, v, &mut out);
                }
                Event::Key { key, physical_key, pressed, repeat, modifiers } => {
                    self.modifiers(modifiers, v.typing, &mut out);
                    self.key(physical_key.unwrap_or(*key), *pressed, *repeat, modifiers, v, &mut out);
                }
                Event::Text(t) if v.typing => out.extend(t.chars().map(Action::Type)),
                Event::WindowFocused(false) => out.extend(self.release_all()),
                _ => {}
            }
        }
        self.modifiers(&mods, v.typing, &mut out);
        out
    }

    /// SHIFT on the computer keyboard works like the panel's SHIFT: held, or tapped to latch.
    /// While a name is typed, Shift makes capitals and is not the panel's SHIFT.
    pub fn modifiers(&mut self, m: &Modifiers, typing: bool, out: &mut Vec<Action>) {
        let command = m.ctrl || m.alt || m.command || m.mac_cmd;
        if command && !self.command {
            self.release_keys(out);
        }
        self.command = command;
        if m.shift != self.shift {
            self.shift = m.shift;
            if typing {
                return;
            }
            out.push(if m.shift { Action::Press(Control::Shift) } else { Action::Release(Control::Shift) });
        }
    }

    fn down(&mut self, src: Source, p: Pos2, l: &Layout, v: &View, out: &mut Vec<Action>) {
        let grab = match target(l, v, p) {
            Some(Target::Typing(ch)) => {
                out.extend(ch.map(Action::Type));
                Grab::Nothing
            }
            Some(Target::Learn(n)) => {
                out.push(Action::Learn(n));
                Grab::Nothing
            }
            Some(Target::SheetClose) => {
                out.push(Action::Press(Control::Menu));
                Grab::Control(Control::Menu)
            }
            Some(Target::Sheet) => Grab::List { start: p.y, scroll: self.list_scroll, moved: false },
            Some(Target::ListKey(i)) => {
                out.extend(v.list_keys[i].does.iter().cloned());
                Grab::Nothing
            }
            Some(Target::Key(key, at)) => {
                out.push(Action::KeyDown { key, source: src, position: Some(at) });
                Grab::Key(key)
            }
            Some(Target::Encoder(i)) => Grab::Encoder { i, start: p.y, steps: 0, moved: false },
            Some(Target::Control(c)) => {
                out.push(Action::Press(c));
                Grab::Control(c)
            }
            Some(Target::Step(i)) => {
                out.push(Action::SeqTap(i));
                Grab::Nothing
            }
            Some(Target::Lane(lane, at)) => {
                out.push(Action::TapeTouch { lane, at, first: true });
                Grab::Lane(lane)
            }
            None => Grab::Nothing,
        };
        self.grabs.insert(src, grab);
    }

    /// Window touches down now, playing or only counted.
    pub fn window_touches(&self) -> usize {
        let playing = self.grabs.keys().filter(|s| matches!(s, Source::Touch(id) if id & DIRECT_TOUCH == 0)).count();
        playing + self.counted.len()
    }

    /// Whether window touches play (false) or only calibrate (true); set by the direct path
    /// once a frame, before `handle`.
    pub fn set_direct_owns(&mut self, owns: bool) {
        self.direct_owns = owns;
    }

    /// This frame's fingers from the touchscreen read directly, before `handle`.
    pub fn direct(&mut self, hands: &[Hand], l: &Layout, v: &View) -> Vec<Action> {
        self.direct_downs.clear();
        let mut out = Vec::new();
        for hand in hands {
            match *hand {
                Hand::Down { id, pos, .. } => {
                    let src = Source::Touch(DIRECT_TOUCH | id);
                    self.abort(src, &mut out);
                    self.direct_at.insert(id, pos);
                    self.down(src, pos, l, v, &mut out);
                    let hit = hit_name(l, v, pos).unwrap_or_default();
                    self.direct_downs.push((id, Landed { hit }));
                }
                Hand::Move { id, pos, .. } => {
                    if let Some(at) = self.direct_at.get_mut(&id) {
                        *at = pos;
                        self.moved(Source::Touch(DIRECT_TOUCH | id), pos, l, v, &mut out);
                    }
                }
                Hand::Up { id } => {
                    if let Some(p) = self.direct_at.remove(&id) {
                        self.up(Source::Touch(DIRECT_TOUCH | id), p, l, v, &mut out);
                    }
                }
                Hand::Abort { id } => {
                    self.direct_at.remove(&id);
                    self.abort(Source::Touch(DIRECT_TOUCH | id), &mut out);
                }
            }
        }
        out
    }

    /// Lets go of what `src` holds without finishing its gesture: no encoder push, no row tap.
    fn abort(&mut self, src: Source, out: &mut Vec<Action>) {
        match self.grabs.remove(&src) {
            Some(Grab::Key(_)) => out.push(Action::KeyUp { source: src }),
            Some(Grab::Control(c)) => out.push(Action::Release(c)),
            _ => {}
        }
    }

    fn moved(&mut self, src: Source, p: Pos2, l: &Layout, v: &View, out: &mut Vec<Action>) {
        let Some(g) = self.grabs.get_mut(&src) else { return };
        match g {
            Grab::Key(k) => {
                if let Some((key, at)) = l.key_at(p)
                    && key != *k
                {
                    *k = key;
                    out.push(Action::KeySlide { key, source: src, position: Some(at) });
                }
            }
            Grab::Encoder { i, start, steps, moved } => {
                let dy = *start - p.y;
                if dy.abs() > SLOP {
                    *moved = true;
                }
                let want = (dy / DRAG_STEP).trunc() as i32;
                if want != *steps {
                    out.push(Action::Turn { encoder: *i, steps: want - *steps });
                    *steps = want;
                }
            }
            Grab::Lane(lane) => {
                let r = l.lanes();
                let at = ((p.x - r.left()) / r.width().max(1.0)).clamp(0.0, 1.0);
                out.push(Action::TapeTouch { lane: *lane, at, first: false });
            }
            Grab::List { start, scroll, moved } => {
                let dy = *start - p.y;
                if dy.abs() > SLOP {
                    *moved = true;
                }
                if *moved && let Some(list) = &v.list {
                    self.list_scroll = draw::clamp_scroll(l, list, *scroll + dy);
                }
            }
            _ => {}
        }
    }

    fn up(&mut self, src: Source, p: Pos2, l: &Layout, v: &View, out: &mut Vec<Action>) {
        match self.grabs.remove(&src) {
            Some(Grab::Key(_)) => out.push(Action::KeyUp { source: src }),
            Some(Grab::Control(c)) => out.push(Action::Release(c)),
            Some(Grab::Encoder { i, moved: false, .. }) => {
                out.push(Action::Press(Control::Encoder(i)));
                out.push(Action::Release(Control::Encoder(i)));
            }
            Some(Grab::List { moved: false, .. }) => {
                if let Some(list) = &v.list
                    && let Some(i) = draw::row_at(l, list, self.list_scroll, p)
                {
                    out.push(Action::Row(RowAction::Tap(i)));
                }
            }
            _ => {}
        }
    }

    fn wheel(&mut self, unit: MouseWheelUnit, dy: f32, l: &Layout, v: &View, out: &mut Vec<Action>) {
        let points = match unit {
            MouseWheelUnit::Point => dy,
            MouseWheelUnit::Line => dy * WHEEL_STEP,
            MouseWheelUnit::Page => dy * WHEEL_STEP * 10.0,
        };
        let pointer = self.hover;
        if let Some(list) = &v.list
            && pointer.is_none_or(|p| l.sheet.contains(p))
        {
            self.list_scroll = draw::clamp_scroll(l, list, self.list_scroll - points);
            return;
        }
        let Some(i) = pointer.and_then(|p| l.encoder_at(p)) else { return };
        if self.wheel_on != Some(i) {
            self.wheel_on = Some(i);
            self.wheel = 0.0;
        }
        self.wheel += points;
        let steps = (self.wheel / WHEEL_STEP).trunc() as i32;
        if steps != 0 {
            self.wheel -= steps as f32 * WHEEL_STEP;
            out.push(Action::Turn { encoder: i, steps });
        }
    }

    fn key(&mut self, key: Key, pressed: bool, repeat: bool, m: &Modifiers, v: &View, out: &mut Vec<Action>) {
        if !pressed {
            if let Some(c) = self.held_controls.remove(&key) {
                out.push(Action::Release(c));
            } else if let Some(src) = self.keys.remove(&key) {
                out.push(Action::KeyUp { source: src });
            }
            return;
        }
        if v.typing {
            match key {
                Key::Backspace => out.push(Action::Type('\u{8}')),
                Key::Enter => out.push(Action::Type('\n')),
                Key::Escape => out.push(Action::Type('\u{1b}')),
                _ => {}
            }
            return;
        }
        if m.ctrl || m.command || m.mac_cmd {
            if key == Key::Z && !repeat {
                out.push(Action::Press(if m.shift { Control::Redo } else { Control::Undo }));
            }
            return;
        }
        if m.alt {
            let arrow = match key {
                Key::ArrowLeft => Some(Control::OctaveDown),
                Key::ArrowRight => Some(Control::OctaveUp),
                _ => None,
            };
            if let Some(c) = row_key(key).or(arrow) {
                self.press_key(key, c, repeat, out);
            }
            return;
        }
        if let Some((_, i, d)) = ENCODER_KEYS.iter().find(|(k, _, _)| *k == key) {
            out.push(Action::Turn { encoder: *i, steps: *d });
            return;
        }
        if let Some(d) = [Key::OpenBracket, Key::CloseBracket].iter().position(|k| *k == key) {
            out.push(Action::Turn { encoder: crate::panel::VOLUME, steps: 2 * d as i32 - 1 });
            return;
        }
        let list = v.list.is_some();
        let row = match key {
            Key::ArrowUp if list => Some(RowAction::Move(-1)),
            Key::ArrowDown if list => Some(RowAction::Move(1)),
            Key::ArrowLeft if list => Some(RowAction::Change(-1)),
            Key::ArrowRight if list => Some(RowAction::Change(1)),
            Key::Enter if list => Some(RowAction::Activate),
            _ => None,
        };
        if let Some(r) = row {
            out.push(Action::Row(r));
            return;
        }
        if let Some(n) = learn_key(key, v) {
            if !repeat {
                out.push(Action::Learn(n));
            }
            return;
        }
        let control = match key {
            Key::ArrowLeft => Some(Control::OctaveDown),
            Key::ArrowRight => Some(Control::OctaveUp),
            Key::ArrowUp => Some(Control::Lift),
            Key::ArrowDown => Some(Control::Drop),
            Key::Enter => Some(Control::Encoder(0)),
            k => control_key(k),
        };
        if let Some(c) = control {
            self.press_key(key, c, repeat, out);
            return;
        }
        let Some(semi) = note_key(key) else { return };
        let src = Source::Key(semi as u32);
        if !repeat && plain(m) && !self.keys.contains_key(&key) {
            self.keys.insert(key, src);
            out.push(Action::KeyDown { key: semi, source: src, position: None });
        }
    }

    fn press_key(&mut self, key: Key, c: Control, repeat: bool, out: &mut Vec<Action>) {
        if !repeat && !self.held_controls.contains_key(&key) {
            self.held_controls.insert(key, c);
            out.push(Action::Press(c));
        }
    }

    /// Lets go of every computer key held: a key-up may never come once Ctrl, Alt or Cmd is down.
    fn release_keys(&mut self, out: &mut Vec<Action>) {
        for (_, c) in self.held_controls.drain() {
            out.push(Action::Release(c));
        }
        for (_, src) in self.keys.drain() {
            out.push(Action::KeyUp { source: src });
        }
    }
}
