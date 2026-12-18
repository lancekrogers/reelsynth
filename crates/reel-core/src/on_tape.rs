//! A sound kept on tape as data: its sound file's text as a quiet run of samples, one bit a
//! frame, so the tape can be lifted and dropped back into a sound slot. A recording a sampler
//! plays is not in it, only that recording's file name, as in a sound file.

use crate::preset;
use crate::sound::Sound;
use reel_dsp::Frame;

/// The start of every run; never changes.
const MAGIC: &[u8; 8] = b"reelsnd1";
/// How loud the data is when the tape plays over it: about -30 dB.
pub const LOUDNESS: f32 = 0.03;
/// The longest text kept, far above what a sound takes.
const MOST: usize = 64 * 1024;
const HEAD: usize = MAGIC.len() + 4;
const CHECK: usize = 4;
/// The most frames a sound takes; nothing longer needs to be read to look for one.
pub const MOST_FRAMES: usize = (HEAD + MOST + CHECK) * 8;

fn check(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |h, b| (h ^ *b as u32).wrapping_mul(0x0100_0193))
}

pub fn to_frames(s: &Sound) -> Vec<Frame> {
    let text = preset::to_text(s);
    let mut bytes = MAGIC.to_vec();
    bytes.extend((text.len() as u32).to_le_bytes());
    bytes.extend(text.as_bytes());
    bytes.extend(check(&bytes).to_le_bytes());
    let bits = bytes.iter().flat_map(|b| (0..8).map(move |k| b >> k & 1 == 1));
    bits.map(|on| [if on { LOUDNESS } else { -LOUDNESS }; 2]).collect()
}

/// The sound `frames` hold, if they begin with a whole one, with or without silence before it.
pub fn from_frames(frames: &[Frame]) -> Option<Sound> {
    let start = frames.iter().position(|f| f[0] != 0.0)?;
    let frames = &frames[start..];
    let read = |from: usize, n: usize| -> Option<Vec<u8>> {
        let bits = frames.get(from * 8..(from + n) * 8)?;
        Some(bits.chunks(8).map(|b| b.iter().enumerate().fold(0, |v, (k, f)| v | ((f[0] > 0.0) as u8) << k)).collect())
    };
    let head = read(0, HEAD)?;
    if head[..MAGIC.len()] != MAGIC[..] {
        return None;
    }
    let len = u32::from_le_bytes(head[MAGIC.len()..].try_into().ok()?) as usize;
    if len > MOST {
        return None;
    }
    let all = read(0, HEAD + len)?;
    if read(HEAD + len, CHECK)? != check(&all).to_le_bytes() {
        return None;
    }
    preset::parse(std::str::from_utf8(&all[HEAD..]).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sounds;

    #[test]
    fn every_sound_comes_back_whole_and_a_damaged_one_does_not() {
        let sounds = Sounds::default();
        for bank in [&sounds.synth, &sounds.drum] {
            for i in 0..crate::SLOTS {
                let s = bank.slot(i).sound.clamped();
                let frames = to_frames(&s);
                assert!(frames.len() < MOST_FRAMES);
                assert!(frames.iter().all(|f| f[0].abs() == LOUDNESS));
                let mut late = vec![[0.0; 2]; 777];
                late.extend(&frames);
                late.extend(vec![[0.2; 2]; 50]);
                let want = preset::to_text(&s);
                assert_eq!(preset::to_text(&from_frames(&frames).unwrap()), want);
                assert_eq!(preset::to_text(&from_frames(&late).unwrap()), want);
                let mut hurt = frames.clone();
                hurt[frames.len() / 2][0] *= -1.0;
                assert!(from_frames(&hurt).is_none());
                assert!(from_frames(&frames[..frames.len() - 1]).is_none());
            }
        }
        assert!(from_frames(&[]).is_none());
        assert!(from_frames(&vec![[0.5; 2]; 4000]).is_none());
    }

    /// Tapes keep these runs for good: the first bytes and their place must never move.
    #[test]
    fn the_run_begins_as_it_always_has() {
        let frames = to_frames(&Sounds::default().synth.slot(0).sound);
        let first: String = frames[..16].iter().map(|f| if f[0] > 0.0 { '1' } else { '0' }).collect();
        assert_eq!(first, "0100111010100110");
    }
}
