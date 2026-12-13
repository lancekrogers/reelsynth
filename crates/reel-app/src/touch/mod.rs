//! Touch read straight from the touchscreen, so the compositor cannot cancel a third finger.
//!
//! The window still gets the first touches; each window touch-down is paired with the device
//! touch-down nearest in time to learn the device-to-window map. Until that map is trusted the
//! window path plays; after, the device path does and window touches only calibrate.
//!
//! [`Touch::poll`] owns that decision and hands back the device's contacts in window points.
//! The reader itself is only built for Linux; elsewhere the window path is the only one.

pub mod calib;
pub mod fit;
#[cfg(target_os = "linux")]
mod linux;
pub mod log;
pub mod mt;
pub mod saved;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use egui::{Event, Pos2, Rect, TouchPhase, Vec2, pos2};

use calib::{Calibrator, NEEDED};
use fit::Point;
use mt::{Contact, Phase};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    Window,
    Direct,
    #[default]
    Auto,
}

impl Mode {
    pub fn parse(s: &str) -> Result<Mode, String> {
        match s {
            "window" => Ok(Mode::Window),
            "direct" => Ok(Mode::Direct),
            "auto" => Ok(Mode::Auto),
            other => Err(format!("--touch: expected window, direct or auto, not {other}")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Options {
    pub mode: Mode,
    pub device: Option<PathBuf>,
    /// Appends a line per touchscreen contact down and up (`--touch-log`).
    pub log: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeviceInfo {
    pub name: String,
    pub path: String,
    pub slots: usize,
    /// Physical width over height of the panel in its own axes.
    pub aspect: f64,
}

#[derive(Debug)]
pub enum Msg {
    Opened(DeviceInfo),
    Frame { contacts: Vec<Contact>, seen: Instant },
    Lost(String),
    Unavailable(String),
}

#[derive(Debug)]
enum Path {
    Starting,
    Window(String),
    Direct(DeviceInfo),
}

/// What the touch path needs to know about the window each frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub size: Vec2,
    pub ppp: f32,
    pub focused: bool,
    /// Window position on screen, where the platform reports it (never on Wayland).
    pub origin: Option<Pos2>,
}

impl Viewport {
    pub fn read(i: &egui::InputState) -> Viewport {
        Viewport {
            size: i.viewport_rect().size(),
            ppp: i.pixels_per_point(),
            focused: i.focused,
            origin: i.viewport().inner_rect.map(|r| r.min),
        }
    }
}

/// A device contact the window should act on, in window points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hand {
    Down {
        id: u64,
        pos: Pos2,
        force: Option<f64>,
        area: Option<f64>,
    },
    Move {
        id: u64,
        pos: Pos2,
        force: Option<f64>,
        area: Option<f64>,
    },
    Up {
        id: u64,
    },
    /// Let go without finishing the gesture: focus or the device was lost.
    Abort {
        id: u64,
    },
}

#[derive(Debug)]
pub struct Touch {
    options: Options,
    started: bool,
    rx: Option<Receiver<Msg>>,
    path: Path,
    pub calib: Calibrator,
    direct_owns: bool,
    down: BTreeMap<u64, Point>,
    /// Device contacts handed to the window: owned, focused, inside it.
    accepted: BTreeSet<u64>,
    /// Why the direct path is not in use, when the user asked for it or it was lost.
    note: Option<&'static str>,
    view: Option<Viewport>,
    pub max_direct: usize,
    pub unfocused_ignored: u64,
    pub outside_ignored: u64,
    /// This poll's contact downs and ups, for the touch log.
    pub seen: Vec<log::Seen>,
}

impl Touch {
    pub fn new(options: Options) -> Touch {
        Touch {
            options,
            started: false,
            rx: None,
            path: Path::Starting,
            calib: Calibrator::default(),
            direct_owns: false,
            down: BTreeMap::new(),
            accepted: BTreeSet::new(),
            note: None,
            view: None,
            max_direct: 0,
            unfocused_ignored: 0,
            outside_ignored: 0,
            seen: Vec::new(),
        }
    }

    /// Reads contacts from `rx` instead of a touchscreen; nothing is opened.
    pub fn with_source(rx: Receiver<Msg>) -> Touch {
        let mut t = Touch::new(Options::default());
        t.started = true;
        t.rx = Some(rx);
        t
    }

    fn start(&mut self, ctx: &egui::Context) {
        self.started = true;
        if self.options.mode == Mode::Window {
            self.path = Path::Window("--touch window".into());
            return;
        }
        #[cfg(target_os = "linux")]
        {
            self.rx = Some(linux::spawn(self.options.device.clone(), ctx.clone()));
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = ctx;
            self.unavailable("direct touch is only built for Linux".into());
        }
    }

    fn unavailable(&mut self, why: String) {
        if self.options.mode == Mode::Direct {
            eprintln!("touch: {why}; using window touch");
            self.note = Some("touch: window only");
        }
        self.path = Path::Window(why);
    }

    fn drives(&self) -> bool {
        matches!(self.path, Path::Direct(_)) && self.calib.fitted().is_some()
    }

    /// Device contacts play, and window touches only calibrate.
    pub fn owns(&self) -> bool {
        self.direct_owns
    }

    /// The touchscreen read directly, once it is open.
    pub fn device(&self) -> Option<&DeviceInfo> {
        match &self.path {
            Path::Direct(info) => Some(info),
            _ => None,
        }
    }

    /// Why the window path is in use, once that is decided.
    pub fn window_reason(&self) -> Option<&str> {
        match &self.path {
            Path::Window(why) => Some(why),
            _ => None,
        }
    }

    /// Fingers the device sees down now.
    pub fn active(&self) -> usize {
        self.down.len()
    }

    /// The path that plays changes only when no finger is down on either path,
    /// so one touch can never be played by both.
    fn settle_owner(&mut self, window_active: usize) {
        if self.down.is_empty() && window_active == 0 {
            self.direct_owns = self.drives();
        }
    }

    fn abort_all(&mut self, out: &mut Vec<Hand>) {
        for id in std::mem::take(&mut self.accepted) {
            out.push(Hand::Abort { id });
        }
    }

    /// Reads the device and decides who plays. Runs once a frame before the window's own
    /// touches are handled; `window_active` is how many window touches are down.
    pub fn poll(
        &mut self,
        ctx: &egui::Context,
        view: Viewport,
        now: Instant,
        events: &[Event],
        window_active: usize,
    ) -> Vec<Hand> {
        let mut out = Vec::new();
        self.seen.clear();
        if !self.started {
            self.start(ctx);
        }
        if let Some(prev) = self.view {
            if prev.size != view.size || prev.ppp != view.ppp {
                self.calib.invalidate("window resized");
            } else if prev.origin != view.origin {
                self.calib.invalidate("window moved");
            }
            if prev.focused && !view.focused {
                self.abort_all(&mut out);
            }
        }
        self.view = Some(view);
        self.settle_owner(window_active);

        let msgs: Vec<Msg> = self.rx.as_ref().map_or(Vec::new(), |rx| rx.try_iter().collect());
        for msg in msgs {
            match msg {
                Msg::Opened(info) => {
                    self.note = None;
                    self.path = Path::Direct(info);
                }
                Msg::Unavailable(why) => self.unavailable(why),
                Msg::Lost(why) => {
                    self.abort_all(&mut out);
                    self.down.clear();
                    self.calib.invalidate("touchscreen lost");
                    self.direct_owns = false;
                    self.note = Some("touch: direct lost");
                    self.path = Path::Window(format!("direct touch lost: {why}"));
                }
                Msg::Frame { contacts, seen } => {
                    for c in contacts {
                        self.contact(c, seen, view, window_active, &mut out);
                    }
                }
            }
        }

        for e in events {
            if let Event::Touch { phase: TouchPhase::Start, pos, .. } = e {
                self.calib.window_down(now, [f64::from(pos.x), f64::from(pos.y)]);
            }
        }
        self.calib.settle(now);
        out
    }

    fn contact(&mut self, c: Contact, seen: Instant, view: Viewport, window_active: usize, out: &mut Vec<Hand>) {
        let mapped = self.calib.fitted().map(|f| {
            let [x, y] = f.map.apply(c.pos);
            pos2(x as f32, y as f32)
        });
        let mut note = log::Seen { id: c.id, down: c.phase == Phase::Down, raw: c.raw, pos: mapped, ignored: None };
        match c.phase {
            Phase::Down => {
                self.settle_owner(window_active);
                self.down.insert(c.id, c.pos);
                self.max_direct = self.max_direct.max(self.down.len());
                self.calib.device_down(seen, c.pos);
                let ignored = if !self.direct_owns {
                    Some("window-plays")
                } else if !view.focused {
                    self.unfocused_ignored += 1;
                    Some("unfocused")
                } else if mapped.is_none() {
                    Some("uncalibrated")
                } else if mapped.is_some_and(|p| !Rect::from_min_size(Pos2::ZERO, view.size).contains(p)) {
                    self.outside_ignored += 1;
                    Some("outside-window")
                } else {
                    None
                };
                note.ignored = ignored;
                self.seen.push(note);
                let (None, Some(pos)) = (ignored, mapped) else {
                    return;
                };
                self.accepted.insert(c.id);
                out.push(Hand::Down { id: c.id, pos, force: c.force, area: c.area });
            }
            Phase::Move => {
                if let Some(p) = self.down.get_mut(&c.id) {
                    *p = c.pos;
                }
                if self.accepted.contains(&c.id)
                    && let Some(f) = self.calib.fitted()
                {
                    let [x, y] = f.map.apply(c.pos);
                    out.push(Hand::Move { id: c.id, pos: pos2(x as f32, y as f32), force: c.force, area: c.area });
                }
            }
            Phase::Up => {
                self.seen.push(note);
                self.down.remove(&c.id);
                if self.accepted.remove(&c.id) {
                    out.push(Hand::Up { id: c.id });
                }
            }
        }
    }

    /// A short note for a corner of the panel; None when there is nothing to say.
    pub fn badge(&self) -> Option<String> {
        match &self.path {
            Path::Direct(_) => Some(match self.calib.fitted() {
                Some(_) if self.calib.restored() && self.calib.pair_count() == 0 => "touch: direct (saved)".into(),
                Some(_) => "touch: direct".into(),
                None if self.calib.pair_count() >= NEEDED => "touch: calibrating, spread the taps out".into(),
                None => match self.calib.recalibrating {
                    Some(why) => format!("touch: recalibrating {}/{NEEDED}, {why}", self.calib.pair_count()),
                    None => format!("touch: calibrating {}/{NEEDED}, tap spread-out places", self.calib.pair_count()),
                },
            }),
            _ => self.note.map(str::to_string),
        }
    }
}

#[cfg(test)]
mod tests;
