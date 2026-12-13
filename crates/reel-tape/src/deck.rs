use crate::cache::{BlockCache, CacheConfig, Fault};
use crate::interp::{Interp, Reader, Source};
use crate::store::ChunkStore;
use crate::style::Style;
use crate::tape::{RATE, TRACKS};
use crate::track::Track;
use reel_dsp::Frame;
use std::sync::Arc;

/// Frames planned at once; longer reads are split.
pub const DECK_BLOCK: usize = 1024;
/// Tape frames loaded ahead of the head: a fifth of a second at speed 4.
pub const READ_AHEAD: i64 = 4 * RATE as i64 / 5;

struct Cached<'a> {
    track: &'a Track,
    cache: &'a BlockCache,
}

impl Source for Cached<'_> {
    fn frame(&self, i: i64) -> Frame {
        let mut f = [[0.0; 2]];
        self.fill(i, &mut f);
        f[0]
    }

    fn fill(&self, start: i64, out: &mut [Frame]) {
        out.fill([0.0; 2]);
        self.track.pieces(start, start + out.len() as i64, |t, a, b| {
            let dst = &mut out[(a - start) as usize..(b - start) as usize];
            self.cache.copy(t.chunk, t.offset + a - t.start, dst);
        });
    }
}

/// The playback side of the tape: a reader, a block cache and the style's running state, all
/// allocated up front. `read_block` touches only memory it owns; loading blocks from the
/// store is a separate step (`prefetch` or the `_loading` variant).
pub struct Deck {
    reader: Reader,
    cache: BlockCache,
    tracks: Arc<Vec<Track>>,
    pub capacity: i64,
    pub interp: Interp,
    pub style: Style,
    clock: u64,
    rng: u32,
    z: [[f32; 2]; 2],
    heads: Vec<f64>,
    speeds: Vec<f64>,
    drift: f64,
    gains: [[f32; 2]; TRACKS],
    now: [[f32; 2]; TRACKS],
    peaks: [f32; TRACKS],
}

/// How far a track's gain moves toward a new setting each frame: about 10 ms.
const GAIN_GLIDE: f32 = 0.002;

impl Deck {
    pub fn new(config: CacheConfig, tracks: Arc<Vec<Track>>, capacity: i64) -> Self {
        Self::with_cache(BlockCache::new(config), tracks, capacity)
    }

    pub fn with_cache(cache: BlockCache, tracks: Arc<Vec<Track>>, capacity: i64) -> Self {
        Deck {
            reader: Reader::new(),
            cache,
            tracks,
            capacity,
            interp: Interp::BandLimited,
            style: Style::CLEAN,
            clock: 0,
            rng: 0x1234_5678,
            z: [[0.0; 2]; 2],
            heads: vec![0.0; DECK_BLOCK],
            speeds: vec![0.0; DECK_BLOCK],
            drift: 0.0,
            gains: [[1.0; 2]; TRACKS],
            now: [[1.0; 2]; TRACKS],
            peaks: [0.0; TRACKS],
        }
    }

    /// Replaces the take lists being played and hands back the old ones, so they can be
    /// dropped away from the audio thread.
    pub fn swap_tracks(&mut self, tracks: Arc<Vec<Track>>) -> Arc<Vec<Track>> {
        std::mem::replace(&mut self.tracks, tracks)
    }

    /// Left and right gain of each track (level, pan and mute), reached over about 10 ms. The
    /// style colours the tracks after these gains are applied.
    pub fn set_gains(&mut self, gains: [[f32; 2]; TRACKS]) {
        self.gains = gains.map(|g| g.map(|x| if x.is_finite() { x.max(0.0) } else { 0.0 }));
    }

    /// Sets the gains at once, without the glide: for a render that starts from silence.
    pub fn jump_gains(&mut self, gains: [[f32; 2]; TRACKS]) {
        self.set_gains(gains);
        self.settle_gains();
    }

    /// Finishes any glide at once; for when the tape is still and nothing is heard.
    pub fn settle_gains(&mut self) {
        self.now = self.gains;
    }

    /// The loudest frame of each track, after its gain, since the last call.
    pub fn take_peaks(&mut self) -> [f32; TRACKS] {
        std::mem::take(&mut self.peaks)
    }

    pub fn cache(&self) -> &BlockCache {
        &self.cache
    }

    pub fn cache_mut(&mut self) -> &mut BlockCache {
        &mut self.cache
    }

    /// Plays `out.len()` frames using only resident blocks, the head at `head` moving
    /// `speeds[n]` per frame. The style's wow and flutter move the read position around the
    /// head without moving the head itself, carried from one call to the next.
    pub fn read_live(&mut self, head: f64, speeds: &[f64], out: &mut [Frame]) {
        let mut h = head;
        for (sp, block) in speeds.chunks(DECK_BLOCK).zip(out.chunks_mut(DECK_BLOCK)) {
            let st = self.style;
            for (k, &s) in sp.iter().enumerate() {
                let t = self.clock as f64 / RATE as f64;
                let w = st.wow_depth * (std::f64::consts::TAU * st.wow_hz * t).sin()
                    + st.flutter_depth * (std::f64::consts::TAU * st.flutter_hz * t).sin();
                self.heads[k] = h + self.drift;
                self.speeds[k] = s * (1.0 + w);
                self.drift += s * w;
                h += s;
                self.clock += 1;
            }
            self.render(0, block);
        }
    }

    pub fn take_faults(&mut self) -> Vec<Fault> {
        self.cache.take_faults()
    }

    /// Restarts the style's wow, flutter and hiss from their beginning.
    pub fn reset_style(&mut self) {
        self.clock = 0;
        self.drift = 0.0;
        self.rng = 0x1234_5678;
        self.z = [[0.0; 2]; 2];
    }

    fn margin(&self) -> i64 {
        self.reader.reach() + 2
    }

    /// Loads what playing from `head` at `speed` needs next: a window ahead of the head in the
    /// direction of travel and the kernel's reach behind it. Returns false if the cache could
    /// not hold it all.
    pub fn prefetch(&mut self, store: &dyn ChunkStore, head: f64, speed: f64) -> bool {
        let h = head.clamp(-2.0, self.capacity as f64).floor() as i64;
        let m = self.margin();
        if speed >= 0.0 {
            self.load(store, h - m, h + READ_AHEAD + m, true)
        } else {
            self.load(store, h - READ_AHEAD - m, h + m, false)
        }
    }

    fn load(&mut self, store: &dyn ChunkStore, lo: i64, hi: i64, forward: bool) -> bool {
        self.cache.begin();
        let mut ok = true;
        for tr in self.tracks.iter() {
            ok &= self.cache.want_range(store, tr, lo, hi, forward);
        }
        ok
    }

    /// Plays `out.len()` frames from `head`, the head moving `speed(n)` per frame, using only
    /// resident blocks. Returns the head after the last frame.
    pub fn read_block(&mut self, head: f64, speed: impl FnMut(usize) -> f64, out: &mut [Frame]) -> f64 {
        self.run(None, head, speed, out)
    }

    /// As `read_block`, loading each planned stretch from `store` first. Not for the audio thread.
    pub fn read_block_loading(
        &mut self,
        store: &dyn ChunkStore,
        head: f64,
        speed: impl FnMut(usize) -> f64,
        out: &mut [Frame],
    ) -> f64 {
        self.run(Some(store), head, speed, out)
    }

    fn run(
        &mut self,
        store: Option<&dyn ChunkStore>,
        mut head: f64,
        mut speed: impl FnMut(usize) -> f64,
        out: &mut [Frame],
    ) -> f64 {
        let mut base = 0;
        for block in out.chunks_mut(DECK_BLOCK) {
            head = self.plan(head, |k| speed(base + k), block.len());
            match store {
                Some(store) => self.render_loading(store, 0, block),
                None => self.render(0, block),
            }
            base += block.len();
        }
        head
    }

    /// Loads and renders planned frames `from..from + out.len()`, halving the stretch until
    /// what it needs fits in the cache.
    fn render_loading(&mut self, store: &dyn ChunkStore, from: usize, out: &mut [Frame]) {
        let n = out.len();
        let cap = self.capacity as f64;
        let (lo, hi) = self.heads[from..from + n]
            .iter()
            .fold((f64::MAX, f64::MIN), |(a, b), &h| (a.min(h.clamp(-2.0, cap)), b.max(h.clamp(-2.0, cap))));
        let m = self.margin();
        let forward = self.speeds[from] >= 0.0;
        let fits = self.load(store, lo.floor() as i64 - m, hi.floor() as i64 + m + 1, forward);
        if fits || n == 1 {
            if !fits {
                self.cache.note(
                    None,
                    "more takes are under the head than the tape cache holds; some audio played as silence",
                );
            }
            self.render(from, out);
        } else {
            let (a, b) = out.split_at_mut(n / 2);
            self.render_loading(store, from, a);
            self.render_loading(store, from + n / 2, b);
        }
    }

    fn plan(&mut self, mut h: f64, mut speed: impl FnMut(usize) -> f64, n: usize) -> f64 {
        let st = self.style;
        for k in 0..n {
            let t = self.clock as f64 / RATE as f64;
            let wobble = st.wow_depth * (std::f64::consts::TAU * st.wow_hz * t).sin()
                + st.flutter_depth * (std::f64::consts::TAU * st.flutter_hz * t).sin();
            let s = speed(k) * (1.0 + wobble);
            self.heads[k] = h;
            self.speeds[k] = s;
            h += s;
            self.clock += 1;
        }
        h
    }

    fn render(&mut self, from: usize, out: &mut [Frame]) {
        let st = self.style;
        let lp = 1.0 - (-std::f32::consts::TAU * st.bandwidth_hz / RATE as f32).exp();
        let Deck { reader, cache, tracks, capacity, interp, rng, z, heads, speeds, gains, now, peaks, .. } = &mut *self;
        for (k, o) in out.iter_mut().enumerate() {
            let (h, s) = (heads[from + k], speeds[from + k]);
            let mut f = [0.0f32; 2];
            for (g, to) in now.iter_mut().zip(gains.iter()) {
                for c in 0..2 {
                    if g[c] != to[c] {
                        let d = to[c] - g[c];
                        g[c] = if d.abs() < 1e-5 { to[c] } else { g[c] + d * GAIN_GLIDE };
                    }
                }
            }
            if h >= -1.0 && h < *capacity as f64 {
                for (t, tr) in tracks.iter().enumerate() {
                    let v = reader.read_with(&Cached { track: tr, cache }, h, s, *interp);
                    let g = now.get(t).copied().unwrap_or([1.0; 2]);
                    let v = [v[0] * g[0], v[1] * g[1]];
                    if let Some(p) = peaks.get_mut(t) {
                        *p = p.max(v[0].abs()).max(v[1].abs());
                    }
                    f[0] += v[0];
                    f[1] += v[1];
                }
            }
            for c in 0..2 {
                let mut v = f[c];
                if st.bandwidth_hz > 0.0 {
                    z[0][c] += lp * (v - z[0][c]);
                    z[1][c] += lp * (z[0][c] - z[1][c]);
                    v = z[1][c];
                }
                if st.drive > 0.0 {
                    v = (v * (1.0 + st.drive)).tanh() / (1.0 + st.drive);
                }
                if st.hiss > 0.0 {
                    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    v += st.hiss * ((*rng >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0);
                }
                f[c] = v;
            }
            *o = f;
        }
    }
}
