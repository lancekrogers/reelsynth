//! Offscreen rendering: run egui with no window, tessellate, and fill the triangles in
//! software. Used by the screenshot tests and the new-user walks.

use egui::epaint::{ClippedPrimitive, ImageData, Primitive, Shape, TextureId};
use egui::{Color32, Context, Event, Pos2, RawInput, Rect, Ui, ViewportId, vec2};
use std::collections::HashMap;
use std::path::Path;

struct Texture {
    size: [usize; 2],
    pixels: Vec<Color32>,
}

/// A rendered frame: premultiplied RGBA, 0 to 1.
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    px: Vec<[f32; 4]>,
}

fn edge(a: Pos2, b: Pos2, p: Pos2) -> f32 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}

impl Canvas {
    pub fn rgb(&self, x: usize, y: usize) -> [u8; 3] {
        let p = self.px[y * self.width + x];
        [0, 1, 2].map(|i| (p[i].clamp(0.0, 1.0) * 255.0).round() as u8)
    }

    pub fn write_png(&self, path: &Path) -> Result<(), String> {
        let file = std::fs::File::create(path).map_err(|e| format!("creating {}: {e}", path.display()))?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), self.width as u32, self.height as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(|e| format!("writing {}: {e}", path.display()))?;
        let data: Vec<u8> =
            (0..self.width * self.height).flat_map(|i| self.rgb(i % self.width, i / self.width)).collect();
        w.write_image_data(&data).map_err(|e| format!("writing {}: {e}", path.display()))
    }

    fn sample(tex: &Texture, u: f32, v: f32) -> [f32; 4] {
        let [w, h] = tex.size;
        let x = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
        let y = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| tex.pixels[y * w + x].to_array().map(|c| f32::from(c) / 255.0);
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        std::array::from_fn(|i| {
            let top = a[i] + (b[i] - a[i]) * fx;
            let bot = c[i] + (d[i] - c[i]) * fx;
            top + (bot - top) * fy
        })
    }

    fn fill(&mut self, prims: &[ClippedPrimitive], textures: &HashMap<TextureId, Texture>, ppp: f32) {
        for p in prims {
            let Primitive::Mesh(mesh) = &p.primitive else { continue };
            let Some(tex) = textures.get(&mesh.texture_id) else { continue };
            let clip = Rect::from_min_max(
                (p.clip_rect.min.to_vec2() * ppp).to_pos2(),
                (p.clip_rect.max.to_vec2() * ppp).to_pos2(),
            );
            for tri in mesh.indices.as_chunks::<3>().0 {
                let v = [0, 1, 2].map(|i| mesh.vertices[tri[i] as usize]);
                let pos = v.map(|v| Pos2::new(v.pos.x * ppp, v.pos.y * ppp));
                let area = edge(pos[0], pos[1], pos[2]);
                if !area.is_finite() || area.abs() < 1e-9 {
                    continue;
                }
                let lo = |f: fn(&Pos2) -> f32, min: f32| {
                    pos.iter().map(f).fold(f32::MAX, f32::min).max(min).max(0.0).floor() as usize
                };
                let hi = |f: fn(&Pos2) -> f32, max: f32, lim: usize| {
                    pos.iter().map(f).fold(f32::MIN, f32::max).min(max).min(lim as f32).ceil() as usize
                };
                let (min_x, max_x) = (lo(|p| p.x, clip.min.x), hi(|p| p.x, clip.max.x, self.width));
                let (min_y, max_y) = (lo(|p| p.y, clip.min.y), hi(|p| p.y, clip.max.y, self.height));
                let colours = v.map(|v| v.color.to_array().map(|c| f32::from(c) / 255.0));
                for y in min_y..max_y {
                    for x in min_x..max_x {
                        let c = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                        if !clip.contains(c) {
                            continue;
                        }
                        let w0 = edge(pos[1], pos[2], c) / area;
                        let w1 = edge(pos[2], pos[0], c) / area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                            continue;
                        }
                        let u = w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x;
                        let vv = w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y;
                        let t = Self::sample(tex, u, vv);
                        let src: [f32; 4] = std::array::from_fn(|i| {
                            (w0 * colours[0][i] + w1 * colours[1][i] + w2 * colours[2][i]) * t[i]
                        });
                        let dst = &mut self.px[y * self.width + x];
                        for i in 0..4 {
                            dst[i] = src[i] + dst[i] * (1.0 - src[3]);
                        }
                    }
                }
            }
        }
    }
}

/// Paints the output of a context kept across frames, holding its font textures between them.
#[derive(Default)]
pub struct Painter {
    textures: HashMap<TextureId, Texture>,
}

impl Painter {
    /// Takes in a frame's texture changes; returns the pixels when `size` is given.
    pub fn take(&mut self, ctx: &Context, out: &mut egui::FullOutput, size: Option<[f32; 2]>) -> Option<Canvas> {
        for (id, deltas) in &out.textures_delta.set {
            for delta in deltas {
                let ImageData::Color(img) = &delta.image;
                match delta.pos {
                    None => {
                        let t = Texture { size: [img.width(), img.height()], pixels: img.pixels().to_vec() };
                        self.textures.insert(*id, t);
                    }
                    Some([px, py]) => {
                        let Some(t) = self.textures.get_mut(id) else { continue };
                        for y in 0..img.height() {
                            for x in 0..img.width() {
                                t.pixels[(py + y) * t.size[0] + px + x] = img.pixels()[y * img.width() + x];
                            }
                        }
                    }
                }
            }
        }
        out.textures_delta.clear();
        let size = size?;
        let ppp = out.pixels_per_point;
        let prims = ctx.tessellate(std::mem::take(&mut out.shapes), ppp);
        let (w, h) = ((size[0] * ppp).round() as usize, (size[1] * ppp).round() as usize);
        let mut canvas = Canvas { width: w, height: h, px: vec![[0.0, 0.0, 0.0, 1.0]; w * h] };
        canvas.fill(&prims, &self.textures, ppp);
        Some(canvas)
    }
}

/// Runs `show` once per frame (each frame a list of input events, after one empty frame) at
/// `size` points and `ppp` pixels per point, and returns the last frame's pixels.
pub fn render(size: [f32; 2], ppp: f32, frames: &[Vec<Event>], mut show: impl FnMut(&mut Ui)) -> Canvas {
    let ctx = Context::default();
    let mut painter = Painter::default();
    let mut all: Vec<Vec<Event>> = vec![Vec::new()];
    all.extend(frames.iter().cloned());
    let n = all.len();
    for (i, events) in all.into_iter().enumerate() {
        let mut raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))),
            time: Some(1.0 + i as f64 * 0.016),
            events,
            ..RawInput::default()
        };
        raw.viewports.entry(ViewportId::ROOT).or_default().native_pixels_per_point = Some(ppp);
        let mut out = ctx.run_ui(raw, &mut show);
        if let Some(canvas) = painter.take(&ctx, &mut out, (i + 1 == n).then_some(size)) {
            return canvas;
        }
    }
    unreachable!("at least one frame is run")
}

/// Runs `show` as [`render`] does and returns what the last frame drew, as shapes rather than
/// pixels, nested lists flattened; so a test can ask what a picture holds and where.
pub fn shapes(size: [f32; 2], mut show: impl FnMut(&mut Ui)) -> Vec<Shape> {
    let ctx = Context::default();
    let mut last = Vec::new();
    for i in 0..2 {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))),
            time: Some(1.0 + i as f64 * 0.016),
            ..RawInput::default()
        };
        let mut out = ctx.run_ui(raw, &mut show);
        out.textures_delta.clear();
        last = out.shapes;
    }
    let mut out = Vec::new();
    let mut stack: Vec<Shape> = last.into_iter().map(|c| c.shape).collect();
    stack.reverse();
    while let Some(s) = stack.pop() {
        match s {
            Shape::Vec(v) => stack.extend(v.into_iter().rev()),
            s => out.push(s),
        }
    }
    out
}
