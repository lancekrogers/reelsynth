use std::collections::BTreeSet;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use egui::{TouchDeviceId, TouchId, vec2};

use super::*;

/// The panel is turned a quarter and overhangs the 800x800 window, as a portrait panel used
/// in landscape with the window not filling the screen: u = 1000 y - 100, v = 900 - 1000 x.
fn at(u: f64, v: f64) -> Point {
    [(900.0 - v) / 1000.0, (u + 100.0) / 1000.0]
}

/// Window points spread over the panel, four to calibrate and a fifth.
const SPOTS: [(f64, f64); 5] = [(100.0, 700.0), (700.0, 700.0), (500.0, 100.0), (100.0, 300.0), (300.0, 500.0)];

/// A hand as (id, what, where).
type Seen = (u64, &'static str, Option<(i32, i32)>);

struct Rig {
    tx: Sender<Msg>,
    touch: Touch,
    ctx: egui::Context,
    t0: Instant,
    ms: u64,
    view: Viewport,
    window: BTreeSet<u64>,
    hands: Vec<Hand>,
}

impl Rig {
    fn new() -> Rig {
        let (tx, rx) = channel();
        let mut r = Rig {
            tx,
            touch: Touch::with_source(rx),
            ctx: egui::Context::default(),
            t0: Instant::now(),
            ms: 0,
            view: Viewport { size: vec2(800.0, 800.0), ppp: 1.5, focused: true, origin: None },
            window: BTreeSet::new(),
            hands: Vec::new(),
        };
        r.step(
            vec![Msg::Opened(DeviceInfo { name: "test panel".into(), path: "event0".into(), slots: 10, aspect: 0.62 })],
            vec![],
        );
        r
    }

    fn now(&self) -> Instant {
        self.t0 + Duration::from_millis(self.ms)
    }

    fn step(&mut self, msgs: Vec<Msg>, events: Vec<Event>) {
        self.ms += 16;
        for m in msgs {
            self.tx.send(m).unwrap();
        }
        let hands = self.touch.poll(&self.ctx, self.view, self.now(), &events, self.window.len());
        self.hands.extend(hands);
        for e in &events {
            if let Event::Touch { id, phase, .. } = e {
                match phase {
                    TouchPhase::Start | TouchPhase::Move => self.window.insert(id.0),
                    _ => self.window.remove(&id.0),
                };
            }
        }
    }

    fn dev(&self, fingers: &[(u64, Phase, (f64, f64))]) -> Msg {
        Msg::Frame {
            contacts: fingers
                .iter()
                .map(|&(id, phase, (u, v))| Contact {
                    id,
                    phase,
                    pos: at(u, v),
                    time: Duration::ZERO,
                    force: None,
                    area: None,
                    raw: Default::default(),
                })
                .collect(),
            seen: self.now() + Duration::from_millis(4),
        }
    }

    /// One finger down on both paths, then up on both.
    fn tap(&mut self, id: u64, spot: (f64, f64)) {
        let down = self.dev(&[(id, Phase::Down, spot)]);
        self.step(vec![down], vec![win(id, TouchPhase::Start, spot)]);
        let up = self.dev(&[(id, Phase::Up, spot)]);
        self.step(vec![up], vec![win(id, TouchPhase::End, spot)]);
    }

    fn calibrate(&mut self) {
        for (i, s) in SPOTS[..4].iter().enumerate() {
            self.tap(100 + i as u64, *s);
        }
        assert!(self.touch.calib.fitted().is_some());
        self.step(vec![], vec![]);
        assert!(self.touch.owns());
        self.hands.clear();
    }

    /// The hands since the last take, as (id, what, where).
    fn take(&mut self) -> Vec<Seen> {
        std::mem::take(&mut self.hands)
            .into_iter()
            .map(|h| match h {
                Hand::Down { id, pos, .. } => (id, "down", Some((pos.x.round() as i32, pos.y.round() as i32))),
                Hand::Move { id, pos, .. } => (id, "move", Some((pos.x.round() as i32, pos.y.round() as i32))),
                Hand::Up { id } => (id, "up", None),
                Hand::Abort { id } => (id, "abort", None),
            })
            .collect()
    }
}

fn win(id: u64, phase: TouchPhase, (u, v): (f64, f64)) -> Event {
    Event::Touch { device_id: TouchDeviceId(1), id: TouchId(id), phase, pos: pos2(u as f32, v as f32), force: None }
}

#[test]
fn before_calibration_the_device_hands_nothing_to_the_window() {
    let mut r = Rig::new();
    r.tap(1, SPOTS[0]);
    assert!(r.take().is_empty());
    assert!(!r.touch.owns());
    assert_eq!(r.touch.badge().unwrap(), "touch: calibrating 1/4, tap spread-out places");
    assert_eq!(r.touch.seen.len(), 1, "the up is logged");
}

#[test]
fn after_four_taps_the_device_plays_in_window_points() {
    let mut r = Rig::new();
    r.calibrate();
    assert_eq!(r.touch.badge().unwrap(), "touch: direct");
    r.tap(9, SPOTS[4]);
    assert_eq!(r.take(), vec![(9, "down", Some((300, 500))), (9, "up", None)]);
}

#[test]
fn three_fingers_stay_down_whatever_the_window_does_with_them() {
    let mut r = Rig::new();
    r.calibrate();
    let f = [SPOTS[0], SPOTS[1], SPOTS[2]];
    let down = r.dev(&[(1, Phase::Down, f[0]), (2, Phase::Down, f[1]), (3, Phase::Down, f[2])]);
    r.step(
        vec![down],
        vec![
            win(1, TouchPhase::Start, f[0]),
            win(2, TouchPhase::Start, f[1]),
            win(3, TouchPhase::Start, f[2]),
            win(1, TouchPhase::Cancel, f[0]),
            win(2, TouchPhase::Cancel, f[1]),
            win(3, TouchPhase::Cancel, f[2]),
        ],
    );
    let got = r.take();
    assert_eq!(got.iter().filter(|h| h.1 == "down").count(), 3);
    assert_eq!(r.touch.active(), 3);
    assert_eq!(r.touch.max_direct, 3);
    let slide = r.dev(&[(2, Phase::Move, (650.0, 690.0))]);
    r.step(vec![slide], vec![]);
    assert_eq!(r.take(), vec![(2, "move", Some((650, 690)))]);
    let up = r.dev(&[(1, Phase::Up, f[0]), (2, Phase::Up, f[1]), (3, Phase::Up, f[2])]);
    r.step(vec![up], vec![]);
    assert_eq!(r.take(), vec![(1, "up", None), (2, "up", None), (3, "up", None)]);
}

#[test]
fn an_unfocused_window_plays_nothing_and_losing_focus_lets_go() {
    let mut r = Rig::new();
    r.calibrate();
    let down = r.dev(&[(1, Phase::Down, SPOTS[0])]);
    r.step(vec![down], vec![]);
    assert_eq!(r.take().len(), 1);
    r.view.focused = false;
    r.step(vec![], vec![]);
    assert_eq!(r.take(), vec![(1, "abort", None)]);
    let down = r.dev(&[(2, Phase::Down, SPOTS[1])]);
    r.step(vec![down], vec![]);
    let up = r.dev(&[(1, Phase::Up, SPOTS[0]), (2, Phase::Up, SPOTS[1])]);
    r.step(vec![up], vec![]);
    assert!(r.take().is_empty());
    assert_eq!(r.touch.unfocused_ignored, 1);
}

#[test]
fn touches_outside_the_window_are_ignored() {
    let mut r = Rig::new();
    r.calibrate();
    let down = r.dev(&[(1, Phase::Down, (-50.0, 400.0)), (2, Phase::Down, (400.0, 850.0))]);
    r.step(vec![down], vec![]);
    assert!(r.take().is_empty());
    assert_eq!(r.touch.outside_ignored, 2);
}

#[test]
fn a_resize_hands_back_to_the_window_once_every_finger_is_up() {
    let mut r = Rig::new();
    r.calibrate();
    let down = r.dev(&[(1, Phase::Down, SPOTS[0])]);
    r.step(vec![down], vec![win(1, TouchPhase::Start, SPOTS[0])]);
    r.view.size = vec2(820.0, 800.0);
    r.step(vec![], vec![]);
    assert!(r.touch.owns(), "a finger is still down");
    let up = r.dev(&[(1, Phase::Up, SPOTS[0])]);
    r.step(vec![up], vec![win(1, TouchPhase::End, SPOTS[0])]);
    assert_eq!(r.take(), vec![(1, "down", Some((100, 700))), (1, "up", None)]);
    r.step(vec![], vec![]);
    assert!(!r.touch.owns());
    assert_eq!(r.touch.calib.dropped, Some("window resized"));
}

#[test]
fn losing_the_device_lets_go_and_falls_back() {
    let mut r = Rig::new();
    r.calibrate();
    let down = r.dev(&[(1, Phase::Down, SPOTS[0]), (2, Phase::Down, SPOTS[1])]);
    r.step(vec![down], vec![]);
    r.step(vec![Msg::Lost("device unplugged".into())], vec![]);
    let got = r.take();
    assert_eq!(&got[2..], &[(1, "abort", None), (2, "abort", None)]);
    r.step(vec![], vec![]);
    assert!(!r.touch.owns());
    assert!(r.touch.device().is_none());
    assert_eq!(r.touch.window_reason(), Some("direct touch lost: device unplugged"));
    assert_eq!(r.touch.badge().unwrap(), "touch: direct lost");
}

#[test]
fn a_chord_before_calibration_is_not_paired() {
    let mut r = Rig::new();
    let down = r.dev(&[(1, Phase::Down, SPOTS[0]), (2, Phase::Down, SPOTS[1])]);
    r.step(vec![down], vec![win(1, TouchPhase::Start, SPOTS[0]), win(2, TouchPhase::Start, SPOTS[1])]);
    assert!(r.take().is_empty());
    assert_eq!(r.touch.calib.pair_count(), 0);
}

#[test]
fn unavailable_says_why_and_only_a_direct_request_shows_it() {
    let (tx, rx) = channel();
    let mut t = Touch::with_source(rx);
    tx.send(Msg::Unavailable("permission denied on event9 - add your user to the input group".into())).unwrap();
    let view = Viewport { size: vec2(800.0, 600.0), ppp: 1.0, focused: true, origin: None };
    t.poll(&egui::Context::default(), view, Instant::now(), &[], 0);
    assert!(t.window_reason().unwrap().starts_with("permission denied"));
    assert_eq!(t.badge(), None, "auto falls back quietly");
    assert!(t.device().is_none() && !t.owns());
}

#[test]
fn window_mode_never_starts_a_reader() {
    let mut t = Touch::new(Options { mode: Mode::Window, ..Options::default() });
    let view = Viewport { size: vec2(800.0, 600.0), ppp: 1.0, focused: true, origin: None };
    t.poll(&egui::Context::default(), view, Instant::now(), &[], 0);
    assert_eq!(t.window_reason(), Some("--touch window"));
    assert!(t.rx.is_none());
}

#[cfg(not(target_os = "linux"))]
#[test]
fn elsewhere_than_linux_the_window_path_is_the_only_one() {
    let mut t = Touch::new(Options { mode: Mode::Direct, ..Options::default() });
    let view = Viewport { size: vec2(800.0, 600.0), ppp: 1.0, focused: true, origin: None };
    t.poll(&egui::Context::default(), view, Instant::now(), &[], 0);
    assert_eq!(t.window_reason(), Some("direct touch is only built for Linux"));
    assert_eq!(t.badge().as_deref(), Some("touch: window only"));
}

#[test]
fn modes_parse() {
    assert_eq!(Mode::parse("window"), Ok(Mode::Window));
    assert_eq!(Mode::parse("direct"), Ok(Mode::Direct));
    assert_eq!(Mode::parse("auto"), Ok(Mode::Auto));
    assert!(Mode::parse("sideways").unwrap_err().contains("window, direct or auto"));
}
