//! The synthesizer as a tablet app: the same panel, sound and tapes as on a computer, started
//! from the tablet's own entry point. Empty on every other system. See docs/ipad.md and
//! docs/android.md.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "ios")]
mod files;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
mod life;
#[cfg(target_os = "ios")]
mod log_ios;
#[cfg(target_abi = "sim")]
mod script;
#[cfg(target_os = "ios")]
mod sound;

#[cfg(target_os = "ios")]
pub use ios::reel_start;
