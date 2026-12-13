use crate::Frame;
use std::sync::OnceLock;

pub trait Source {
    fn frame(&self, i: i64) -> Frame;

    /// Frames `start..start + out.len()`; positions outside the material read as silence.
    fn fill(&self, start: i64, out: &mut [Frame]) {
        for (k, o) in out.iter_mut().enumerate() {
            *o = self.frame(start + k as i64);
        }
    }
}

pub struct Slice<'a>(pub &'a [Frame]);

impl Source for Slice<'_> {
    fn frame(&self, i: i64) -> Frame {
        if i < 0 {
            return [0.0; 2];
        }
        self.0.get(i as usize).copied().unwrap_or([0.0; 2])
    }

    fn fill(&self, start: i64, out: &mut [Frame]) {
        out.fill([0.0; 2]);
        let end = start + out.len() as i64;
        let (a, b) = (start.max(0), end.min(self.0.len() as i64));
        if a < b {
            out[(a - start) as usize..(b - start) as usize].copy_from_slice(&self.0[a as usize..b as usize]);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interp {
    /// Windowed-sinc, band-limited to Nyquist divided by the speed when faster than 1.
    BandLimited,
    /// Four-point Hermite. Cheap, but aliases at full level when reading faster than 1.
    Hermite,
}

fn hermite(y0: f32, y1: f32, y2: f32, y3: f32, t: f32) -> f32 {
    let c1 = 0.5 * (y2 - y0);
    let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
    ((c3 * t + c2) * t + c1) * t + y1
}

pub fn read_hermite<S: Source + ?Sized>(s: &S, pos: f64) -> Frame {
    let i = pos.floor() as i64;
    let t = (pos - i as f64) as f32;
    let (a, b, c, d) = (s.frame(i - 1), s.frame(i), s.frame(i + 1), s.frame(i + 2));
    [hermite(a[0], b[0], c[0], d[0], t), hermite(a[1], b[1], c[1], d[1], t)]
}

pub const ZERO_CROSSINGS: usize = 16;
/// Largest band-limit stretch a playback reader applies (speed 8).
pub const MAX_STRETCH: f64 = 8.0;
/// Largest stretch the tape writer applies: recording down to 1/256 speed is band-limited.
pub const MAX_WRITE_STRETCH: f64 = 256.0;
/// Cutoff of the stretched kernel relative to Nyquist / stretch, leaving room for the transition.
const WIDE_CUTOFF: f64 = 0.94;
const RESOLUTION: usize = 1024;

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        let px = std::f64::consts::PI * x;
        px.sin() / px
    }
}

fn blackman(u: f64) -> f64 {
    if u.abs() >= 1.0 {
        return 0.0;
    }
    let t = std::f64::consts::PI * (u + 1.0);
    0.42 - 0.5 * t.cos() + 0.08 * (2.0 * t).cos()
}

/// The stretch actually used: exactly 1 (the kernel passes stored frames through) or above.
fn effective_stretch(stretch: f64, max: f64) -> f64 {
    let s = stretch.clamp(1.0, max);
    if s > 1.0001 { s } else { 1.0 }
}

/// Kernel at distance `u = x / stretch`, for the unit (`wide = false`) or stretched shape.
fn kernel(u: f64, wide: bool) -> f64 {
    let w = blackman(u / ZERO_CROSSINGS as f64);
    if wide { w * sinc(WIDE_CUTOFF * u) } else { w * sinc(u) }
}

/// Band-limited read computing the kernel directly. Reference for [`Reader`].
pub fn read_direct<S: Source + ?Sized>(s: &S, pos: f64, stretch: f64) -> Frame {
    let st = effective_stretch(stretch, MAX_WRITE_STRETCH);
    let base = pos.floor() as i64;
    if st == 1.0 && pos == base as f64 {
        return s.frame(base);
    }
    let half = (ZERO_CROSSINGS as f64 * st).ceil() as i64;
    let (mut l, mut r, mut wsum) = (0.0f64, 0.0f64, 0.0f64);
    for k in (base - half + 1)..=(base + half) {
        let w = kernel((pos - k as f64).abs() / st, st > 1.0);
        if w == 0.0 {
            continue;
        }
        let f = s.frame(k);
        l += w * f[0] as f64;
        r += w * f[1] as f64;
        wsum += w;
    }
    if wsum.abs() < 1e-12 {
        return [0.0; 2];
    }
    [(l / wsum) as f32, (r / wsum) as f32]
}

struct Tables {
    unit: Vec<f32>,
    wide: Vec<f32>,
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let len = ZERO_CROSSINGS * RESOLUTION + 2;
        let make = |wide: bool| -> Vec<f32> {
            (0..len)
                .map(|i| {
                    let exact_zero = !wide && i > 0 && i % RESOLUTION == 0;
                    if exact_zero { 0.0 } else { kernel(i as f64 / RESOLUTION as f64, wide) as f32 }
                })
                .collect()
        };
        Tables { unit: make(false), wide: make(true) }
    })
}

fn lookup(table: &[f32], u: f64) -> f64 {
    let t = u * RESOLUTION as f64;
    let i = t as usize;
    if i + 1 >= table.len() {
        return 0.0;
    }
    let f = t - i as f64;
    table[i] as f64 + f * (table[i + 1] as f64 - table[i] as f64)
}

/// Band-limited reader using precomputed kernel tables. Taps are read from one contiguous
/// window per output frame, held in a buffer owned by the reader.
#[derive(Clone)]
pub struct Reader {
    window: Vec<Frame>,
    max_stretch: f64,
}

impl Default for Reader {
    fn default() -> Self {
        Self::new()
    }
}

impl Reader {
    pub fn new() -> Self {
        Self::with_max_stretch(MAX_STRETCH)
    }

    /// A reader whose window is sized for stretches up to `max` (clamped to 1..=256).
    pub fn with_max_stretch(max: f64) -> Self {
        let max = max.clamp(1.0, MAX_WRITE_STRETCH);
        let taps = 2 * (ZERO_CROSSINGS as f64 * max).ceil() as usize;
        tables();
        Reader { window: vec![[0.0; 2]; taps], max_stretch: max }
    }

    /// Frames on each side of the read position that the kernel uses at most.
    pub fn reach(&self) -> i64 {
        (ZERO_CROSSINGS as f64 * self.max_stretch).ceil() as i64
    }

    pub fn read<S: Source + ?Sized>(&mut self, s: &S, pos: f64, stretch: f64) -> Frame {
        let st = effective_stretch(stretch, self.max_stretch);
        let base = pos.floor() as i64;
        if st == 1.0 && pos == base as f64 {
            return s.frame(base);
        }
        let half = (ZERO_CROSSINGS as f64 * st).ceil() as i64;
        let start = base - half + 1;
        let window = &mut self.window[..2 * half as usize];
        s.fill(start, window);
        let t = tables();
        let table = if st > 1.0 { &t.wide } else { &t.unit };
        let inv = 1.0 / st;
        let (mut l, mut r, mut wsum) = (0.0f64, 0.0f64, 0.0f64);
        for (j, f) in window.iter().enumerate() {
            let w = lookup(table, (pos - (start + j as i64) as f64).abs() * inv);
            l += w * f[0] as f64;
            r += w * f[1] as f64;
            wsum += w;
        }
        if wsum.abs() < 1e-12 {
            return [0.0; 2];
        }
        [(l / wsum) as f32, (r / wsum) as f32]
    }

    pub fn read_with<S: Source + ?Sized>(&mut self, s: &S, pos: f64, speed: f64, mode: Interp) -> Frame {
        match mode {
            Interp::BandLimited => self.read(s, pos, speed.abs().max(1.0)),
            Interp::Hermite => read_hermite(s, pos),
        }
    }
}
