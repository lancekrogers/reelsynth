use super::drive::knee;
use super::log_scale;
use super::parts::{Clock, Cut, Dice, FLAT, Range, Svf, compress, expand, quantise};
use crate::Frame;

/// The two tones the line's data is sent in, in Hz.
pub const DATA_HZ: [f32; 2] = [1_300.0, 2_100.0];
/// The length of the piece of sound that is lost at once, in seconds.
const PIECE: f32 = 0.02;
const MAX_LOSS: f32 = 0.35;
/// How fast the data fades once the sound stops, in seconds.
const DATA_FALL: f32 = 0.1;
/// Symbols to each bit of the data.
const SYMBOLS_PER_BIT: usize = 8;

/// The edges in Hz of the band the line carries, from a tone value.
pub fn codec_band(tone: f32) -> [f32; 2] {
    [log_scale(tone, 120.0, 750.0), log_scale(tone, 1_700.0, 6_800.0)]
}

/// The bits each symbol keeps, from a degradation value: 8 down to 2.
pub fn codec_bits(degradation: f32) -> f32 {
    8.0 - 6.0 * degradation.clamp(0.0, 1.0)
}

/// The share of 20 ms pieces that are lost: none up to half way, then up to a third.
pub fn codec_loss(degradation: f32) -> f32 {
    MAX_LOSS * (2.0 * degradation - 1.0).clamp(0.0, 1.0)
}

/// Symbols a second on the line: 600 to 9600.
pub fn baud_rate(baud: f32) -> f32 {
    log_scale(baud, 600.0, 9_600.0)
}

struct Side {
    into: [Svf; 3],
    out: [Svf; 2],
    range: Range,
    level: Range,
    held: f32,
    last: Vec<f32>,
}

impl Side {
    fn new(rate: f32) -> Self {
        let piece = (PIECE * rate) as usize;
        Side {
            into: Default::default(),
            out: Default::default(),
            range: Range::new(1.0, rate),
            level: Range::new(DATA_FALL, rate),
            held: 0.0,
            last: vec![0.0; piece],
        }
    }

    fn clear(&mut self) {
        self.into = Default::default();
        self.out = Default::default();
        self.range.clear();
        self.level.clear();
        self.held = 0.0;
        self.last.fill(0.0);
    }
}

/// A telephone line with a voice codec on it: a narrow band, sent as few symbols a second on a
/// coarse logarithmic scale, with lost pieces filled by the one before, and data tones leaking
/// in while there is sound. Values: tone, codec degradation, baud, telemetry.
pub struct Codec {
    rate: f32,
    sides: [Side; 2],
    low: Cut,
    high: [Cut; 2],
    bits: f32,
    loss: f32,
    symbols: Clock,
    pos: usize,
    lost: bool,
    dice: Dice,
    data: f32,
    data_dice: Dice,
    data_count: usize,
    data_phase: f32,
    data_hz: f32,
}

impl Codec {
    pub fn new(rate: f32) -> Self {
        let mut c = Codec {
            rate,
            sides: [Side::new(rate), Side::new(rate)],
            low: Cut::default(),
            high: [Cut::default(); 2],
            bits: 8.0,
            loss: 0.0,
            symbols: Clock::new(),
            pos: 0,
            lost: false,
            dice: Dice::new(),
            data: 0.0,
            data_dice: Dice::new(),
            data_count: 0,
            data_phase: 0.0,
            data_hz: DATA_HZ[0],
        };
        c.set([0.5, 0.0, 1.0, 0.0]);
        c
    }

    pub fn clear(&mut self) {
        self.sides.iter_mut().for_each(Side::clear);
        self.symbols.restart();
        self.pos = 0;
        self.lost = false;
        self.dice = Dice::new();
        self.data_dice = Dice::new();
        self.data_count = 0;
        self.data_phase = 0.0;
        self.data_hz = DATA_HZ[0];
    }

    pub fn set(&mut self, p: [f32; 4]) {
        let [low, high] = codec_band(p[0]);
        self.low = Cut::new(low, std::f32::consts::FRAC_1_SQRT_2, self.rate);
        self.high = FLAT.map(|q| Cut::new(high, q, self.rate));
        self.bits = codec_bits(p[1]);
        self.loss = codec_loss(p[1]);
        self.symbols.set(baud_rate(p[2]), self.rate);
        self.data = p[3].clamp(0.0, 1.0);
    }

    pub fn process(&mut self, buf: &mut [Frame]) {
        let piece = self.sides[0].last.len();
        for f in buf.iter_mut() {
            if self.pos == 0 {
                self.lost = self.dice.roll() < self.loss;
            }
            let symbol = self.symbols.tick();
            let tone = self.data_tone(symbol);
            for (x, s) in f.iter_mut().zip(&mut self.sides) {
                let mut y = s.into[0].high(&self.low, *x);
                for (stage, cut) in s.into[1..].iter_mut().zip(&self.high) {
                    y = stage.low(cut, y);
                }
                let range = s.range.next(y.abs());
                let level = s.level.next(y.abs());
                if symbol {
                    let sent = y + self.data * (0.7 * level * tone - 0.5 * y);
                    s.held = expand(quantise(compress((sent / range).clamp(-1.0, 1.0)), self.bits)) * range;
                }
                if !self.lost {
                    s.last[self.pos] = s.held;
                }
                let mut y = s.last[self.pos];
                for (stage, cut) in s.out.iter_mut().zip(&self.high) {
                    y = stage.low(cut, y);
                }
                *x = knee(y);
            }
            self.pos = (self.pos + 1) % piece;
        }
    }

    /// The data's tone: one of two, chosen anew for each bit, with no step between them.
    fn data_tone(&mut self, symbol: bool) -> f32 {
        if symbol {
            if self.data_count == 0 {
                self.data_hz = DATA_HZ[(self.data_dice.roll() < 0.5) as usize];
            }
            self.data_count = (self.data_count + 1) % SYMBOLS_PER_BIT;
        }
        self.data_phase = (self.data_phase + self.data_hz / self.rate).fract();
        (self.data_phase * std::f32::consts::TAU).sin()
    }
}
