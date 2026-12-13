//! The app's icon, drawn in code: a tape window with two reels over the four track colours.
//! `assets/icon.svg` draws the same shapes; the PNGs in `assets/icons` are this code's output.

use std::path::Path;
use std::sync::Arc;

/// The Wayland app id and X11 class; the desktop entry is named after it.
pub const APP_ID: &str = "reelsynth";
/// The sizes written for the desktop's icon theme.
pub const SIZES: [u32; 7] = [16, 32, 48, 64, 128, 256, 512];

type Rgba = [f32; 4];

const BG: Rgba = rgb(0x1c, 0x22, 0x30);
const WINDOW: Rgba = rgb(0x2b, 0x32, 0x42);
const TAPE: Rgba = rgb(0xc8, 0x89, 0x3a);
const HUB: Rgba = rgb(0xe8, 0xe6, 0xdf);
const TRACKS: [Rgba; 4] = [rgb(0x3b, 0x82, 0xf6), rgb(0x22, 0xc5, 0x5e), rgb(0xa8, 0x55, 0xf7), rgb(0xf5, 0x9e, 0x0b)];

const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

enum Shape {
    /// Left, top, right, bottom, corner radius.
    Rect(f32, f32, f32, f32, f32),
    /// Centre x, centre y, radius.
    Circle(f32, f32, f32),
}

impl Shape {
    /// Signed distance from `(x, y)` to the edge, negative inside, in icon units.
    fn distance(&self, x: f32, y: f32) -> f32 {
        match *self {
            Shape::Rect(l, t, r, b, rad) => {
                let (cx, cy, hx, hy) = ((l + r) / 2.0, (t + b) / 2.0, (r - l) / 2.0, (b - t) / 2.0);
                let qx = (x - cx).abs() - hx + rad;
                let qy = (y - cy).abs() - hy + rad;
                qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
            }
            Shape::Circle(cx, cy, rad) => (x - cx).hypot(y - cy) - rad,
        }
    }
}

/// The shapes, back to front, on a 256-unit square.
fn shapes() -> Vec<(Shape, Rgba)> {
    let mut v = vec![
        (Shape::Rect(12.0, 12.0, 244.0, 244.0, 52.0), BG),
        (Shape::Rect(36.0, 58.0, 220.0, 172.0, 24.0), WINDOW),
        (Shape::Circle(88.0, 115.0, 42.0), TAPE),
        (Shape::Circle(168.0, 115.0, 30.0), TAPE),
        (Shape::Circle(88.0, 115.0, 17.0), HUB),
        (Shape::Circle(168.0, 115.0, 17.0), HUB),
        (Shape::Circle(88.0, 115.0, 6.0), WINDOW),
        (Shape::Circle(168.0, 115.0, 6.0), WINDOW),
    ];
    for (k, c) in TRACKS.iter().enumerate() {
        let l = 40.0 + k as f32 * 46.0;
        v.push((Shape::Rect(l, 192.0, l + 38.0, 220.0, 8.0), *c));
    }
    v
}

/// The icon at `size` pixels square, straight-alpha RGBA.
pub fn rgba(size: u32) -> Vec<u8> {
    let shapes = shapes();
    let unit = 256.0 / size as f32;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let (x, y) = ((px as f32 + 0.5) * unit, (py as f32 + 0.5) * unit);
            let mut c = [0.0f32; 4];
            for (s, col) in &shapes {
                let a = (0.5 - s.distance(x, y) / unit).clamp(0.0, 1.0) * col[3];
                if a > 0.0 {
                    let na = a + c[3] * (1.0 - a);
                    for i in 0..3 {
                        c[i] = (col[i] * a + c[i] * c[3] * (1.0 - a)) / na;
                    }
                    c[3] = na;
                }
            }
            out.extend(c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
        }
    }
    out
}

/// The window's icon.
pub fn data() -> Arc<egui::IconData> {
    Arc::new(egui::IconData { rgba: rgba(256), width: 256, height: 256 })
}

/// Writes `<name>-<size>.png` for every size into `dir`.
pub fn write_pngs(dir: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut written = Vec::new();
    for s in SIZES {
        let path = dir.join(format!("{APP_ID}-{s}.png"));
        let file = std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), s, s);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(|e| format!("{}: {e}", path.display()))?;
        w.write_image_data(&rgba(s)).map_err(|e| format!("{}: {e}", path.display()))?;
        written.push(path);
    }
    Ok(written)
}
