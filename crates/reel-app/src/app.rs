//! The window: the panel over the computer's devices, saved on the way out.

use crate::panel::Model;
use crate::ui::Panel;

pub struct ReelApp {
    pub panel: Panel,
}

impl ReelApp {
    pub fn new(model: Model) -> ReelApp {
        ReelApp { panel: Panel::new(model) }
    }

    fn close(&mut self) {
        self.panel.model.release_all();
        self.panel.model.save_now();
    }
}

impl eframe::App for ReelApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.panel.show(ui);
        if ui.input(|i| i.viewport().close_requested()) {
            self.close();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.close();
    }
}
