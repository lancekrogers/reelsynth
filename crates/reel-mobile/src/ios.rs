//! The entry point, called from the app's `main` (ios/main.m).

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use objc2::MainThreadMarker;
use objc2_ui_kit::UIApplication;
use reel_app::tablet::{self, TabletApp};

/// Asks the GPU for the limits it has. egui's default asks for WebGPU's full set, which the
/// simulator falls short of, and then no window is made.
fn wgpu_options() -> WgpuConfiguration {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.device_descriptor = Arc::new(|adapter| eframe::wgpu::DeviceDescriptor {
        label: Some("reelsynth"),
        required_limits: adapter.limits(),
        ..Default::default()
    });
    WgpuConfiguration { wgpu_setup: WgpuSetup::CreateNew(setup), ..Default::default() }
}

struct Shell {
    app: Rc<RefCell<TabletApp>>,
    screen: Option<(egui::Rect, egui::Rect)>,
    awake: bool,
    #[cfg(target_abi = "sim")]
    script: crate::script::Script,
}

impl Shell {
    /// The screen stays on while something plays or records.
    fn keep_awake(&mut self, on: bool) {
        if self.awake != on
            && let Some(main) = MainThreadMarker::new()
        {
            UIApplication::sharedApplication(main).setIdleTimerDisabled(on);
            self.awake = on;
        }
    }
}

impl eframe::App for Shell {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.app.borrow_mut().logic(ctx, frame);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let screen = (ui.ctx().viewport_rect(), ui.ctx().content_rect());
        if self.screen != Some(screen) {
            log::info!("screen {:?}, safe area {:?}", screen.0, screen.1);
            self.screen = Some(screen);
        }
        let busy = {
            let mut app = self.app.borrow_mut();
            #[cfg(target_abi = "sim")]
            self.script.step(app.model());
            app.ui(ui, frame);
            app.busy()
        };
        self.keep_awake(busy);
    }

    fn on_exit(&mut self) {
        self.app.borrow_mut().on_exit();
    }
}

/// Opens the synthesizer full screen; never returns.
#[unsafe(no_mangle)]
pub extern "C" fn reel_start() {
    crate::log_ios::install();
    crate::sound::start();
    let (Some(dirs), Some(main)) = (reel_app::dirs::from_env(), MainThreadMarker::new()) else {
        log::error!("no home folder, or not started on the main thread");
        std::process::exit(1);
    };
    log::info!("tapes in {}", dirs.data.display());
    let app = tablet::open(dirs, Rc::new(crate::files::Ipad::new(main)));
    log::info!("sound output: {}", app.sound());
    let app = Rc::new(RefCell::new(app));
    crate::life::watch(&app);
    let shell = Shell {
        app,
        screen: None,
        awake: false,
        #[cfg(target_abi = "sim")]
        script: crate::script::Script::new(&std::env::args().skip_while(|a| a != "--do").nth(1).unwrap_or_default()),
    };
    let options = eframe::NativeOptions { wgpu_options: wgpu_options(), ..Default::default() };
    if let Err(e) = eframe::run_native("reelsynth", options, Box::new(|_| Ok(Box::new(shell)))) {
        log::error!("window: {e:?}");
        std::process::exit(1);
    }
}
