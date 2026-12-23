//! A number that stays the same on this machine and differs on others, for the bit pattern
//! engine's rows. It comes from the identifier the system keeps for the machine, hashed, so the
//! identifier itself goes nowhere. `REELSYNTH_MACHINE` (any text) stands in for it.

use crate::dirs::{APP, Platform};
use reel_dsp::bits::DEFAULT_MACHINE;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

pub const MACHINE_ENV: &str = "REELSYNTH_MACHINE";

static NUMBER: OnceLock<u64> = OnceLock::new();

/// This machine's number, read once.
pub fn machine() -> u64 {
    *NUMBER.get_or_init(|| number(std::env::var(MACHINE_ENV).ok(), || identifier(Platform::current())))
}

/// On a tablet, where apps are told no identifier: a number drawn once and kept in `folder`.
/// To be called before the first `machine`.
pub fn keep_in(folder: &Path) {
    let _ = NUMBER.set(kept(&folder.join("machine")));
}

fn kept(file: &Path) -> u64 {
    if let Some(n) = std::fs::read_to_string(file).ok().and_then(|t| t.trim().parse().ok()) {
        return n;
    }
    let n = RandomState::new().hash_one(std::time::SystemTime::now());
    let _ = file.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(file, format!("{n}\n"));
    n
}

/// The number for the text in `given`, or else for the system's identifier; the engine's own
/// when there is neither.
pub fn number(given: Option<String>, system: impl FnOnce() -> Option<String>) -> u64 {
    let text = |t: String| Some(t.trim().to_string()).filter(|t| !t.is_empty());
    given.and_then(text).or_else(|| system().and_then(text)).map_or(DEFAULT_MACHINE, |t| hash(&t))
}

/// FNV-1a over the app's name and `text`.
fn hash(text: &str) -> u64 {
    APP.bytes().chain(text.bytes()).fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

fn identifier(platform: Platform) -> Option<String> {
    match platform {
        Platform::Linux => {
            ["/etc/machine-id", "/var/lib/dbus/machine-id"].iter().find_map(|p| std::fs::read_to_string(p).ok())
        }
        Platform::Ios => None,
        Platform::Mac => {
            let out = output("/usr/sbin/ioreg", &["-rd1", "-c", "IOPlatformExpertDevice"])?;
            let line = out.lines().find(|l| l.contains("IOPlatformUUID"))?;
            line.split('"').nth(3).map(str::to_string)
        }
        Platform::Windows => {
            let out = output("reg", &["query", r"HKLM\SOFTWARE\Microsoft\Cryptography", "/v", "MachineGuid"])?;
            out.split_whitespace().last().map(str::to_string)
        }
    }
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok().filter(|o| o.status.success())?;
    String::from_utf8(out.stdout).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_number_is_drawn_once_and_differs_between_folders() {
        let root = std::env::temp_dir().join(format!("reelsynth-machine-{}", std::process::id()));
        let (a, b) = (kept(&root.join("a/machine")), kept(&root.join("b/machine")));
        assert_eq!(kept(&root.join("a/machine")), a);
        assert_ne!(a, b);
        let _ = std::fs::remove_dir_all(root);
    }
}
