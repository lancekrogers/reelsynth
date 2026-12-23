//! Log lines and panics go to NSLog, so they show in the system log and on the console of
//! `xcrun simctl launch --console-pty`.

use objc2_foundation::{NSString, ns_string};

unsafe extern "C" {
    fn NSLog(format: &NSString, ...);
}

fn nslog(line: &str) {
    let s = NSString::from_str(line);
    // SAFETY: "%@" takes exactly one object argument, which `s` is and outlives the call.
    unsafe { NSLog(ns_string!("%@"), &*s) };
}

struct NsLogger;

impl log::Log for NsLogger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        let ours = m.target().starts_with("reel");
        m.level() <= if ours { log::Level::Info } else { log::Level::Error }
    }

    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            nslog(&format!("reelsynth {}: {}", r.level(), r.args()));
        }
    }

    fn flush(&self) {}
}

pub fn install() {
    static LOGGER: NsLogger = NsLogger;
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
    std::panic::set_hook(Box::new(|info| {
        nslog(&format!("reelsynth panic: {info}"));
        let trace = std::backtrace::Backtrace::force_capture().to_string();
        for line in trace.lines() {
            nslog(&format!("reelsynth panic:   {line}"));
        }
    }));
}
