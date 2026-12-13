//! `--touch-log FILE`: one line per touchscreen contact down and up, appended, so a touch
//! problem on real hardware can be read back from a file. Only what the screen reported and
//! what the panel made of it: no audio, no device name or path.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::Instant;

use super::mt::Raw;

pub const HEADER: &str = "# seconds down|up id pressure major x y hit (raw device values; x y in window points)";

/// A contact as the device reported it and the window position it was mapped to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    pub id: u64,
    pub down: bool,
    pub raw: Raw,
    pub pos: Option<egui::Pos2>,
    /// Why a down plays nothing on the device path, when it does not.
    pub ignored: Option<&'static str>,
}

/// What a down landed on: a key, a control, an encoder; empty for nothing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Landed {
    pub hit: String,
}

fn opt(v: Option<i32>) -> String {
    v.map_or("-".into(), |v| v.to_string())
}

pub fn line(seconds: f64, s: &Seen, landed: Option<&Landed>) -> String {
    let (x, y) = s.pos.map_or(("-".into(), "-".into()), |p| (format!("{:.1}", p.x), format!("{:.1}", p.y)));
    let mut out = format!(
        "{seconds:.3} {} id={} pressure={} major={} x={x} y={y}",
        if s.down { "down" } else { "up" },
        s.id,
        opt(s.raw.pressure),
        opt(s.raw.major),
    );
    if !s.down {
        return out;
    }
    match (s.ignored, landed) {
        (Some(why), _) => out.push_str(&format!(" hit=- ignored={why}")),
        (None, Some(l)) if !l.hit.is_empty() => out.push_str(&format!(" hit={}", l.hit.replace(' ', "_"))),
        _ => out.push_str(" hit=-"),
    }
    out
}

#[derive(Debug)]
pub struct TouchLog {
    file: Option<File>,
    t0: Instant,
}

impl TouchLog {
    pub fn open(path: &Path) -> TouchLog {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| eprintln!("--touch-log {}: {e}", path.display()))
            .ok();
        let mut log = TouchLog { file, t0: Instant::now() };
        log.write(HEADER);
        log
    }

    pub fn write(&mut self, text: &str) {
        if let Some(f) = self.file.as_mut()
            && writeln!(f, "{text}").is_err()
        {
            eprintln!("--touch-log: write failed; logging stopped");
            self.file = None;
        }
    }

    pub fn seconds(&self, now: Instant) -> f64 {
        now.saturating_duration_since(self.t0).as_secs_f64()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_carry_the_raw_values_the_place_and_the_outcome() {
        let down = Seen {
            id: 3,
            down: true,
            raw: Raw { pressure: Some(10), major: Some(2) },
            pos: Some(egui::pos2(640.0, 400.25)),
            ignored: None,
        };
        let landed = Landed { hit: "key 4".into() };
        assert_eq!(line(1.5, &down, Some(&landed)), "1.500 down id=3 pressure=10 major=2 x=640.0 y=400.2 hit=key_4");
        assert_eq!(
            line(1.6, &down, Some(&Landed::default())),
            "1.600 down id=3 pressure=10 major=2 x=640.0 y=400.2 hit=-"
        );
        let ignored = Seen { pos: None, ignored: Some("window-plays"), raw: Raw::default(), ..down };
        assert_eq!(line(2.0, &ignored, None), "2.000 down id=3 pressure=- major=- x=- y=- hit=- ignored=window-plays");
        let up = Seen { down: false, raw: Raw { pressure: Some(0), major: Some(0) }, ..down };
        assert_eq!(line(2.1, &up, None), "2.100 up id=3 pressure=0 major=0 x=640.0 y=400.2");
    }

    #[test]
    fn the_log_appends_after_its_header() {
        let dir = std::env::temp_dir().join(format!("reelsynth-touch-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("touch.log");
        let mut log = TouchLog::open(&file);
        log.write("1.000 up id=1 pressure=- major=- x=- y=-");
        drop(log);
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        let _ = std::fs::remove_dir(&dir);
        assert_eq!(text, format!("{HEADER}\n1.000 up id=1 pressure=- major=- x=- y=-\n"));
    }
}
