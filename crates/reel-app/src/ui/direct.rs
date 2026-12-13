//! The touchscreen read directly, feeding the panel: keys, controls and encoders alike. Keeps
//! each good calibration in the settings file and starts from it in the same geometry, and
//! drops it when the device's touches keep landing on nothing while the window's own touches
//! land on the panel.

use std::time::{Duration, Instant};

use egui::{Event, TouchPhase};

use super::input::{PanelInput, hit_name};
use super::layout::Layout;
use crate::panel::{Action, Model, View};
use crate::touch::log::{self, TouchLog};
use crate::touch::saved::{self, Geometry};
use crate::touch::{Options, Touch, Viewport};

/// Consecutive device touches that landed on nothing while a window touch landed on the panel.
pub const MISSES: usize = 3;
/// How far apart a device miss and a window touch may be to be the same finger.
const TWIN: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub struct DirectTouch {
    pub touch: Touch,
    /// The geometry a saved calibration was last looked up for.
    looked: Option<Geometry>,
    /// The geometry whose current fit is already in the settings.
    kept: Option<Geometry>,
    misses: Misses,
    log: Option<TouchLog>,
}

#[derive(Debug, Default)]
struct Misses {
    device: Vec<Instant>,
    window: Vec<Instant>,
    confirmed: usize,
}

impl Misses {
    fn hit(&mut self) {
        self.device.clear();
        self.confirmed = 0;
    }

    /// Pairs misses with window touches on the panel; true when enough in a row say the fit is off.
    fn settle(&mut self, now: Instant) -> bool {
        let near = |a: Instant, b: Instant| a.max(b) - a.min(b) <= TWIN;
        let mut i = 0;
        while i < self.device.len() {
            let d = self.device[i];
            if let Some(w) = self.window.iter().position(|&w| near(w, d)) {
                self.window.remove(w);
                self.device.remove(i);
                self.confirmed += 1;
            } else {
                i += 1;
            }
        }
        self.device.retain(|&d| now.duration_since(d) <= TWIN);
        self.window.retain(|&w| now.duration_since(w) <= TWIN);
        self.confirmed >= MISSES
    }
}

impl DirectTouch {
    pub fn new(options: Options) -> Self {
        let log = options.log.clone();
        let direct = Self::with(Touch::new(options));
        match log {
            Some(path) => direct.logging(&path),
            None => direct,
        }
    }

    pub fn with(touch: Touch) -> Self {
        Self { touch, looked: None, kept: None, misses: Misses::default(), log: None }
    }

    /// Appends a line per contact down and up to `path`.
    pub fn logging(mut self, path: &std::path::Path) -> Self {
        self.log = Some(TouchLog::open(path));
        self
    }

    /// Once a frame, before `PanelInput::handle` with the same events. The actions are the
    /// direct fingers'; window touches come out of `handle`.
    pub fn frame(
        &mut self,
        ctx: &egui::Context,
        (viewport, fullscreen): (Viewport, bool),
        now: Instant,
        events: &[Event],
        (input, layout, view): (&mut PanelInput, &Layout, &View),
        model: &mut Model,
    ) -> Vec<Action> {
        let outside = self.touch.outside_ignored;
        let hands = self.touch.poll(ctx, viewport, now, events, input.window_touches());
        input.set_direct_owns(self.touch.owns());
        let actions = input.direct(&hands, layout, view);
        self.guard(now, outside, events, input, layout, view);
        self.write_log(now, input);
        self.keep(viewport, fullscreen, model);
        actions
    }

    fn write_log(&mut self, now: Instant, input: &PanelInput) {
        let Some(out) = self.log.as_mut() else {
            return;
        };
        let t = out.seconds(now);
        for s in &self.touch.seen {
            let landed = input.direct_downs.iter().find(|(id, _)| *id == s.id).map(|(_, l)| l);
            out.write(&log::line(t, s, landed));
        }
    }

    fn guard(&mut self, now: Instant, outside: u64, events: &[Event], input: &PanelInput, l: &Layout, v: &View) {
        if !self.touch.owns() || self.touch.calib.fitted().is_none() {
            self.misses = Misses::default();
            return;
        }
        let m = &mut self.misses;
        for _ in outside..self.touch.outside_ignored {
            m.device.push(now);
        }
        for (_, landed) in &input.direct_downs {
            if landed.hit.is_empty() {
                m.device.push(now);
            } else {
                m.hit();
            }
        }
        for e in events {
            if let Event::Touch { phase: TouchPhase::Start, pos, .. } = e
                && hit_name(l, v, *pos).is_some()
            {
                m.window.push(now);
            }
        }
        if m.settle(now) {
            self.misses = Misses::default();
            self.touch.calib.drop_fit("touches missed the panel");
        }
    }

    fn keep(&mut self, viewport: Viewport, fullscreen: bool, model: &mut Model) {
        let Some(info) = self.touch.device() else {
            return;
        };
        let g = Geometry::new(&info.name, viewport.size, viewport.ppp, fullscreen).at(viewport.origin);
        let calib = &mut self.touch.calib;
        if self.looked.as_ref() != Some(&g) {
            self.looked = Some(g.clone());
            self.kept = None;
            calib.rejected = false;
            if calib.fitted().is_none()
                && let Some((map, rms)) = saved::find(&model.settings, &g)
            {
                calib.restore(map, rms);
            }
            return;
        }
        if std::mem::take(&mut calib.rejected) && saved::forget(&mut model.settings, &g) {
            model.save_now();
        }
        match calib.fitted() {
            None => self.kept = None,
            Some(f) if !calib.restored() && self.kept.as_ref() != Some(&g) => {
                saved::put(&mut model.settings, &g, &f.map, f.rms);
                model.save_now();
                self.kept = Some(g);
            }
            Some(_) => {}
        }
    }

    pub fn badge(&self) -> Option<String> {
        self.touch.badge()
    }
}
