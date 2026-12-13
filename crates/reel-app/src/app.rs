//! The window: the panel over the computer's devices, saved on the way out.

use crate::panel::Model;
use crate::ui::Panel;

pub struct ReelApp {
    pub panel: Panel,
    started: std::time::Instant,
}

impl ReelApp {
    pub fn new(model: Model) -> ReelApp {
        let mut panel = Panel::new(model);
        panel.clock = false;
        ReelApp { panel, started: std::time::Instant::now() }
    }

    /// Keeps time, MIDI, the tape, sampling and saving going every pass, drawn or not: a
    /// minimised or covered window gets passes that do not draw.
    pub fn tick(&mut self, ctx: &egui::Context) {
        self.tick_at(self.started.elapsed().as_secs_f64());
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }

    pub fn tick_at(&mut self, now: f64) {
        self.panel.model.act(crate::panel::Action::Tick(now));
    }

    pub fn with_touch(mut self, options: crate::touch::Options) -> ReelApp {
        self.panel = self.panel.with_touch(options);
        self
    }

    fn close(&mut self) {
        crate::panel::mixdown::quit(&mut self.panel.model);
    }
}

impl eframe::App for ReelApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
    }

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
