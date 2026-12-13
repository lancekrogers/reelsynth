//! The audio callback's thread priority. On Linux the first callback asks for real-time
//! (SCHED_FIFO) scheduling, which works when the user may raise it (an `rtprio` limit, as audio
//! groups grant); otherwise the thread stays as it was and the reason is reported. Elsewhere the
//! system already runs audio callbacks at its own audio priority.

use std::sync::atomic::{AtomicU8, Ordering};

/// The SCHED_FIFO priority asked for: under the sound server's own threads.
pub const RT_PRIORITY: i32 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    /// No callback has run yet.
    Unknown,
    /// Real-time scheduling was granted.
    RealTime,
    /// The system refused real-time scheduling: no permission.
    Refused,
    /// Real-time scheduling failed for another reason.
    Failed,
    /// The system sets the callback's priority itself (macOS, Windows).
    System,
}

impl Priority {
    pub fn text(self) -> &'static str {
        match self {
            Priority::Unknown => "not started",
            Priority::RealTime => "real-time",
            Priority::Refused => "normal (real-time not permitted: needs an rtprio limit)",
            Priority::Failed => "normal (real-time failed)",
            Priority::System => "set by the system",
        }
    }

    pub(crate) fn store(self, a: &AtomicU8) {
        a.store(self as u8, Ordering::Relaxed);
    }

    pub(crate) fn load(a: &AtomicU8) -> Priority {
        match a.load(Ordering::Relaxed) {
            1 => Priority::RealTime,
            2 => Priority::Refused,
            3 => Priority::Failed,
            4 => Priority::System,
            _ => Priority::Unknown,
        }
    }
}

/// Raises the calling thread to real-time priority where that is up to the app.
#[cfg(target_os = "linux")]
pub fn raise() -> Priority {
    let param = libc::sched_param { sched_priority: RT_PRIORITY };
    // SAFETY: pthread_self is always valid for the calling thread and param outlives the call.
    let r = unsafe { libc::pthread_setschedparam(libc::pthread_self(), libc::SCHED_FIFO, &param) };
    match r {
        0 => Priority::RealTime,
        libc::EPERM => Priority::Refused,
        _ => Priority::Failed,
    }
}

#[cfg(not(target_os = "linux"))]
pub fn raise() -> Priority {
    Priority::System
}
