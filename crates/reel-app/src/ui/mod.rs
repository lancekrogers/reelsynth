//! The window side: layout, drawing, pictures, input and offscreen rendering. It draws the
//! panel model's view and feeds it actions; it holds no instrument state of its own.

mod draw;
mod input;
mod layout;
mod mix_pictures;
mod module_pictures;
mod paint;
mod pictures;
pub mod render;
mod sample_pictures;
mod seq_pictures;

pub use draw::{row_at, row_on_screen};
pub use input::{DRAG_STEP, PanelInput, SLOP, WHEEL_STEP, control_key, note_key};
pub use layout::{Layout, MIN_TARGET, TypeKey};
pub use paint::TextLog;

use crate::panel::{Action, Model, View};
use egui::Ui;

/// The panel on screen over a model.
pub struct Panel {
    pub model: Model,
    pub input: PanelInput,
    /// Every piece of text the last frame drew.
    pub texts: Vec<TextLog>,
    pub layout: Option<Layout>,
    /// The model's clock follows the window's; tests that drive time themselves turn it off.
    pub clock: bool,
    list_key: Option<(String, usize)>,
}

impl Panel {
    pub fn new(model: Model) -> Panel {
        Panel { model, input: PanelInput::default(), texts: Vec::new(), layout: None, clock: true, list_key: None }
    }

    /// Reads this frame's input, passes the actions on, and draws.
    pub fn show(&mut self, ui: &mut Ui) {
        let screen = ui.max_rect();
        let layout = match self.layout.take() {
            Some(l) if l.screen == screen => l,
            _ => Layout::new(screen),
        };
        let (events, mods, now) = ui.input(|i| (i.events.clone(), i.modifiers, i.time));
        if self.clock {
            self.model.act(Action::Tick(now));
        }
        let before = View::of(&self.model);
        let actions = self.input.handle(&events, mods, now, &layout, &before);
        for a in actions {
            self.model.act(a);
        }
        let view = View::of(&self.model);
        self.follow_list(&layout, &view);
        self.texts.clear();
        let mut pen = paint::Pen { painter: ui.painter(), log: &mut self.texts };
        draw::draw(&mut pen, &layout, &view, self.input.list_scroll);
        self.layout = Some(layout);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }

    /// Keeps the highlighted row of a list in view; a new list starts at its top.
    fn follow_list(&mut self, l: &Layout, v: &View) {
        let Some(list) = &v.list else {
            self.list_key = None;
            self.input.list_scroll = 0.0;
            return;
        };
        let key = (list.title.clone(), list.sel);
        if self.list_key.as_ref().is_some_and(|k| k.0 != key.0) || self.list_key.is_none() {
            self.input.list_scroll = 0.0;
        }
        if self.list_key.as_ref() != Some(&key) {
            self.input.list_scroll = draw::follow(l, list, self.input.list_scroll);
        }
        self.list_key = Some(key);
    }
}

/// Where step `i` of the step grid is drawn.
pub fn grid_step(l: &Layout, i: usize) -> Option<egui::Rect> {
    seq_pictures::step_cell(l.picture(), i)
}
