//! Finds a touchscreen under /dev/input and reads it on a background thread.

use std::fs::{self, File};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use super::mt::{
    ABS_MT_POSITION_X, ABS_MT_POSITION_Y, ABS_MT_PRESSURE, ABS_MT_SLOT, ABS_MT_TOUCH_MAJOR, ABS_MT_TRACKING_ID,
    ABS_MT_WIDTH_MAJOR, Axis, Contact, EV_ABS, Fed, MAX_SLOTS, Mt, Size,
};
use super::{DeviceInfo, Msg};

const INPUT_PROP_DIRECT: usize = 0x01;
const REOPEN_EVERY: Duration = Duration::from_secs(2);
const LONG: usize = std::mem::size_of::<libc::c_ulong>();
const EVENT_SIZE: usize = 2 * LONG + 8;

const fn eviocg<T>(nr: u32) -> libc::Ioctl {
    libc::_IOR::<T>(b'E' as u32, nr)
}

const EVIOCGNAME: libc::Ioctl = eviocg::<[u8; 256]>(0x06);
const EVIOCGPROP: libc::Ioctl = eviocg::<[u8; 4]>(0x09);
const EVIOCGMTSLOTS: libc::Ioctl = eviocg::<MtSlots>(0x0a);
const EVIOCGBIT_ABS: libc::Ioctl = eviocg::<[u8; 8]>(0x20 + EV_ABS as u32);
const EVIOCSCLOCKID: libc::Ioctl = libc::_IOW::<libc::c_int>(b'E' as u32, 0xa0);

const fn eviocgabs(code: u16) -> libc::Ioctl {
    eviocg::<libc::input_absinfo>(0x40 + code as u32)
}

#[repr(C)]
struct MtSlots {
    code: u32,
    values: [i32; MAX_SLOTS],
}

pub struct Device {
    file: File,
    info: DeviceInfo,
    x: Axis,
    y: Axis,
    size: Size,
}

pub fn spawn(device: Option<PathBuf>, ctx: egui::Context) -> Receiver<Msg> {
    let (tx, rx) = channel();
    let fail = tx.clone();
    let started = thread::Builder::new().name("direct-touch".into()).spawn(move || run(device, &tx, &ctx));
    if let Err(e) = started {
        let _ = fail.send(Msg::Unavailable(format!("could not start the reader: {e}")));
    }
    rx
}

fn run(device: Option<PathBuf>, tx: &Sender<Msg>, ctx: &egui::Context) {
    let mut opened_once = false;
    loop {
        let msg = match open(device.as_deref()) {
            Ok(dev) => {
                opened_once = true;
                if tx.send(Msg::Opened(dev.info.clone())).is_err() {
                    return;
                }
                ctx.request_repaint();
                Msg::Lost(read_loop(&dev, tx, ctx))
            }
            Err(why) if !opened_once => Msg::Unavailable(why),
            Err(_) => {
                thread::sleep(REOPEN_EVERY);
                continue;
            }
        };
        let give_up = matches!(msg, Msg::Unavailable(_));
        if tx.send(msg).is_err() || give_up {
            ctx.request_repaint();
            return;
        }
        ctx.request_repaint();
        thread::sleep(REOPEN_EVERY);
    }
}

fn read_loop(dev: &Device, tx: &Sender<Msg>, ctx: &egui::Context) -> String {
    let fd = dev.file.as_raw_fd();
    let mut mt = Mt::new(dev.info.slots, dev.x, dev.y).with_size(dev.size);
    // Sizes are extra: a device that will not report them still plays by position.
    let _ = read_sizes(fd, &mut mt);
    match read_slots(fd, mt.slot_count()) {
        Ok((ids, xs, ys, cur)) => {
            mt.resync(&ids, &xs, &ys, cur, Duration::ZERO, false);
        }
        Err(e) => return format!("reading touch state: {e}"),
    }
    let mut buf = [0u8; EVENT_SIZE * 64];
    let mut file = &dev.file;
    loop {
        let n = match file.read(&mut buf) {
            Ok(0) => return "the device closed".into(),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if e.raw_os_error() == Some(libc::ENODEV) => {
                return "the touchscreen was unplugged".into();
            }
            Err(e) => return e.to_string(),
        };
        let mut contacts: Vec<Contact> = Vec::new();
        for chunk in buf[..n].as_chunks::<EVENT_SIZE>().0 {
            let (time, kind, code, value) = parse_event(chunk);
            match mt.feed(kind, code, value, time) {
                Fed::Nothing => {}
                Fed::Frame(cs) => contacts.extend(cs),
                Fed::Resync => {
                    let _ = read_sizes(fd, &mut mt);
                    match read_slots(fd, mt.slot_count()) {
                        Ok((ids, xs, ys, cur)) => contacts.extend(mt.resync(&ids, &xs, &ys, cur, time, true)),
                        Err(e) => return format!("resync after dropped events: {e}"),
                    }
                }
            }
        }
        if !contacts.is_empty() {
            let seen = Instant::now();
            if tx.send(Msg::Frame { contacts, seen }).is_err() {
                return "the window closed".into();
            }
            ctx.request_repaint();
        }
    }
}

fn parse_event(b: &[u8; EVENT_SIZE]) -> (Duration, u16, u16, i32) {
    let word = |i: usize| {
        let mut w = [0u8; 8];
        let s = &b[i * LONG..(i + 1) * LONG];
        if cfg!(target_endian = "little") {
            w[..LONG].copy_from_slice(s);
            u64::from_le_bytes(w)
        } else {
            w[8 - LONG..].copy_from_slice(s);
            u64::from_be_bytes(w)
        }
    };
    let (sec, usec) = (word(0), word(1));
    let rest = &b[2 * LONG..];
    let kind = u16::from_ne_bytes([rest[0], rest[1]]);
    let code = u16::from_ne_bytes([rest[2], rest[3]]);
    let value = i32::from_ne_bytes([rest[4], rest[5], rest[6], rest[7]]);
    let time = Duration::from_secs(sec) + Duration::from_micros(usec.min(999_999));
    (time, kind, code, value)
}

fn ioctl_read<T>(fd: i32, req: libc::Ioctl, out: &mut T) -> io::Result<()> {
    // SAFETY: every request used here writes at most size_of::<T>() bytes into `out`.
    let r = unsafe { libc::ioctl(fd, req, std::ptr::from_mut(out)) };
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

fn absinfo(fd: i32, code: u16) -> io::Result<libc::input_absinfo> {
    let mut info = libc::input_absinfo { value: 0, minimum: 0, maximum: 0, fuzz: 0, flat: 0, resolution: 0 };
    ioctl_read(fd, eviocgabs(code), &mut info)?;
    Ok(info)
}

type SlotState = (Vec<i32>, Vec<i32>, Vec<i32>, i32);

fn read_slots(fd: i32, slots: usize) -> io::Result<SlotState> {
    let read = |code: u16| -> io::Result<Vec<i32>> {
        let mut s = MtSlots { code: u32::from(code), values: [0; MAX_SLOTS] };
        ioctl_read(fd, EVIOCGMTSLOTS, &mut s)?;
        Ok(s.values[..slots].to_vec())
    };
    let ids = read(ABS_MT_TRACKING_ID)?;
    let xs = read(ABS_MT_POSITION_X)?;
    let ys = read(ABS_MT_POSITION_Y)?;
    let cur = absinfo(fd, ABS_MT_SLOT)?.value;
    Ok((ids, xs, ys, cur))
}

fn read_sizes(fd: i32, mt: &mut Mt) -> io::Result<()> {
    let slots = mt.slot_count();
    for code in mt.size().codes() {
        let mut s = MtSlots { code: u32::from(code), values: [0; MAX_SLOTS] };
        ioctl_read(fd, EVIOCGMTSLOTS, &mut s)?;
        mt.set_slot_sizes(code, &s.values[..slots]);
    }
    Ok(())
}

fn bit(bytes: &[u8], n: usize) -> bool {
    bytes.get(n / 8).is_some_and(|b| b & (1 << (n % 8)) != 0)
}

/// A sysfs capability bitmap: hex words, most significant first, each one `long` wide.
fn sysfs_bit(text: &str, n: usize) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    let bits = LONG * 8;
    let Some(idx) = words.len().checked_sub(1 + n / bits) else {
        return false;
    };
    u64::from_str_radix(words[idx], 16).is_ok_and(|w| w & (1 << (n % bits)) != 0)
}

fn is_touchscreen_sysfs(event: &Path) -> bool {
    let read = |f: &str| fs::read_to_string(event.join("device").join(f)).unwrap_or_default();
    let abs = read("capabilities/abs");
    let props = read("properties");
    sysfs_bit(&abs, ABS_MT_POSITION_X as usize)
        && sysfs_bit(&abs, ABS_MT_POSITION_Y as usize)
        && sysfs_bit(&props, INPUT_PROP_DIRECT)
}

/// /dev/input/eventN for every touchscreen sysfs lists, lowest N first.
pub fn touchscreens() -> Vec<PathBuf> {
    let Ok(dir) = fs::read_dir("/sys/class/input") else {
        return Vec::new();
    };
    let mut found: Vec<(u32, PathBuf)> = dir
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let n: u32 = name.strip_prefix("event")?.parse().ok()?;
            is_touchscreen_sysfs(&e.path()).then(|| (n, Path::new("/dev/input").join(&name)))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, p)| p).collect()
}

pub fn open(device: Option<&Path>) -> Result<Device, String> {
    let candidates = match device {
        Some(p) => vec![p.to_path_buf()],
        None => touchscreens(),
    };
    if candidates.is_empty() {
        return Err("no touchscreen found".into());
    }
    let mut first_err = None;
    for path in &candidates {
        match open_one(path) {
            Ok(d) => return Ok(d),
            Err(e) => {
                first_err.get_or_insert(e);
            }
        }
    }
    Err(first_err.unwrap_or_default())
}

fn open_one(path: &Path) -> Result<Device, String> {
    let shown = path.display();
    let file = File::open(path).map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => {
            format!("permission denied on {shown} - add your user to the input group")
        }
        io::ErrorKind::NotFound => format!("{shown} does not exist"),
        _ => format!("{shown}: {e}"),
    })?;
    let fd = file.as_raw_fd();
    let fail = |what: &str, e: io::Error| format!("{shown}: {what}: {e}");
    let mut abs = [0u8; 8];
    ioctl_read(fd, EVIOCGBIT_ABS, &mut abs).map_err(|e| fail("axes", e))?;
    let mut props = [0u8; 4];
    ioctl_read(fd, EVIOCGPROP, &mut props).map_err(|e| fail("properties", e))?;
    let multitouch = bit(&abs, ABS_MT_POSITION_X as usize) && bit(&abs, ABS_MT_POSITION_Y as usize);
    if !multitouch || !bit(&props, INPUT_PROP_DIRECT) {
        return Err(format!("{shown} is not a multitouch touchscreen"));
    }
    if !bit(&abs, ABS_MT_SLOT as usize) || !bit(&abs, ABS_MT_TRACKING_ID as usize) {
        return Err(format!("{shown} uses the old multitouch protocol (no slots)"));
    }
    let x = absinfo(fd, ABS_MT_POSITION_X).map_err(|e| fail("x range", e))?;
    let y = absinfo(fd, ABS_MT_POSITION_Y).map_err(|e| fail("y range", e))?;
    let slot = absinfo(fd, ABS_MT_SLOT).map_err(|e| fail("slots", e))?;
    let size_axis = |code: u16| {
        bit(&abs, code as usize)
            .then(|| absinfo(fd, code).ok())
            .flatten()
            .map(|a| Axis { min: a.minimum, max: a.maximum })
    };
    let size = Size {
        pressure: size_axis(ABS_MT_PRESSURE),
        major: size_axis(ABS_MT_TOUCH_MAJOR),
        width: size_axis(ABS_MT_WIDTH_MAJOR),
    };
    let mut name = [0u8; 256];
    ioctl_read(fd, EVIOCGNAME, &mut name).map_err(|e| fail("name", e))?;
    let len = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    let name = String::from_utf8_lossy(&name[..len]).into_owned();
    let mono: libc::c_int = libc::CLOCK_MONOTONIC;
    // SAFETY: EVIOCSCLOCKID reads one int from the pointer.
    unsafe { libc::ioctl(fd, EVIOCSCLOCKID, &raw const mono) };
    let extent = |a: &libc::input_absinfo| {
        let span = f64::from(a.maximum) - f64::from(a.minimum);
        if a.resolution > 0 { span / f64::from(a.resolution) } else { span }
    };
    let height = extent(&y);
    let aspect = if height > 0.0 { extent(&x) / height } else { 1.0 };
    let slots = usize::try_from(slot.maximum + 1).unwrap_or(1).clamp(1, MAX_SLOTS);
    Ok(Device {
        file,
        info: DeviceInfo { name, path: shown.to_string(), slots, aspect },
        x: Axis { min: x.minimum, max: x.maximum },
        y: Axis { min: y.minimum, max: y.maximum },
        size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sysfs_bitmaps_count_from_the_last_word() {
        let abs = if LONG == 8 { "673800001000003" } else { "6738000 1000003" };
        assert!(sysfs_bit(abs, 0) && sysfs_bit(abs, 1));
        assert!(!sysfs_bit(abs, 2));
        for code in [ABS_MT_SLOT, ABS_MT_POSITION_X, ABS_MT_POSITION_Y, ABS_MT_TRACKING_ID] {
            assert!(sysfs_bit(abs, code as usize), "{code:#x}");
        }
        assert!(sysfs_bit("2", INPUT_PROP_DIRECT));
        assert!(!sysfs_bit("1", INPUT_PROP_DIRECT));
        assert!(!sysfs_bit("", 3));
    }

    #[test]
    fn the_event_layout_matches_the_kernel() {
        assert_eq!(EVENT_SIZE, std::mem::size_of::<libc::input_event>());
    }

    #[test]
    fn an_event_parses_with_its_timestamp() {
        let mut b = Vec::new();
        let long = |v: u64| v.to_ne_bytes()[..LONG].to_vec();
        if cfg!(target_endian = "big") {
            unreachable!("only little-endian is checked here");
        }
        b.extend(long(12));
        b.extend(long(345_678));
        b.extend(EV_ABS.to_ne_bytes());
        b.extend(ABS_MT_TRACKING_ID.to_ne_bytes());
        b.extend((-1i32).to_ne_bytes());
        assert_eq!(b.len(), EVENT_SIZE);
        let (t, kind, code, value) = parse_event(b.as_slice().try_into().unwrap());
        assert_eq!(t, Duration::from_micros(12_345_678));
        assert_eq!((kind, code, value), (EV_ABS, ABS_MT_TRACKING_ID, -1));
    }

    #[test]
    #[allow(clippy::unnecessary_cast)]
    fn the_ioctl_numbers_match_the_kernel_headers() {
        if LONG == 8 && cfg!(target_arch = "x86_64") {
            assert_eq!(EVIOCGNAME as u64, 0x8100_4506);
            assert_eq!(EVIOCGPROP as u64, 0x8004_4509);
            assert_eq!(EVIOCGBIT_ABS as u64, 0x8008_4523);
            assert_eq!(eviocgabs(ABS_MT_POSITION_X) as u64, 0x8018_4575);
            assert_eq!(EVIOCSCLOCKID as u64, 0x4004_45a0);
            assert_eq!(EVIOCGMTSLOTS as u64, 0x8104_450a);
        }
    }

    #[test]
    fn a_missing_device_says_so() {
        let missing = std::env::temp_dir().join(format!("reelsynth-no-such-event-{}", std::process::id()));
        let e = open(Some(&missing)).err().unwrap();
        assert!(e.contains("does not exist"), "{e}");
    }

    /// Run by hand on a machine with a touchscreen: just test touchscreen -- --ignored --nocapture
    #[test]
    #[ignore = "needs a touchscreen and read access to it"]
    fn finds_and_reads_this_machines_touchscreen() {
        let all = touchscreens();
        eprintln!("touchscreens: {all:?}");
        let dev = open(None).expect("open");
        eprintln!("{:?} x {:?} y {:?} size {:?}", dev.info, dev.x, dev.y, dev.size);
        let (ids, xs, ys, cur) = read_slots(dev.file.as_raw_fd(), dev.info.slots).expect("slots");
        eprintln!("tracking {ids:?} x {xs:?} y {ys:?} current slot {cur}");
        assert!(dev.info.slots >= 2);
        assert!(dev.x.max > dev.x.min && dev.y.max > dev.y.min);
    }
}
