//! Calibrations kept in the settings file, one per touchscreen and window geometry, so a
//! relaunch in the same geometry starts calibrated. Only the device's kernel name is kept.
//!
//! Each is one line, newest last: `touch.fit.N = width height ppp fullscreen x y a b c d e f rms | name`.

use super::fit::Affine;
use crate::settings::Settings;

pub const PREFIX: &str = "touch.fit.";
/// Geometries remembered; the oldest is forgotten first.
pub const KEEP: usize = 8;

/// What a calibration is only good for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Geometry {
    pub device: String,
    /// Window size in points, rounded.
    pub size: [u32; 2],
    /// Pixels per point, in hundredths.
    pub ppp: u32,
    pub fullscreen: bool,
    /// Window position on screen in points, where the platform reports it.
    pub origin: Option<[i32; 2]>,
}

impl Geometry {
    pub fn new(device: &str, size: egui::Vec2, ppp: f32, fullscreen: bool) -> Geometry {
        Geometry {
            device: clean(device),
            size: [size.x.round().max(0.0) as u32, size.y.round().max(0.0) as u32],
            ppp: (ppp * 100.0).round().max(0.0) as u32,
            fullscreen,
            origin: None,
        }
    }

    pub fn at(mut self, origin: Option<egui::Pos2>) -> Geometry {
        self.origin = origin.map(|p| [p.x.round() as i32, p.y.round() as i32]);
        self
    }

    /// A fit kept with a window position is only for that position; one kept without (the
    /// platform did not say) is for any.
    fn matches(&self, kept: &Geometry) -> bool {
        let place = match (self.origin, kept.origin) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        };
        self.device == kept.device
            && self.size == kept.size
            && self.ppp == kept.ppp
            && self.fullscreen == kept.fullscreen
            && place
    }
}

/// The settings file turns control characters into spaces and trims; names compare the same way.
fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    g: Geometry,
    map: Affine,
    rms: f64,
}

impl Entry {
    fn text(&self) -> String {
        let g = &self.g;
        let (x, y) = g.origin.map_or(("-".into(), "-".into()), |[x, y]| (x.to_string(), y.to_string()));
        let m: Vec<String> = self.map.row_x.iter().chain(&self.map.row_y).map(f64::to_string).collect();
        format!(
            "{} {} {} {} {x} {y} {} {} | {}",
            g.size[0],
            g.size[1],
            g.ppp,
            u8::from(g.fullscreen),
            m.join(" "),
            (self.rms * 1000.0).round() / 1000.0,
            g.device
        )
    }

    fn parse(text: &str) -> Option<Entry> {
        let (nums, device) = text.split_once(" | ").or_else(|| Some((text.strip_suffix(" |")?, "")))?;
        let f: Vec<&str> = nums.split_whitespace().collect();
        if f.len() != 13 {
            return None;
        }
        let origin = match (f[4], f[5]) {
            ("-", "-") => None,
            (x, y) => Some([x.parse().ok()?, y.parse().ok()?]),
        };
        let m: Vec<f64> =
            f[6..13].iter().map(|v| v.parse::<f64>().ok().filter(|v| v.is_finite())).collect::<Option<_>>()?;
        Some(Entry {
            g: Geometry {
                device: clean(device),
                size: [f[0].parse().ok()?, f[1].parse().ok()?],
                ppp: f[2].parse().ok()?,
                fullscreen: match f[3] {
                    "1" => true,
                    "0" => false,
                    _ => return None,
                },
                origin,
            },
            map: Affine { row_x: [m[0], m[1], m[2]], row_y: [m[3], m[4], m[5]] },
            rms: m[6],
        })
    }
}

fn key(i: usize) -> String {
    format!("{PREFIX}{}", i + 1)
}

/// The kept lines in order, oldest first; a line that does not read is passed over.
fn entries(s: &Settings) -> Vec<Entry> {
    (0..KEEP).filter_map(|i| s.get(&key(i)).and_then(Entry::parse)).collect()
}

fn write(s: &mut Settings, items: &[Entry]) {
    for i in 0..KEEP {
        let text = items.get(i).map(Entry::text);
        s.set(&key(i), text.as_deref());
    }
}

/// The fit kept for `g`, and its error in points.
pub fn find(s: &Settings, g: &Geometry) -> Option<(Affine, f64)> {
    entries(s).into_iter().find(|e| g.matches(&e.g)).map(|e| (e.map, e.rms))
}

/// Keeps this fit for `g`, replacing the one kept for it before.
pub fn put(s: &mut Settings, g: &Geometry, map: &Affine, rms: f64) {
    let mut items: Vec<Entry> = entries(s).into_iter().filter(|e| !g.matches(&e.g)).collect();
    items.push(Entry { g: g.clone(), map: *map, rms });
    let drop = items.len().saturating_sub(KEEP);
    items.drain(..drop);
    write(s, &items);
}

/// Forgets the fit kept for `g`; false when nothing was kept for it.
pub fn forget(s: &mut Settings, g: &Geometry) -> bool {
    let items = entries(s);
    let kept: Vec<Entry> = items.iter().filter(|e| !g.matches(&e.g)).cloned().collect();
    if kept.len() == items.len() {
        return false;
    }
    write(s, &kept);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(w: f32) -> Geometry {
        Geometry::new("Test touchscreen", egui::vec2(w, 800.0), 1.5, true)
    }

    fn map(k: f64) -> Affine {
        Affine { row_x: [0.0, 1280.0, k], row_y: [-800.0, 0.0, 790.0] }
    }

    fn count(s: &Settings) -> usize {
        (0..KEEP + 2).filter(|i| s.get(&key(*i)).is_some()).count()
    }

    #[test]
    fn a_touchscreen_with_no_name_still_gets_its_fit_back() {
        let mut s = Settings::default();
        let nameless = Geometry::new("", egui::vec2(1280.0, 800.0), 1.5, true);
        put(&mut s, &nameless, &map(-20.0), 0.4);
        let back = Settings::parse(&s.to_text()).unwrap();
        assert_eq!(find(&back, &nameless).map(|f| f.0), Some(map(-20.0)));
    }

    #[test]
    fn kept_per_geometry_replaced_in_place_and_forgotten() {
        let mut s = Settings::default();
        put(&mut s, &g(1280.0), &map(-20.0), 0.4);
        put(&mut s, &g(1000.0), &map(5.0), 0.2);
        put(&mut s, &g(1280.0), &map(-21.5), 0.3);
        assert_eq!(count(&s), 2);
        assert_eq!(find(&s, &g(1280.0)), Some((map(-21.5), 0.3)));
        assert_eq!(find(&s, &g(1000.0)).unwrap().0, map(5.0));
        assert!(find(&s, &g(1100.0)).is_none());
        let windowed = Geometry::new("Test touchscreen", egui::vec2(1280.0, 800.0), 1.5, false);
        assert!(find(&s, &windowed).is_none(), "fullscreen is part of the key");
        assert!(forget(&mut s, &g(1280.0)));
        assert!(find(&s, &g(1280.0)).is_none());
        assert!(!forget(&mut s, &g(1280.0)));
        assert_eq!(count(&s), 1);
    }

    #[test]
    fn only_the_newest_few_are_kept_and_other_settings_survive() {
        let mut s = Settings::default();
        s.set("touch.velocity", Some("position"));
        for i in 0..12 {
            put(&mut s, &g(900.0 + i as f32), &map(0.0), 0.0);
        }
        assert_eq!(count(&s), KEEP);
        assert!(find(&s, &g(900.0)).is_none());
        assert!(find(&s, &g(911.0)).is_some());
        assert_eq!(s.get("touch.velocity"), Some("position"));
        assert!(!s.to_text().contains("/dev/"));
    }

    #[test]
    fn a_fit_kept_at_one_window_position_is_not_used_at_another() {
        let mut s = Settings::default();
        let here = g(1280.0).at(Some(egui::pos2(10.0, -20.0)));
        put(&mut s, &here, &map(-20.0), 0.4);
        assert!(find(&s, &here).is_some());
        let moved = g(1280.0).at(Some(egui::pos2(300.0, -20.0)));
        assert!(find(&s, &moved).is_none(), "same size, moved");
        assert!(find(&s, &g(1280.0)).is_some(), "a platform that cannot say where the window is");
        put(&mut s, &moved, &map(5.0), 0.2);
        assert_eq!(find(&s, &moved).unwrap().0, map(5.0));
        assert_eq!(find(&s, &here).unwrap().0, map(-20.0));
    }

    #[test]
    fn lines_survive_the_settings_file_and_a_broken_one_is_not_used() {
        let mut s = Settings::default();
        let odd = Geometry::new(" Panel | with\tbars ", egui::vec2(1280.0, 800.0), 1.25, false);
        put(&mut s, &odd, &map(1.0 / 3.0), 0.123_456);
        let back = Settings::parse(&s.to_text()).unwrap();
        assert_eq!(find(&back, &odd), Some((map(1.0 / 3.0), 0.123)));
        let mut broken = Settings::default();
        broken.set(&key(0), Some("1280 800 150 1 - - 1 2 3 | Test touchscreen"));
        broken.set(&key(1), Some("1280 800 150 1 - - 1 2 3 4 5 NaN 0 | Test touchscreen"));
        assert!(find(&broken, &g(1280.0)).is_none());
    }
}
