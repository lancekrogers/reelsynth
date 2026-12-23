//! The window side: layout, drawing, pictures, input and offscreen rendering. It draws the
//! panel model's view and feeds it actions; it holds no instrument state of its own.

mod banner;
mod com_pictures;
#[cfg(not(feature = "release"))]
mod device;
mod direct;
mod draw;
mod dual_pictures;
mod folder_pictures;
mod fx_pictures;
mod fx_space_pictures;
mod fx_tone_pictures;
#[cfg(not(feature = "release"))]
mod grid;
mod hit_pictures;
mod input;
mod input_pictures;
mod key_pictures;
mod layered_pictures;
mod layout;
mod learn;
mod mix_pictures;
mod modulator_pictures;
mod module_pictures;
mod oscillator_pictures;
mod outs_pictures;
mod paint;
mod path_pictures;
mod pictures;
mod play_pictures;
pub mod render;
mod sample_pictures;
mod seq_pictures;
mod tempo_pictures;
mod tone_pictures;

pub use direct::{DirectTouch, MISSES};
pub use draw::{row_at, row_on_screen};
pub use dual_pictures::scope_points;
pub use input::{DIRECT_TOUCH, DRAG_STEP, PanelInput, SLOP, WHEEL_STEP, control_key, hit_name, note_key};
pub use layout::{Layout, MIN_TARGET, TypeKey};
pub use learn::button as learn_button;
pub use paint::TextLog;

use crate::panel::{Action, Chooser, Model, Overlay, View};
use egui::Ui;

/// What a list was last scrolled for: its title, the row highlighted, where it is and its text size.
type ListKey = (String, usize, egui::Rect, f32);

/// The panel on screen over a model.
pub struct Panel {
    pub model: Model,
    pub input: PanelInput,
    /// Every piece of text the last frame drew.
    pub texts: Vec<TextLog>,
    /// The layout of the last frame, with a chooser's sheet in place while one is open.
    pub layout: Option<Layout>,
    base: Option<Layout>,
    /// The model's clock follows the window's; tests that drive time themselves turn it off.
    pub clock: bool,
    /// The touchscreen read directly; None reads touches from the window only.
    pub direct: Option<DirectTouch>,
    list_key: Option<ListKey>,
}

impl Panel {
    pub fn new(model: Model) -> Panel {
        Panel {
            model,
            input: PanelInput::default(),
            texts: Vec::new(),
            layout: None,
            base: None,
            clock: true,
            direct: None,
            list_key: None,
        }
    }

    /// Also reads the touchscreen itself, as `options` say.
    pub fn with_touch(mut self, options: crate::touch::Options) -> Panel {
        self.direct = Some(DirectTouch::new(options));
        self
    }

    /// Reads this frame's input, passes the actions on, and draws.
    pub fn show(&mut self, ui: &mut Ui) {
        let screen = ui.max_rect().intersect(ui.ctx().content_rect());
        let base = match self.base.take() {
            Some(l) if l.screen == screen && l.skin == self.model.skin() => l,
            _ => Layout::sized(screen, self.model.skin(), crate::panel::tablet::is(&self.model)),
        };
        let chooser = match self.model.overlay {
            Some(Overlay::Choose { .. }) => true,
            Some(Overlay::Mixdown { .. }) => base.skin != crate::panel::Skin::Studio,
            _ => false,
        };
        let layout = match self.model.overlay {
            _ if !chooser || self.model.naming.is_some() => base.clone(),
            Some(Overlay::Choose { what: Chooser::Sound { .. } | Chooser::Kit { .. }, .. }) => base.for_sounds(),
            _ => base.for_chooser(),
        };
        let (events, mods, now) = ui.input(|i| (i.events.clone(), i.modifiers, i.time));
        if self.clock {
            self.model.act(Action::Tick(now));
        }
        let before = View::of(&self.model);
        if let Some(direct) = self.direct.as_mut() {
            let geometry = ui.input(|i| (crate::touch::Viewport::read(i), i.viewport().fullscreen.unwrap_or(false)));
            let instant = std::time::Instant::now();
            let ins = (&mut self.input, &layout, &before);
            for a in direct.frame(ui.ctx(), geometry, instant, &events, ins, &mut self.model) {
                self.model.act(a);
            }
        }
        let actions = self.input.handle(&events, mods, now, &layout, &before);
        for a in actions {
            self.model.act(a);
        }
        let view = View::of(&self.model);
        self.follow_list(&layout, &view);
        self.texts.clear();
        let mut pen = paint::Pen { painter: ui.painter(), log: &mut self.texts };
        let badge = self.direct.as_ref().and_then(DirectTouch::badge);
        draw::draw(&mut pen, &layout, &view, self.input.list_scroll, badge.as_deref());
        self.layout = Some(layout);
        self.base = Some(base);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }

    /// Keeps the highlighted row of a list in view when it or the window changes, and the rows on
    /// the sheet; a new list starts at its top.
    fn follow_list(&mut self, l: &Layout, v: &View) {
        let Some(list) = &v.list else {
            self.list_key = None;
            self.input.list_scroll = 0.0;
            return;
        };
        let key = (list.title.clone(), list.sel, l.sheet, l.unit);
        if self.list_key.as_ref().is_some_and(|k| k.0 != key.0) || self.list_key.is_none() {
            self.input.list_scroll = 0.0;
        }
        if self.list_key.as_ref() != Some(&key) {
            self.input.list_scroll = draw::follow(l, list, self.input.list_scroll);
        }
        self.input.list_scroll = draw::clamp_scroll(l, list, self.input.list_scroll);
        self.list_key = Some(key);
    }
}

/// Where step `i` of the step grid is drawn.
pub fn grid_step(l: &Layout, i: usize) -> Option<egui::Rect> {
    seq_pictures::step_cell(l.picture(), i)
}
