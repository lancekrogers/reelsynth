use reel_app::app::ReelApp;
use reel_app::host::DeviceHost;
use reel_app::panel::settings_page::BUFFERS;
use reel_app::{icon, touch};
use std::process::ExitCode;

const USAGE: &str = "usage: reelsynth [--fullscreen] [--output <id>] [--buffer <frames>] [--list-devices]
                 [--touch window|direct|auto] [--touch-device <path>] [--touch-log <file>] [--version]

  --fullscreen        start fullscreen
  --output <id>       play through this output (an id from --list-devices) and keep it chosen
  --buffer <frames>   ask the output for this buffer: 64, 128, 256, 512, 1024 or 2048, kept
  --list-devices      print the sound outputs, sound inputs and MIDI ports with their ids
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
    output: Option<String>,
    buffer: Option<u32>,
}

#[derive(Debug, PartialEq)]
enum Parsed {
    Run(Args),
    Version,
    Help,
    List,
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
            "--output" => out.output = Some(it.next().ok_or("--output needs an id")?),
            "--buffer" => {
                let v = it.next().ok_or("--buffer needs a size in frames")?;
                let n = v.parse::<u32>().ok().filter(|n| BUFFERS.contains(&Some(*n)));
                out.buffer = Some(n.ok_or(format!("--buffer {v}: use 64, 128, 256, 512, 1024 or 2048"))?);
            }
            "--list-devices" => return Ok(Parsed::List),
            "--touch-log" => out.touch.log = Some(it.next().ok_or("--touch-log needs a file")?.into()),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(Parsed::Run(out))
}

impl Args {
    /// Settings given on the command line, kept like a choice made in Settings.
    fn settings(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if let Some(id) = &self.output {
            out.push(("output.device".to_string(), id.clone()));
        }
        if let Some(b) = self.buffer {
            out.push(("output.buffer".to_string(), b.to_string()));
        }
        out
    }
}

fn list_devices() -> ExitCode {
    let lists = [
        ("Sound outputs", reel_audio::list_outputs()),
        ("Sound inputs", reel_audio::list_inputs()),
        ("MIDI inputs", reel_audio::list_midi_inputs()),
        ("MIDI outputs", reel_audio::list_midi_outputs()),
    ];
    for (title, list) in lists {
        println!("{title}:");
        match list {
            Ok(l) if l.is_empty() => println!("  none"),
            Ok(l) => l.iter().for_each(|d| println!("  {}\t{}\t{}", d.id, d.label, d.detail)),
            Err(e) => println!("  not listed: {e}"),
        }
    }
    ExitCode::SUCCESS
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
        Ok(Parsed::List) => return list_devices(),
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let dirs = reel_app::dirs::from_env();
    if dirs.is_none() {
        eprintln!("no home folder found: settings and sounds will not be kept");
    }
    let model = reel_app::session::open_with(Box::new(DeviceHost::default()), dirs, 0.0, &args.settings());
    let app = ReelApp::new(model).with_touch(args.touch);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("reelsynth")
            .with_app_id(icon::APP_ID)
            .with_icon(icon::data())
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
    fn device_flags_become_kept_settings() {
        let a = args("--output alsa:hw1 --buffer 128");
        assert_eq!(
            a.settings(),
            vec![("output.device".into(), "alsa:hw1".into()), ("output.buffer".into(), "128".into())]
        );
        assert!(args("").settings().is_empty());
        assert_eq!(run("--list-devices --output x"), Ok(Parsed::List));
        assert!(run("--buffer 100").unwrap_err().contains("use 64, 128"));
        assert!(run("--buffer lots").unwrap_err().contains("use 64, 128"));
        assert_eq!(run("--output"), Err("--output needs an id".into()));
    }

    #[test]
    fn version_and_help_still_answer() {
        assert_eq!(run("--version"), Ok(Parsed::Version));
        assert_eq!(run("--fullscreen -h"), Ok(Parsed::Help));
        assert_eq!(run("--help"), Ok(Parsed::Help));
    }

    #[test]
    fn the_usage_names_every_flag() {
        for flag in [
            "--fullscreen",
            "--output",
            "--buffer",
            "--list-devices",
            "--touch ",
            "--touch-device",
            "--touch-log",
            "--version",
        ] {
            assert!(USAGE.contains(flag), "{flag}");
        }
    }
}
