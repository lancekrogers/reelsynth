use reel_app::app::ReelApp;
use reel_app::host::DeviceHost;
use reel_app::touch;
use std::process::ExitCode;

const USAGE: &str = "usage: reelsynth [--fullscreen] [--touch window|direct|auto] [--touch-device <path>]
                 [--touch-log <file>] [--version]

  --fullscreen        start fullscreen
  --touch <mode>      window: touches from the window only; direct: also read the touchscreen
                      itself, so three or more fingers hold at once (Linux, needs the input
                      group); auto (default): direct when possible
  --touch-device <p>  the touchscreen to read, e.g. /dev/input/event9 (default: found by itself)
  --touch-log <file>  append a line per touchscreen contact down and up; off by default

Settings and sounds are kept per user; REELSYNTH_CONFIG_DIR and REELSYNTH_DATA_DIR
move them elsewhere.";

#[derive(Debug, Default, PartialEq)]
struct Args {
    fullscreen: bool,
    touch: touch::Options,
}

#[derive(Debug, PartialEq)]
enum Parsed {
    Run(Args),
    Version,
    Help,
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Parsed, String> {
    let mut out = Args::default();
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--fullscreen" => out.fullscreen = true,
            "--version" => return Ok(Parsed::Version),
            "-h" | "--help" => return Ok(Parsed::Help),
            "--touch" => out.touch.mode = touch::Mode::parse(&it.next().ok_or("--touch needs a mode")?)?,
            "--touch-device" => out.touch.device = Some(it.next().ok_or("--touch-device needs a path")?.into()),
            "--touch-log" => out.touch.log = Some(it.next().ok_or("--touch-log needs a file")?.into()),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(Parsed::Run(out))
}

fn main() -> ExitCode {
    let args = match parse(std::env::args().skip(1)) {
        Ok(Parsed::Run(a)) => a,
        Ok(Parsed::Version) => {
            println!("reelsynth {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Ok(Parsed::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let dirs = reel_app::dirs::from_env();
    if dirs.is_none() {
        eprintln!("no home folder found: settings and sounds will not be kept");
    }
    let model = reel_app::session::open(Box::new(DeviceHost::default()), dirs, 0.0);
    let app = ReelApp::new(model).with_touch(args.touch);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("reelsynth")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([400.0, 480.0])
            .with_fullscreen(args.fullscreen),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn run(line: &str) -> Result<Parsed, String> {
        parse(line.split_whitespace().map(String::from))
    }

    fn args(line: &str) -> Args {
        match run(line) {
            Ok(Parsed::Run(a)) => a,
            other => panic!("{line}: {other:?}"),
        }
    }

    #[test]
    fn no_flags_is_auto_touch_and_a_window() {
        assert_eq!(args(""), Args::default());
        assert_eq!(args("").touch.mode, touch::Mode::Auto);
    }

    #[test]
    fn touch_flags_parse() {
        let a = args("--touch direct --touch-device /dev/input/event3 --fullscreen");
        assert_eq!(a.touch.mode, touch::Mode::Direct);
        assert_eq!(a.touch.device, Some(PathBuf::from("/dev/input/event3")));
        assert!(a.fullscreen);
        assert_eq!(args("--touch window").touch.mode, touch::Mode::Window);
        assert_eq!(args("--touch auto").touch.mode, touch::Mode::Auto);
        assert_eq!(args("--touch-log touch.log").touch.log, Some(PathBuf::from("touch.log")));
        assert_eq!(args("").touch.log, None, "off by default");
    }

    #[test]
    fn bad_touch_flags_are_refused() {
        assert!(run("--touch sideways").unwrap_err().contains("window, direct or auto"));
        assert_eq!(run("--touch"), Err("--touch needs a mode".into()));
        assert_eq!(run("--touch-device"), Err("--touch-device needs a path".into()));
        assert_eq!(run("--touch-log"), Err("--touch-log needs a file".into()));
        assert!(run("--touchy").unwrap_err().contains("unknown argument"));
    }

    #[test]
    fn version_and_help_still_answer() {
        assert_eq!(run("--version"), Ok(Parsed::Version));
        assert_eq!(run("--fullscreen -h"), Ok(Parsed::Help));
        assert_eq!(run("--help"), Ok(Parsed::Help));
    }

    #[test]
    fn the_usage_names_every_flag() {
        for flag in ["--fullscreen", "--touch ", "--touch-device", "--touch-log", "--version"] {
            assert!(USAGE.contains(flag), "{flag}");
        }
    }
}
