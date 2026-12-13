use reel_app::app::ReelApp;
use reel_app::host::DeviceHost;
use std::process::ExitCode;

const USAGE: &str = "usage: reelsynth [--fullscreen] [--version]

Settings and sounds are kept per user; REELSYNTH_CONFIG_DIR and REELSYNTH_DATA_DIR
move them elsewhere.";

fn main() -> ExitCode {
    let mut fullscreen = false;
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "--fullscreen" => fullscreen = true,
            "--version" => {
                println!("reelsynth {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("unknown argument {other:?}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let dirs = reel_app::dirs::from_env();
    if dirs.is_none() {
        eprintln!("no home folder found: settings and sounds will not be kept");
    }
    let model = reel_app::session::open(Box::new(DeviceHost::default()), dirs, 0.0);
    let app = ReelApp::new(model);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("reelsynth")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([400.0, 480.0])
            .with_fullscreen(fullscreen),
        ..Default::default()
    };
    match eframe::run_native("reelsynth", options, Box::new(|_cc| Ok(Box::new(app)))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("window: {e}");
            ExitCode::from(1)
        }
    }
}
