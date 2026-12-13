use crate::Frame;
use std::io::{self, Write};
use std::path::Path;

/// Writes 16-bit stereo PCM.
pub fn write(path: &Path, frames: &[Frame], rate: u32) -> io::Result<()> {
    let data_len = (frames.len() * 4) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for f in frames {
        for &s in f {
            let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            b.extend_from_slice(&v.to_le_bytes());
        }
    }
    std::fs::File::create(path)?.write_all(&b)
}

/// Writes 32-bit float stereo, so a sample reads back exactly as it was.
pub fn write_float(path: &Path, frames: &[Frame], rate: u32) -> io::Result<()> {
    let data_len = (frames.len() * 8) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&3u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 8).to_le_bytes());
    b.extend_from_slice(&8u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for f in frames {
        for &s in f {
            b.extend_from_slice(&s.to_le_bytes());
        }
    }
    let tmp = path.with_extension("wav.part");
    std::fs::File::create(&tmp)?.write_all(&b)?;
    std::fs::rename(&tmp, path)
}

/// Sound read from a WAV file: stereo frames (a mono file plays on both sides, more channels
/// keep the first two) and the file's rate.
pub struct WavData {
    pub frames: Vec<Frame>,
    pub rate: u32,
}

/// Reads PCM (8, 16, 24 or 32 bit) or float (32 or 64 bit) WAV bytes. Errors say what is wrong
/// in words.
pub fn read(bytes: &[u8]) -> Result<WavData, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let mut at = 12;
    let mut format = None;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let len = u32_at(bytes, at + 4) as usize;
        let body = at + 8;
        let end = body.saturating_add(len).min(bytes.len());
        if id == b"fmt " {
            if end - body < 16 {
                return Err("the format chunk is too short".into());
            }
            let mut tag = u16_at(bytes, body);
            if tag == 0xFFFE && end - body >= 26 {
                tag = u16_at(bytes, body + 24);
            }
            let channels = u16_at(bytes, body + 2) as usize;
            let rate = u32_at(bytes, body + 4);
            let bits = u16_at(bytes, body + 14) as usize;
            format = Some((tag, channels, rate, bits));
        } else if id == b"data" {
            let (tag, channels, rate, bits) = format.ok_or("the sound data comes before its format")?;
            if channels == 0 || rate == 0 {
                return Err("the file has no channels or no rate".into());
            }
            let width = bits / 8;
            let sample = |s: &[u8]| -> Option<f32> {
                Some(match (tag, bits) {
                    (1, 8) => (s[0] as f32 - 128.0) / 128.0,
                    (1, 16) => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
                    (1, 24) => (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8_388_608.0,
                    (1, 32) => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
                    (3, 32) => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                    (3, 64) => f64::from_le_bytes(s[..8].try_into().ok()?) as f32,
                    _ => return None,
                })
            };
            if !matches!((tag, bits), (1, 8) | (1, 16) | (1, 24) | (1, 32) | (3, 32) | (3, 64)) {
                return Err(format!("{bits}-bit {} sound is not supported", if tag == 3 { "float" } else { "PCM" }));
            }
            let frame_bytes = width * channels;
            let mut frames = Vec::with_capacity((end - body) / frame_bytes);
            for f in bytes[body..end].chunks_exact(frame_bytes) {
                let l = sample(&f[..width]).ok_or("unsupported sample format")?;
                let r =
                    if channels > 1 { sample(&f[width..2 * width]).ok_or("unsupported sample format")? } else { l };
                let clean = |x: f32| if x.is_finite() { x.clamp(-4.0, 4.0) } else { 0.0 };
                frames.push([clean(l), clean(r)]);
            }
            return Ok(WavData { frames, rate });
        }
        at = body + len + (len & 1);
    }
    Err("the file has no sound data".into())
}
