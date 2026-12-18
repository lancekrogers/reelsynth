//! Finds the pitch of one note in a stretch of sound, to a fraction of a cent. The sound is
//! compared with itself moved along: first coarsely, for the period, then at many periods'
//! distance, where an error is divided by how many there are.

use crate::note_hz;

/// The lowest and the highest pitch found, in Hz.
pub const RANGE: (f64, f64) = (27.0, 4_200.0);
/// How alike a sound and itself one period on must be to count as a note, 0 to 1.
const CLEAR: f64 = 0.85;
/// A first peak within this share of the best is the period, not a multiple of it.
const FIRST: f64 = 0.92;
/// The quietest sound measured, as a root mean square.
pub const QUIETEST: f64 = 5e-4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pitch {
    pub hz: f64,
    /// The nearest key, as a MIDI note number.
    pub note: i32,
    /// How far above it, in cents, from -50 to 50.
    pub cents: f64,
}

impl Pitch {
    pub fn of(hz: f64) -> Pitch {
        let exact = 69.0 + 12.0 * (hz / note_hz(69.0) as f64).log2();
        let note = exact.round();
        Pitch { hz, note: note as i32, cents: 100.0 * (exact - note) }
    }
}

/// How many frames to give [`pitch`] for a sound at `rate`.
pub fn window(rate: f64) -> usize {
    (0.17 * rate) as usize
}

/// How alike `x` and itself `lag` on are: 1 the same, 0 unrelated.
fn alike(x: &[f64], lag: usize, len: usize) -> f64 {
    let (mut same, mut power) = (0.0, 1e-30);
    for (a, b) in x[..len].iter().zip(&x[lag..lag + len]) {
        same += a * b;
        power += a * a + b * b;
    }
    2.0 * same / power
}

/// Where between -1 and 1 the top of a curve through three points is, and its height.
fn top(a: f64, b: f64, c: f64) -> (f64, f64) {
    let bend = a - 2.0 * b + c;
    if bend >= 0.0 {
        return (0.0, b);
    }
    let at = (0.5 * (a - c) / bend).clamp(-1.0, 1.0);
    (at, b - 0.25 * (a - c) * at)
}

/// The pitch of the note in `sound`, or none when it is too quiet, or not one clear note.
pub fn pitch(sound: &[f32], rate: f64) -> Option<Pitch> {
    let n = sound.len();
    if n < window(rate) / 2 {
        return None;
    }
    let mean = sound.iter().map(|v| *v as f64).sum::<f64>() / n as f64;
    let x: Vec<f64> = sound.iter().map(|v| *v as f64 - mean).collect();
    let rms = (x.iter().map(|v| v * v).sum::<f64>() / n as f64).sqrt();
    if !rms.is_finite() || rms < QUIETEST {
        return None;
    }
    let half: Vec<f64> = x.windows(3).step_by(2).map(|w| 0.25 * w[0] + 0.5 * w[1] + 0.25 * w[2]).collect();
    let longest = (0.5 * rate / RANGE.0) as usize + 2;
    let len = half.len().checked_sub(longest).filter(|l| *l > longest)?;
    let curve: Vec<f64> = (0..longest).map(|lag| alike(&half, lag, len)).collect();
    let mut peaks: Vec<(f64, f64)> = Vec::new();
    let mut lag = curve.iter().position(|v| *v < 0.0)?;
    while lag + 1 < longest {
        if curve[lag] > 0.0 && curve[lag] >= curve[lag - 1] && curve[lag] > curve[lag + 1] {
            let (at, height) = top(curve[lag - 1], curve[lag], curve[lag + 1]);
            peaks.push((lag as f64 + at, height));
        }
        lag += 1;
    }
    let best = peaks.iter().fold(0.0f64, |m, p| m.max(p.1));
    if best < CLEAR {
        return None;
    }
    let first = peaks.iter().find(|p| p.1 >= FIRST * best)?.0;
    let mut period = 2.0 * first;
    let room = (n / 2) as f64;
    let mut times = 1.0;
    loop {
        let guess = (period * times).round() as usize;
        let near = [guess - 2, guess - 1, guess, guess + 1, guess + 2];
        let len = n - guess - 2;
        let v = near.map(|lag| alike(&x, lag, len));
        let i = (1..4).max_by(|a, b| v[*a].total_cmp(&v[*b])).unwrap_or(2);
        if v[i] < CLEAR {
            break;
        }
        period = (near[i] as f64 + top(v[i - 1], v[i], v[i + 1]).0) / times;
        let further = (2.0 * times).min((room / period).floor());
        if further <= times {
            break;
        }
        times = further;
    }
    let hz = rate / period;
    (RANGE.0..=RANGE.1).contains(&hz).then(|| Pitch::of(hz))
}
