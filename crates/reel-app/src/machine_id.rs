//! A number that stays the same on this machine and differs on others, for the bit pattern
//! engine's rows. It comes from the identifier the system keeps for the machine, hashed, so the
//! identifier itself goes nowhere. `REELSYNTH_MACHINE` (any text) stands in for it.

use crate::dirs::{APP, Platform};
use reel_dsp::bits::DEFAULT_MACHINE;
use std::process::Command;
use std::sync::OnceLock;

pub const MACHINE_ENV: &str = "REELSYNTH_MACHINE";

/// This machine's number, read once.
pub fn machine() -> u64 {
    static NUMBER: OnceLock<u64> = OnceLock::new();
    *NUMBER.get_or_init(|| number(std::env::var(MACHINE_ENV).ok(), || identifier(Platform::current())))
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
