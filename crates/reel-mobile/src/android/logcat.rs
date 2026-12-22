//! Log lines and panics go to the system log: `adb logcat -s reelsynth`.

use std::ffi::{CString, c_char, c_int};

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

const INFO: c_int = 4;
const WARN: c_int = 5;
const ERROR: c_int = 6;

fn write(prio: c_int, line: &str) {
    let Ok(text) = CString::new(line.replace('\0', " ")) else {
        return;
    };
    // SAFETY: both are C strings that outlive the call.
    unsafe { __android_log_write(prio, c"reelsynth".as_ptr(), text.as_ptr()) };
}

struct Logcat;

impl log::Log for Logcat {
    fn enabled(&self, m: &log::Metadata) -> bool {
        let ours = m.target().starts_with("reel");
        m.level() <= if ours { log::Level::Info } else { log::Level::Error }
    }

    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            let prio = match r.level() {
                log::Level::Error => ERROR,
                log::Level::Warn => WARN,
                _ => INFO,
            };
            write(prio, &r.args().to_string());
        }
    }

    fn flush(&self) {}
}

pub fn install() {
    static LOGGER: Logcat = Logcat;
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
    std::panic::set_hook(Box::new(|info| {
        write(ERROR, &format!("panic: {info}"));
        let trace = std::backtrace::Backtrace::force_capture().to_string();
        for line in trace.lines() {
            write(ERROR, &format!("panic:   {line}"));
        }
    }));
}
