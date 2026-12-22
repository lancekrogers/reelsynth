//! The panel for a tablet's own shell (`reel-mobile`): no command line, the tablet's own
//! folders, and everything kept whenever the system takes the screen away.

use crate::app::ReelApp;
use crate::dirs::Dirs;
use crate::host::{DeviceHost, Host};
use crate::panel::{Model, tablet};
use crate::system::System;
use std::rc::Rc;
use std::time::Duration;

/// The audio buffer asked for until another is chosen; the system may give another.
const BUFFER: &str = "256";
/// Long enough for the sound to act on what was let go before it is asked whether it is at work.
const LET_GO: Duration = Duration::from_millis(60);

pub struct TabletApp {
    app: ReelApp,
    away: bool,
    resting: bool,
}

/// The panel as it was left, with sound and MIDI.
pub fn open(dirs: Dirs, system: Rc<dyn System>) -> TabletApp {
    crate::machine_id::keep_in(&dirs.config);
    TabletApp::over(Box::new(DeviceHost::on_tablet(system)), dirs)
}

impl TabletApp {
    pub fn over(host: Box<dyn Host>, dirs: Dirs) -> TabletApp {
        let fresh = !dirs.settings_file().exists();
        let set = [("output.buffer".to_string(), BUFFER.to_string())];
        // Lessons left open when the system ended the app.
        let practice = dirs.config.join("practice");
        let _ = std::fs::remove_dir_all(&practice);
        let mut model = crate::session::open_with(host, Some(dirs), 0.0, if fresh { &set } else { &[] });
        model.learn.practice = Some(practice);
        TabletApp { app: ReelApp::new(model), away: false, resting: false }
    }

    pub fn model(&mut self) -> &mut Model {
        &mut self.app.panel.model
    }

    /// One line on the sound output, for the log.
    pub fn sound(&self) -> String {
        match &self.app.panel.model.audio {
            Ok(i) => format!("{} at {} Hz, {:?} frames", i.device, i.sample_rate, i.buffer_frames),
            Err(e) => format!("none: {e}"),
        }
    }

    pub fn busy(&self) -> bool {
        tablet::busy(&self.app.panel.model)
    }

    /// The system is taking the screen away and may end the app without another word.
    pub fn hide(&mut self) {
        tablet::hide(self.model());
    }

    /// Out of sight: with nothing at work the sound stops, so the system can put the app to
    /// sleep.
    pub fn background(&mut self) {
        self.hide();
        self.away = true;
        std::thread::sleep(LET_GO);
        self.app.advance();
        self.rest_if_idle();
    }

    /// To be called now and then while out of sight: what is at work is looked after and kept,
    /// and once it ends the sound rests. False when there is nothing left to look after.
    pub fn watch(&mut self) -> bool {
        if !self.away || self.resting {
            return false;
        }
        self.app.advance();
        self.rest_if_idle();
        !self.resting
    }

    fn rest_if_idle(&mut self) {
        if !self.busy() {
            self.hide();
            self.resting = true;
            tablet::rest(self.model());
        }
    }

    /// On the screen again: the sound output runs.
    pub fn foreground(&mut self) -> Result<(), String> {
        self.away = false;
        if std::mem::take(&mut self.resting) { tablet::wake(self.model()) } else { Ok(()) }
    }
}

impl eframe::App for TabletApp {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if !self.resting {
            self.app.logic(ctx, frame);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
    }

    #[cfg(not(target_os = "ios"))]
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        self.app.on_exit(gl);
    }

    #[cfg(target_os = "ios")]
    fn on_exit(&mut self) {
        self.app.on_exit();
    }
}
