//! The kernel's multitouch protocol B, turned into contact downs, moves and ups.

use std::time::Duration;

use super::fit::Point;

pub const EV_SYN: u16 = 0x00;
pub const EV_ABS: u16 = 0x03;
pub const SYN_REPORT: u16 = 0;
pub const SYN_DROPPED: u16 = 3;
pub const ABS_MT_SLOT: u16 = 0x2f;
pub const ABS_MT_TOUCH_MAJOR: u16 = 0x30;
pub const ABS_MT_WIDTH_MAJOR: u16 = 0x32;
pub const ABS_MT_POSITION_X: u16 = 0x35;
pub const ABS_MT_POSITION_Y: u16 = 0x36;
pub const ABS_MT_TRACKING_ID: u16 = 0x39;
pub const ABS_MT_PRESSURE: u16 = 0x3a;
pub const MAX_SLOTS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Down,
    Move,
    Up,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    pub id: u64,
    pub phase: Phase,
    /// 0..1 along each device axis.
    pub pos: Point,
    /// Kernel timestamp of the frame (monotonic clock when the device accepted it).
    pub time: Duration,
    /// 0..1 on the pressure axis, where the device has one.
    pub force: Option<f64>,
    /// 0..1 on the touch (else the approach) major axis, where the device has one.
    pub area: Option<f64>,
    /// The device's own values behind `force` and `area`.
    pub raw: Raw,
}

/// Raw axis values of a contact; None where the device has no such axis or has not reported
/// one since the contact began.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Raw {
    pub pressure: Option<i32>,
    pub major: Option<i32>,
}

/// The size axes a device reports besides position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Size {
    pub pressure: Option<Axis>,
    pub major: Option<Axis>,
    pub width: Option<Axis>,
}

impl Size {
    pub fn codes(self) -> impl Iterator<Item = u16> {
        [(self.pressure, ABS_MT_PRESSURE), (self.major, ABS_MT_TOUCH_MAJOR), (self.width, ABS_MT_WIDTH_MAJOR)]
            .into_iter()
            .filter_map(|(a, code)| a.map(|_| code))
    }
}

#[derive(Debug, PartialEq)]
pub enum Fed {
    Nothing,
    Frame(Vec<Contact>),
    /// Events were lost: the caller reads the slot state from the device and calls `resync`.
    Resync,
}

/// A slot's size values are None from a new tracking id until the device reports them, so a
/// new contact never inherits the last one's (often the 0 sent at its lift).
#[derive(Debug, Clone, Copy)]
struct Slot {
    tracking: i32,
    x: i32,
    y: i32,
    pressure: Option<i32>,
    major: Option<i32>,
    width: Option<i32>,
    /// Size codes reported since the last SYN, which a new tracking id in the same frame keeps.
    fresh: u8,
    moved: bool,
    reported: Option<(i32, u64)>,
}

impl Default for Slot {
    fn default() -> Self {
        Slot {
            tracking: -1,
            x: 0,
            y: 0,
            pressure: None,
            major: None,
            width: None,
            fresh: 0,
            moved: false,
            reported: None,
        }
    }
}

fn bit(code: u16) -> u8 {
    match code {
        ABS_MT_PRESSURE => 1,
        ABS_MT_TOUCH_MAJOR => 2,
        ABS_MT_WIDTH_MAJOR => 4,
        _ => 0,
    }
}

impl Slot {
    fn begin(&mut self, tracking: i32) {
        if tracking >= 0 && tracking != self.tracking {
            for code in [ABS_MT_PRESSURE, ABS_MT_TOUCH_MAJOR, ABS_MT_WIDTH_MAJOR] {
                if self.fresh & bit(code) == 0
                    && let Some(f) = slot_size(self, code)
                {
                    *f = None;
                }
            }
        }
        self.tracking = tracking;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Axis {
    pub min: i32,
    pub max: i32,
}

impl Axis {
    fn norm(self, v: i32) -> f64 {
        let span = f64::from(self.max) - f64::from(self.min);
        if span <= 0.0 { 0.0 } else { (f64::from(v) - f64::from(self.min)) / span }
    }

    fn unit(self, v: i32) -> f64 {
        self.norm(v).clamp(0.0, 1.0)
    }
}

#[derive(Debug)]
pub struct Mt {
    slots: Vec<Slot>,
    current: Option<usize>,
    dropping: bool,
    next_id: u64,
    x: Axis,
    y: Axis,
    size: Size,
}

impl Mt {
    pub fn new(slots: usize, x: Axis, y: Axis) -> Self {
        Mt {
            slots: vec![Slot::default(); slots.clamp(1, MAX_SLOTS)],
            current: Some(0),
            dropping: false,
            next_id: 1,
            x,
            y,
            size: Size::default(),
        }
    }

    pub fn with_size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn size(&self) -> Size {
        self.size
    }

    /// One size axis for every slot, read from the device before a `resync`.
    pub fn set_slot_sizes(&mut self, code: u16, values: &[i32]) {
        for (slot, v) in self.slots.iter_mut().zip(values) {
            if let Some(f) = slot_size(slot, code) {
                *f = Some(*v);
            }
        }
    }

    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    pub fn feed(&mut self, kind: u16, code: u16, value: i32, time: Duration) -> Fed {
        if self.dropping {
            if kind == EV_SYN && code == SYN_REPORT {
                self.dropping = false;
                return Fed::Resync;
            }
            return Fed::Nothing;
        }
        match (kind, code) {
            (EV_SYN, SYN_DROPPED) => self.dropping = true,
            (EV_SYN, SYN_REPORT) => {
                let out = self.report(time);
                if !out.is_empty() {
                    return Fed::Frame(out);
                }
            }
            (EV_ABS, ABS_MT_SLOT) => {
                self.current = usize::try_from(value).ok().filter(|&s| s < self.slots.len());
            }
            (EV_ABS, ABS_MT_PRESSURE | ABS_MT_TOUCH_MAJOR | ABS_MT_WIDTH_MAJOR) => {
                if let Some(slot) = self.current.and_then(|s| self.slots.get_mut(s))
                    && let Some(f) = slot_size(slot, code)
                {
                    *f = Some(value);
                    slot.fresh |= bit(code);
                    slot.moved = true;
                }
            }
            (EV_ABS, ABS_MT_TRACKING_ID | ABS_MT_POSITION_X | ABS_MT_POSITION_Y) => {
                if let Some(slot) = self.current.and_then(|s| self.slots.get_mut(s)) {
                    match code {
                        ABS_MT_TRACKING_ID => slot.begin(value),
                        ABS_MT_POSITION_X => {
                            slot.x = value;
                            slot.moved = true;
                        }
                        _ => {
                            slot.y = value;
                            slot.moved = true;
                        }
                    }
                }
            }
            _ => {}
        }
        Fed::Nothing
    }

    /// Takes the device's slot state. With `announce` false the touches already down are
    /// adopted without a down (so a finger resting at start-up never plays); their ups still come.
    pub fn resync(
        &mut self,
        tracking: &[i32],
        xs: &[i32],
        ys: &[i32],
        current: i32,
        time: Duration,
        announce: bool,
    ) -> Vec<Contact> {
        for (i, slot) in self.slots.iter_mut().enumerate() {
            slot.tracking = tracking.get(i).copied().unwrap_or(-1);
            slot.x = xs.get(i).copied().unwrap_or(slot.x);
            slot.y = ys.get(i).copied().unwrap_or(slot.y);
            slot.moved = true;
        }
        self.current = usize::try_from(current).ok().filter(|&s| s < self.slots.len());
        self.dropping = false;
        if announce {
            return self.report(time);
        }
        for slot in &mut self.slots {
            slot.moved = false;
            slot.reported = (slot.tracking >= 0).then(|| {
                self.next_id += 1;
                (slot.tracking, self.next_id - 1)
            });
        }
        Vec::new()
    }

    fn report(&mut self, time: Duration) -> Vec<Contact> {
        let mut out = Vec::new();
        let size = self.size;
        for slot in &mut self.slots {
            let pos = [self.x.norm(slot.x), self.y.norm(slot.y)];
            let force = size.pressure.and_then(|a| slot.pressure.map(|v| a.unit(v)));
            let area = match size.major {
                Some(a) => slot.major.map(|v| a.unit(v)),
                None => size.width.and_then(|a| slot.width.map(|v| a.unit(v))),
            };
            let raw = Raw {
                pressure: size.pressure.and(slot.pressure),
                major: size.major.and(slot.major).or(size.width.and(slot.width)),
            };
            let contact = |id, phase| Contact { id, phase, pos, time, force, area, raw };
            match slot.reported {
                Some((t, id)) if t == slot.tracking && slot.moved => {
                    out.push(contact(id, Phase::Move));
                }
                Some((t, _)) if t == slot.tracking => {}
                Some((_, id)) => {
                    out.push(contact(id, Phase::Up));
                    slot.reported = None;
                }
                None => {}
            }
            if slot.reported.is_none() && slot.tracking >= 0 {
                let id = self.next_id;
                self.next_id += 1;
                slot.reported = Some((slot.tracking, id));
                out.push(contact(id, Phase::Down));
            }
            slot.moved = false;
            slot.fresh = 0;
        }
        out
    }
}

fn slot_size(slot: &mut Slot, code: u16) -> Option<&mut Option<i32>> {
    match code {
        ABS_MT_PRESSURE => Some(&mut slot.pressure),
        ABS_MT_TOUCH_MAJOR => Some(&mut slot.major),
        ABS_MT_WIDTH_MAJOR => Some(&mut slot.width),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AX: Axis = Axis { min: 0, max: 1000 };
    const T: Duration = Duration::from_millis(5);

    fn run(mt: &mut Mt, evs: &[(u16, u16, i32)]) -> Vec<Fed> {
        evs.iter().map(|&(k, c, v)| mt.feed(k, c, v, T)).filter(|f| *f != Fed::Nothing).collect()
    }

    fn frame(f: &Fed) -> Vec<(u64, Phase)> {
        match f {
            Fed::Frame(cs) => cs.iter().map(|c| (c.id, c.phase)).collect(),
            other => panic!("not a frame: {other:?}"),
        }
    }

    const SYN: (u16, u16, i32) = (EV_SYN, SYN_REPORT, 0);

    fn slot(s: i32) -> (u16, u16, i32) {
        (EV_ABS, ABS_MT_SLOT, s)
    }
    fn tid(t: i32) -> (u16, u16, i32) {
        (EV_ABS, ABS_MT_TRACKING_ID, t)
    }
    fn x(v: i32) -> (u16, u16, i32) {
        (EV_ABS, ABS_MT_POSITION_X, v)
    }
    fn y(v: i32) -> (u16, u16, i32) {
        (EV_ABS, ABS_MT_POSITION_Y, v)
    }

    #[test]
    fn four_fingers_down_move_and_lift() {
        let mut mt = Mt::new(10, AX, AX);
        let mut evs = Vec::new();
        for i in 0..4 {
            evs.extend([slot(i), tid(100 + i), x(100 * i), y(500)]);
        }
        evs.push(SYN);
        let out = run(&mut mt, &evs);
        assert_eq!(out.len(), 1);
        assert_eq!(frame(&out[0]), vec![(1, Phase::Down), (2, Phase::Down), (3, Phase::Down), (4, Phase::Down)]);
        if let Fed::Frame(cs) = &out[0] {
            assert_eq!(cs[3].pos, [0.3, 0.5]);
            assert_eq!(cs[0].time, T);
        }
        let out = run(&mut mt, &[slot(2), x(310), SYN, tid(-1), slot(0), tid(-1), SYN]);
        assert_eq!(frame(&out[0]), vec![(3, Phase::Move)]);
        assert_eq!(frame(&out[1]), vec![(1, Phase::Up), (3, Phase::Up)]);
    }

    #[test]
    fn a_new_touch_keeps_the_last_coordinate_the_kernel_did_not_repeat() {
        let mut mt = Mt::new(2, AX, AX);
        run(&mut mt, &[tid(1), x(250), y(750), SYN, tid(-1), SYN]);
        let out = run(&mut mt, &[tid(2), x(400), SYN]);
        let Fed::Frame(cs) = &out[0] else { panic!() };
        assert_eq!(cs[0].pos, [0.4, 0.75]);
    }

    #[test]
    fn a_tracking_id_replaced_in_one_frame_is_an_up_then_a_down() {
        let mut mt = Mt::new(2, AX, AX);
        run(&mut mt, &[tid(5), x(1), y(1), SYN]);
        let out = run(&mut mt, &[tid(6), SYN]);
        assert_eq!(frame(&out[0]), vec![(1, Phase::Up), (2, Phase::Down)]);
    }

    #[test]
    fn slots_beyond_the_table_are_ignored() {
        let mut mt = Mt::new(2, AX, AX);
        let out = run(&mut mt, &[slot(7), tid(9), x(5), SYN, slot(-1), tid(3), SYN]);
        assert!(out.is_empty());
    }

    #[test]
    fn dropped_events_are_skipped_until_the_report_then_resynced() {
        let mut mt = Mt::new(4, AX, AX);
        run(&mut mt, &[slot(0), tid(10), x(1), y(1), slot(1), tid(11), SYN]);
        let out = run(&mut mt, &[(EV_SYN, SYN_DROPPED, 0), slot(0), tid(-1), x(999), SYN]);
        assert_eq!(out, vec![Fed::Resync]);
        let cs = mt.resync(&[-1, 11, 12, -1], &[0, 0, 600, 0], &[0, 0, 0, 0], 2, T, true);
        let got: Vec<_> = cs.iter().map(|c| (c.id, c.phase)).collect();
        assert_eq!(got, vec![(1, Phase::Up), (2, Phase::Move), (3, Phase::Down)]);
        assert_eq!(cs[2].pos, [0.6, 0.0]);
        let out = run(&mut mt, &[tid(-1), SYN]);
        assert_eq!(frame(&out[0]), vec![(3, Phase::Up)]);
    }

    #[test]
    fn touches_down_at_start_are_adopted_silently_and_still_lift() {
        let mut mt = Mt::new(2, AX, AX);
        assert!(mt.resync(&[4, -1], &[10, 0], &[10, 0], 0, T, false).is_empty());
        let out = run(&mut mt, &[tid(-1), SYN]);
        assert_eq!(frame(&out[0]), vec![(1, Phase::Up)]);
    }

    fn sized() -> Size {
        Size {
            pressure: Some(Axis { min: 0, max: 255 }),
            major: Some(Axis { min: 0, max: 100 }),
            width: Some(Axis { min: 0, max: 50 }),
        }
    }

    fn sizes(f: &Fed) -> Vec<(Option<f64>, Option<f64>)> {
        match f {
            Fed::Frame(cs) => cs.iter().map(|c| (c.force, c.area)).collect(),
            other => panic!("not a frame: {other:?}"),
        }
    }

    #[test]
    fn the_size_codes_match_the_kernel_and_a_real_touchscreens_bitmap() {
        assert_eq!((ABS_MT_TOUCH_MAJOR, ABS_MT_WIDTH_MAJOR, ABS_MT_PRESSURE), (0x30, 0x32, 0x3a));
        let abs = u64::from_str_radix("673800001000003", 16).unwrap();
        for code in [ABS_MT_SLOT, ABS_MT_TOUCH_MAJOR, ABS_MT_PRESSURE, ABS_MT_TRACKING_ID] {
            assert!(abs & (1 << code) != 0, "{code:#x}");
        }
        assert!(abs & (1 << ABS_MT_WIDTH_MAJOR) == 0);
    }

    #[test]
    fn pressure_and_size_ride_on_each_contact() {
        let mut mt = Mt::new(2, AX, AX).with_size(sized());
        let out = run(&mut mt, &[tid(1), x(1), (EV_ABS, ABS_MT_PRESSURE, 51), (EV_ABS, ABS_MT_TOUCH_MAJOR, 30), SYN]);
        assert_eq!(sizes(&out[0]), vec![(Some(0.2), Some(0.3))]);
        let out = run(&mut mt, &[(EV_ABS, ABS_MT_PRESSURE, 255), SYN]);
        assert_eq!(frame(&out[0]), vec![(1, Phase::Move)], "pressing harder is a move");
        assert_eq!(sizes(&out[0]), vec![(Some(1.0), Some(0.3))]);
        let out = run(&mut mt, &[(EV_ABS, ABS_MT_PRESSURE, 999), SYN]);
        assert_eq!(sizes(&out[0])[0].0, Some(1.0), "clamped");
    }

    #[test]
    fn width_stands_in_for_a_missing_touch_major_and_none_without_axes() {
        let size = Size { major: None, ..sized() };
        let mut mt = Mt::new(1, AX, AX).with_size(size);
        let out = run(&mut mt, &[tid(1), (EV_ABS, ABS_MT_WIDTH_MAJOR, 25), SYN]);
        assert_eq!(sizes(&out[0]), vec![(None, Some(0.5))], "pressure not reported yet is unknown, not 0");
        assert_eq!(size.codes().collect::<Vec<_>>(), vec![ABS_MT_PRESSURE, ABS_MT_WIDTH_MAJOR]);
        let mut plain = Mt::new(1, AX, AX);
        let out = run(&mut plain, &[tid(1), (EV_ABS, ABS_MT_PRESSURE, 9), SYN]);
        assert_eq!(sizes(&out[0]), vec![(None, None)]);
    }

    fn press(v: i32) -> (u16, u16, i32) {
        (EV_ABS, ABS_MT_PRESSURE, v)
    }

    fn raws(f: &Fed) -> Vec<Raw> {
        match f {
            Fed::Frame(cs) => cs.iter().map(|c| c.raw).collect(),
            other => panic!("not a frame: {other:?}"),
        }
    }

    #[test]
    fn a_new_contact_never_inherits_the_last_ones_sizes() {
        let mut mt = Mt::new(1, AX, AX).with_size(sized());
        run(&mut mt, &[tid(1), x(1), press(60), SYN, press(0), tid(-1), SYN]);
        let out = run(&mut mt, &[tid(2), x(2), SYN, press(10), SYN]);
        assert_eq!(frame(&out[0]), vec![(2, Phase::Down)]);
        assert_eq!(sizes(&out[0]), vec![(None, None)], "the lift's 0 is stale");
        assert_eq!(raws(&out[0])[0], Raw::default());
        assert_eq!(sizes(&out[1])[0].0, Some(10.0 / 255.0), "then it arrives");
        assert_eq!(raws(&out[1])[0].pressure, Some(10));
    }

    #[test]
    fn sizes_in_the_down_frame_are_used_whatever_their_order() {
        let mut mt = Mt::new(1, AX, AX).with_size(sized());
        run(&mut mt, &[tid(1), press(60), SYN, press(0), tid(-1), SYN]);
        let after = run(&mut mt, &[tid(2), press(10), (EV_ABS, ABS_MT_TOUCH_MAJOR, 3), SYN]);
        assert_eq!(sizes(&after[0]), vec![(Some(10.0 / 255.0), Some(0.03))]);
        run(&mut mt, &[press(0), tid(-1), SYN]);
        let before = run(&mut mt, &[press(12), tid(3), SYN]);
        assert_eq!(frame(&before[0]), vec![(3, Phase::Down)]);
        assert_eq!(raws(&before[0])[0].pressure, Some(12));
        assert_eq!(raws(&before[0])[0].major, None, "major was not reported");
    }

    #[test]
    fn a_resync_takes_the_sizes_read_from_the_device() {
        let mut mt = Mt::new(2, AX, AX).with_size(sized());
        mt.set_slot_sizes(ABS_MT_TOUCH_MAJOR, &[10, 80]);
        mt.set_slot_sizes(ABS_MT_PRESSURE, &[0, 102]);
        mt.set_slot_sizes(ABS_MT_POSITION_X, &[500, 500]);
        let cs = mt.resync(&[-1, 3], &[0, 0], &[0, 0], 1, T, true);
        assert_eq!(cs.len(), 1);
        assert_eq!((cs[0].force, cs[0].area), (Some(0.4), Some(0.8)));
        assert_eq!(cs[0].pos, [0.0, 0.0], "a position code is not a size");
    }
}
