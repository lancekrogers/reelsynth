//! A channel vocoder: the input's level in each of a row of bands sets the level of the same
//! band of a wave played on the keys. Values: waveform, formant, bands, mix.

use crate::fx::{Smooth, parts::Cut, parts::Svf};
use crate::input_proc::Limiter;
use crate::pulse_pair::pulse;
use crate::shape::{bipolar, blep, mix, state};
use crate::{Frame, Params, note_hz};

/// The most bands there can be.
pub const MAX_BANDS: usize = 32;
/// The band counts the bands value steps through.
pub const BAND_COUNTS: [usize; 8] = [4, 6, 8, 12, 16, 20, 24, 32];
pub const CARRIERS: [&str; 4] = ["saw", "square", "pulse", "noise"];
/// How far the formant value moves the bands each way, in semitones.
pub const FORMANT_RANGE: f32 = 12.0;

/// The lowest and the highest band's centre, in Hz.
const SPAN: (f32, f32) = (110.0, 9_000.0);
const ATTACK: f32 = 0.004;
const RELEASE: f32 = 0.025;
/// Below this a band's level is taken as silence.
const FLOOR: f32 = 1e-6;
/// A narrow pulse, as a share of its cycle.
const NARROW: f64 = 0.1;
/// Brings a spoken input out about as loud as it went in, on a held chord of any wave.
const GAIN: f32 = 24.0;
const GLIDE: f32 = 0.01;
/// Seconds to fade out, and in again, when the number of bands changes.
const SWAP: f32 = 0.004;

pub fn band_count(v: f32) -> usize {
    BAND_COUNTS[state(v, BAND_COUNTS.len())]
}

pub fn carrier(v: f32) -> usize {
    state(v, CARRIERS.len())
}

/// Semitones the formant value moves the bands.
pub fn formant_semitones(v: f32) -> f32 {
    (v.clamp(0.0, 1.0) - 0.5) * 2.0 * FORMANT_RANGE
}

/// The centre of band `i` of `n` in the input, in Hz.
pub fn band_hz(i: usize, n: usize) -> f32 {
    SPAN.0 * (SPAN.1 / SPAN.0).powf(i as f32 / (n - 1) as f32)
}

/// The sharpness at which neighbouring bands cross 3 dB down.
fn band_q(n: usize) -> f32 {
    let x = (SPAN.1 / SPAN.0).powf(0.5 / (n - 1) as f32);
    0.642 / (x - 1.0 / x)
}

/// How a wave's level in equal steps of pitch falls as the pitch rises, undone: the power of the
/// frequency each band is weighted by, and the wave's own level.
const EVEN: [(f32, f32); 4] = [(0.5, 0.85), (0.5, 0.75), (0.15, 0.95), (-0.5, 2.2)];

fn weight(wave: usize, n: usize, hz: f32) -> f32 {
    let (power, level) = EVEN[wave];
    // A narrower band lets less of the wave through.
    level * (n as f32 / 12.0).sqrt() * (hz / 1_000.0).powf(power)
}

/// One key's carrier wave.
pub struct CarrierVoice {
    phase: f64,
    base: f64,
    inc: f64,
    noise: u64,
}

impl CarrierVoice {
    pub fn new(note: u8, sr: f32, seed: u64) -> Self {
        let base = note_hz(note as f32) as f64 / sr as f64;
        CarrierVoice { phase: 0.0, base, inc: base, noise: mix(seed) }
    }

    pub fn set_ratio(&mut self, ratio: f64) {
        self.inc = self.base * ratio;
    }

    pub fn offset(&mut self, cycles: f64) {
        self.phase = (self.phase + cycles).fract();
    }

    pub fn tick(&mut self, p: &Params) -> f32 {
        let (ph, dt) = (self.phase, self.inc);
        self.phase = (ph + dt).fract();
        (match carrier(p[0]) {
            0 => 2.0 * ph - 1.0 - blep(ph, dt),
            1 => pulse(ph, 0.5, dt),
            2 => pulse(ph, NARROW, dt),
            _ => {
                self.noise = mix(self.noise);
                bipolar(self.noise)
            }
        }) as f32
    }
}

#[derive(Clone, Copy, Default)]
struct Band {
    hear: Cut,
    say: Cut,
    heard: [Svf; 2],
    said: [Svf; 2],
    level: f32,
    weight: f32,
}

pub struct Vocoder {
    rate: f32,
    bands: [Band; MAX_BANDS],
    count: usize,
    set: (f32, usize),
    attack: f32,
    release: f32,
    mix: Smooth,
    gate: Smooth,
    /// 1 while the bands play, falling to 0 to change how many there are.
    fade: f32,
    fade_step: f32,
    limiter: Limiter,
    started: bool,
}

impl Vocoder {
    pub fn new(rate: f32) -> Self {
        let mut v = Vocoder {
            rate,
            bands: [Band::default(); MAX_BANDS],
            count: 0,
            set: (f32::NAN, 0),
            attack: 1.0 - (-1.0 / (ATTACK * rate)).exp(),
            release: 1.0 - (-1.0 / (RELEASE * rate)).exp(),
            mix: Smooth::new(GLIDE, rate),
            gate: Smooth::new(GLIDE, rate),
            fade: 1.0,
            fade_step: 1.0 / (SWAP * rate),
            limiter: Limiter::new(rate),
            started: false,
        };
        v.retune(BAND_COUNTS[4]);
        v
    }

    fn retune(&mut self, n: usize) {
        let q = band_q(n);
        self.count = n;
        self.bands = [Band::default(); MAX_BANDS];
        for (i, b) in self.bands.iter_mut().take(n).enumerate() {
            b.hear = Cut::new(band_hz(i, n), q, self.rate);
        }
        self.set = (f32::NAN, 0);
    }

    fn voice(&mut self, formant: f32, wave: usize) {
        if self.set == (formant, wave) {
            return;
        }
        self.set = (formant, wave);
        let q = band_q(self.count);
        let up = (formant_semitones(formant) / 12.0).exp2();
        let n = self.count;
        for (i, b) in self.bands.iter_mut().take(n).enumerate() {
            let hz = band_hz(i, n) * up;
            b.say = Cut::new(hz, q, self.rate);
            b.weight = if hz < 0.45 * self.rate { weight(wave, n, hz) } else { 0.0 };
            if i % 2 == 1 {
                b.weight = -b.weight;
            }
        }
    }

    /// The input's level in each band now, lowest first.
    pub fn levels(&self) -> impl Iterator<Item = f32> + '_ {
        self.bands.iter().take(self.count).map(|b| b.level)
    }

    /// Adds to `out` the `carrier` shaped by `input`, blended with the input itself, which is let
    /// through as far as `open` (0 to 1) says. A silent input leaves silence at every mix.
    pub fn process(&mut self, p: &Params, carrier_in: &[f32], open: f32, input: &[Frame], out: &mut [Frame]) {
        let want = band_count(p[2]);
        self.voice(p[1], carrier(p[0]));
        let wet_aim = p[3].clamp(0.0, 1.0);
        if !self.started {
            self.mix.value = wet_aim;
            self.started = true;
        }
        for ((c, f), o) in carrier_in.iter().zip(input).zip(out.iter_mut()) {
            if want != self.count {
                self.fade -= self.fade_step;
                if self.fade <= 0.0 {
                    self.fade = 0.0;
                    self.retune(want);
                    self.voice(p[1], carrier(p[0]));
                }
            } else if self.fade < 1.0 {
                self.fade = (self.fade + self.fade_step).min(1.0);
            }
            let x = 0.5 * (f[0] + f[1]);
            let mut wet = 0.0;
            for b in &mut self.bands[..self.count] {
                let heard = b.heard[0].band(&b.hear, x);
                let heard = b.heard[1].band(&b.hear, heard).abs();
                b.level += (heard - b.level) * if heard > b.level { self.attack } else { self.release };
                if b.level < FLOOR {
                    b.level = 0.0;
                }
                let said = b.said[0].band(&b.say, *c);
                wet += b.said[1].band(&b.say, said) * b.level * b.weight;
            }
            let mix = self.mix.next(wet_aim);
            let dry = (1.0 - mix) * self.gate.next(open);
            let wet = wet * GAIN * mix * self.fade;
            let y = self.limiter.tick([wet + dry * f[0], wet + dry * f[1]]);
            o[0] += y[0];
            o[1] += y[1];
        }
        for (s, aim) in [(&mut self.mix, wet_aim), (&mut self.gate, open)] {
            if (s.value - aim).abs() < 1e-4 {
                s.value = aim;
            }
        }
    }
}
