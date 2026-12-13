//! The touchscreen read directly, fed synthetic contacts: keys, controls and encoders play as
//! they do from the window, several fingers hold at once, and calibrations are kept.

mod common;
use common::*;
use egui::{Event, Modifiers, Pos2, Rect, TouchDeviceId, TouchId, TouchPhase, pos2, vec2};
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Model, Source, View};
use reel_app::touch::fit::Affine;
use reel_app::touch::mt::{Contact, Phase};
use reel_app::touch::saved::{self, Geometry};
use reel_app::touch::{DeviceInfo, Msg, Touch, Viewport};
use reel_app::ui::{DIRECT_TOUCH, DRAG_STEP, DirectTouch, Layout, PanelInput, render};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

const SIZE: [f32; 2] = [800.0, 480.0];
const NAME: &str = "test touchscreen";

/// The touchscreen covers the window exactly: device 0..1 is window 0..800 by 0..480.
fn truth() -> Affine {
    Affine { row_x: [800.0, 0.0, 0.0], row_y: [0.0, 480.0, 0.0] }
}

fn geometry() -> Geometry {
    Geometry::new(NAME, vec2(SIZE[0], SIZE[1]), 1.0, false)
}

fn opened() -> Msg {
    Msg::Opened(DeviceInfo { name: NAME.into(), path: "event5".into(), slots: 10, aspect: 1.6 })
}

struct Rig {
    tmp: TempDir,
    host: FakeHost,
    m: Model,
    input: PanelInput,
    direct: DirectTouch,
    tx: Sender<Msg>,
    l: Layout,
    ctx: egui::Context,
    t0: Instant,
    ms: u64,
    focused: bool,
}

impl Rig {
    /// A panel whose touchscreen has `saved` kept for this window, if given.
    fn new(saved: Option<Affine>) -> Rig {
        let tmp = TempDir::new("direct");
        let host = FakeHost::with(lists());
        let mut m = open(&tmp, &host).model;
        if let Some(map) = saved {
            saved::put(&mut m.settings, &geometry(), &map, 0.0);
        }
        Rig::over(tmp, host, m)
    }

    fn over(tmp: TempDir, host: FakeHost, m: Model) -> Rig {
        let (tx, rx) = channel();
        let mut r = Rig {
            tmp,
            host,
            m,
            input: PanelInput::default(),
            direct: DirectTouch::with(Touch::with_source(rx)),
            tx,
            l: Layout::new(Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]))),
            ctx: egui::Context::default(),
            t0: Instant::now(),
            ms: 0,
            focused: true,
        };
        r.step(vec![opened()], vec![]);
        r.step(vec![], vec![]);
        r
    }

    fn now(&self) -> Instant {
        self.t0 + Duration::from_millis(self.ms)
    }

    fn step(&mut self, msgs: Vec<Msg>, events: Vec<Event>) -> Vec<Action> {
        self.ms += 16;
        for msg in msgs {
            self.tx.send(msg).unwrap();
        }
        let view = View::of(&self.m);
        let vp = Viewport { size: vec2(SIZE[0], SIZE[1]), ppp: 1.0, focused: self.focused, origin: None };
        let now = self.now();
        let ins = (&mut self.input, &self.l, &view);
        let mut actions = self.direct.frame(&self.ctx, (vp, false), now, &events, ins, &mut self.m);
        actions.extend(self.input.handle(&events, Modifiers::NONE, self.ms as f64 / 1000.0, &self.l, &view));
        for a in &actions {
            self.m.act(a.clone());
        }
        actions
    }

    fn dev(&self, fingers: &[(u64, Phase, Pos2)]) -> Msg {
        let contacts = fingers
            .iter()
            .map(|&(id, phase, p)| Contact {
                id,
                phase,
                pos: [f64::from(p.x) / 800.0, f64::from(p.y) / 480.0],
                time: Duration::ZERO,
                force: None,
                area: None,
                raw: Default::default(),
            })
            .collect();
        Msg::Frame { contacts, seen: self.now() + Duration::from_millis(4) }
    }

    fn fingers(&mut self, fingers: &[(u64, Phase, Pos2)]) -> Vec<Action> {
        let msg = self.dev(fingers);
        self.step(vec![msg], vec![])
    }

    fn key(&self, k: i32) -> Pos2 {
        self.l.keys().into_iter().find(|(n, _, _)| *n == k).unwrap().1.center()
    }

    fn control(&self, c: Control) -> Pos2 {
        self.l.controls().into_iter().find(|(k, _)| *k == c).unwrap().1.center()
    }
}

fn win(id: u64, phase: TouchPhase, pos: Pos2) -> Event {
    Event::Touch { device_id: TouchDeviceId(1), id: TouchId(id), phase, pos, force: None }
}

fn direct(id: u64) -> Source {
    Source::Touch(DIRECT_TOUCH | id)
}

fn count(a: &[Action], f: impl Fn(&Action) -> bool) -> usize {
    a.iter().filter(|a| f(a)).count()
}

#[test]
fn three_fingers_hold_three_keys_while_the_window_cancels_them() {
    let mut r = Rig::new(Some(truth()));
    assert!(r.direct.touch.owns());
    let keys = [r.key(0), r.key(4), r.key(7)];
    let down = r.dev(&[(1, Phase::Down, keys[0]), (2, Phase::Down, keys[1]), (3, Phase::Down, keys[2])]);
    let mut events: Vec<Event> = (0..3).map(|i| win(i + 1, TouchPhase::Start, keys[i as usize])).collect();
    events.extend((0..3).map(|i| win(i + 1, TouchPhase::Cancel, keys[i as usize])));
    let a = r.step(vec![down], events);
    let downs: Vec<_> = a
        .iter()
        .filter_map(|a| match a {
            Action::KeyDown { key, source, .. } => Some((*key, *source)),
            _ => None,
        })
        .collect();
    assert_eq!(downs, vec![(0, direct(1)), (4, direct(2)), (7, direct(3))]);
    assert_eq!(count(&a, |a| matches!(a, Action::KeyUp { .. })), 0, "the cancels cut nothing");
    assert_eq!(r.m.held_notes().len(), 3);
    let up = [(1, Phase::Up, keys[0]), (2, Phase::Up, keys[1]), (3, Phase::Up, keys[2])];
    let a = r.fingers(&up);
    assert_eq!(count(&a, |a| matches!(a, Action::KeyUp { .. })), 3);
    assert!(r.m.held_notes().is_empty());
}

#[test]
fn four_fingers_and_a_lift_in_the_middle() {
    let mut r = Rig::new(Some(truth()));
    let k: Vec<Pos2> = [0, 2, 4, 5].iter().map(|n| r.key(*n)).collect();
    let fingers: Vec<_> = (0..4).map(|i| (i as u64 + 1, Phase::Down, k[i])).collect();
    r.fingers(&fingers);
    assert_eq!(r.m.held_notes().len(), 4);
    r.fingers(&[(2, Phase::Up, k[1])]);
    assert_eq!(r.m.held_notes().len(), 3);
    r.fingers(&[(5, Phase::Down, k[1])]);
    assert_eq!(r.m.held_notes().len(), 4);
}

#[test]
fn a_finger_slides_to_the_next_key() {
    let mut r = Rig::new(Some(truth()));
    let (a, b) = (r.key(0), r.key(2));
    r.fingers(&[(1, Phase::Down, a)]);
    let first = r.m.held_notes();
    let moved = r.fingers(&[(1, Phase::Move, b)]);
    assert!(
        moved.iter().any(|x| matches!(x, Action::KeySlide { key: 2, source, .. } if *source == direct(1))),
        "{moved:?}"
    );
    assert_eq!(r.m.held_notes(), vec![first[0] + 2]);
    let up = r.fingers(&[(1, Phase::Up, b)]);
    assert_eq!(up, vec![Action::KeyUp { source: direct(1) }]);
    assert!(r.m.held_notes().is_empty());
}

#[test]
fn a_control_is_pressed_and_released() {
    let mut r = Rig::new(Some(truth()));
    let p = r.control(Control::OctaveUp);
    assert_eq!(r.fingers(&[(1, Phase::Down, p)]), vec![Action::Press(Control::OctaveUp)]);
    assert_eq!(r.fingers(&[(1, Phase::Up, p)]), vec![Action::Release(Control::OctaveUp)]);
}

#[test]
fn an_encoder_drag_turns_and_a_still_tap_pushes() {
    let mut r = Rig::new(Some(truth()));
    let c = r.l.encoders[1].center();
    r.fingers(&[(1, Phase::Down, c)]);
    let a = r.fingers(&[(1, Phase::Move, c - vec2(0.0, 3.0 * DRAG_STEP + 1.0))]);
    assert_eq!(a, vec![Action::Turn { encoder: 1, steps: 3 }]);
    assert!(r.fingers(&[(1, Phase::Up, c)]).is_empty(), "a turn is not a push");
    r.fingers(&[(2, Phase::Down, c)]);
    let a = r.fingers(&[(2, Phase::Up, c)]);
    assert_eq!(a, vec![Action::Press(Control::Encoder(1)), Action::Release(Control::Encoder(1))]);
}

#[test]
fn losing_focus_lets_go_without_finishing_a_gesture() {
    let mut r = Rig::new(Some(truth()));
    let (k, e) = (r.key(3), r.l.encoders[0].center());
    r.fingers(&[(1, Phase::Down, k), (2, Phase::Down, e)]);
    assert_eq!(r.m.held_notes().len(), 1);
    r.focused = false;
    let a = r.step(vec![], vec![]);
    assert_eq!(a, vec![Action::KeyUp { source: direct(1) }], "no encoder push");
    assert!(r.m.held_notes().is_empty());
    assert!(r.fingers(&[(1, Phase::Up, k), (2, Phase::Up, e)]).is_empty());
}

#[test]
fn window_touches_only_count_while_the_device_plays() {
    let mut r = Rig::new(Some(truth()));
    let k = r.key(5);
    let pressed = |pressed| Event::PointerButton {
        pos: k,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let a = r.step(vec![], vec![win(9, TouchPhase::Start, k), pressed(true)]);
    assert!(a.is_empty(), "{a:?}");
    assert_eq!(r.input.window_touches(), 1);
    let a = r.step(vec![], vec![win(9, TouchPhase::End, k), pressed(false)]);
    assert!(a.is_empty(), "{a:?}");
    assert_eq!(r.input.window_touches(), 0);
}

#[test]
fn a_lost_touchscreen_lets_go_and_the_window_plays_again() {
    let mut r = Rig::new(Some(truth()));
    let k = r.key(2);
    r.fingers(&[(1, Phase::Down, k)]);
    let a = r.step(vec![Msg::Lost("unplugged".into())], vec![]);
    assert_eq!(a, vec![Action::KeyUp { source: direct(1) }]);
    r.step(vec![], vec![]);
    assert!(!r.direct.touch.owns());
    assert_eq!(r.direct.badge().as_deref(), Some("touch: direct lost"));
    let a = r.step(vec![], vec![win(4, TouchPhase::Start, k)]);
    assert!(matches!(a[..], [Action::KeyDown { key: 2, source: Source::Touch(4), .. }]), "{a:?}");
}

/// Window points spread over the panel, two on keys and two on the display.
fn spread(r: &Rig) -> [Pos2; 4] {
    let d = r.l.display;
    let last = r.l.keys().last().unwrap().1.center();
    [r.key(0), last, d.left_top() + vec2(30.0, 30.0), pos2(d.right() - 30.0, d.center().y)]
}

#[test]
fn spread_taps_calibrate_and_the_fit_is_kept_across_a_restart() {
    let mut r = Rig::new(None);
    assert!(!r.direct.touch.owns());
    for (i, p) in spread(&r).into_iter().enumerate() {
        let id = 10 + i as u64;
        let down = r.dev(&[(id, Phase::Down, p)]);
        r.step(vec![down], vec![win(id, TouchPhase::Start, p)]);
        let up = r.dev(&[(id, Phase::Up, p)]);
        r.step(vec![up], vec![win(id, TouchPhase::End, p)]);
    }
    r.step(vec![], vec![]);
    assert!(r.direct.touch.owns(), "{:?}", r.direct.badge());
    assert!(r.m.held_notes().is_empty());
    let file = std::fs::read_to_string(r.tmp.dirs().settings_file()).unwrap();
    let line = file.lines().find(|l| l.starts_with("touch.fit.1 = ")).expect("fit saved");
    assert!(line.starts_with("touch.fit.1 = 800 480 100 0 - - "), "{line}");
    let back = reel_app::settings::Settings::parse(&file).unwrap();
    let (map, _) = saved::find(&back, &geometry()).expect("the file's fit reads back");
    let t = truth();
    for (got, want) in map.row_x.iter().chain(&map.row_y).zip(t.row_x.iter().chain(&t.row_y)) {
        assert!((got - want).abs() < 1e-6, "{map:?}");
    }
    assert!(line.ends_with(&format!(" | {NAME}")), "{line}");
    assert!(!file.contains("/dev/"));

    reel_app::panel::mixdown::quit(&mut r.m);
    let host = r.host.clone();
    let m = open(&r.tmp, &host).model;
    let tmp = std::mem::replace(&mut r.tmp, TempDir::new("direct-spare"));
    let mut again = Rig::over(tmp, host, m);
    assert!(again.direct.touch.owns(), "starts calibrated");
    assert_eq!(again.direct.badge().as_deref(), Some("touch: direct (saved)"));
    let k = again.key(7);
    again.fingers(&[(1, Phase::Down, k)]);
    assert_eq!(again.m.held_notes().len(), 1);
}

#[test]
fn a_saved_fit_that_no_longer_matches_is_dropped_and_forgotten() {
    let wrong = Affine { row_x: [800.0, 0.0, 2000.0], row_y: [0.0, 480.0, 0.0] };
    let mut r = Rig::new(Some(wrong));
    assert!(r.direct.touch.owns());
    for (i, k) in [1, 6, 11].into_iter().enumerate() {
        let p = r.key(k);
        let id = 20 + i as u64;
        let down = r.dev(&[(id, Phase::Down, p)]);
        r.step(vec![down], vec![win(id, TouchPhase::Start, p)]);
        let up = r.dev(&[(id, Phase::Up, p)]);
        r.step(vec![up], vec![win(id, TouchPhase::End, p)]);
    }
    assert!(r.direct.touch.calib.fitted().is_none());
    assert!(r.direct.badge().unwrap().starts_with("touch: recalibrating"), "{:?}", r.direct.badge());
    assert!(saved::find(&r.m.settings, &geometry()).is_none());
    let file = std::fs::read_to_string(r.tmp.dirs().settings_file()).unwrap();
    assert!(!file.contains("touch.fit."), "{file}");
    assert!(r.m.held_notes().is_empty(), "nothing played from outside the window");
}

#[test]
fn the_panel_reads_the_touchscreen_it_is_given() {
    let tmp = TempDir::new("direct-panel");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    saved::put(&mut p.model.settings, &geometry(), &truth(), 0.0);
    let (tx, rx) = channel();
    p.direct = Some(DirectTouch::with(Touch::with_source(rx)));
    tx.send(opened()).unwrap();
    let l = Layout::new(Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1])));
    let keys: Vec<Pos2> =
        [0, 4, 7].iter().map(|k| l.keys().into_iter().find(|(n, _, _)| n == k).unwrap().1.center()).collect();
    let mut frame = 0;
    render::render(SIZE, 1.0, &[vec![], vec![]], |ui| {
        if frame == 1 {
            let contacts = keys
                .iter()
                .enumerate()
                .map(|(i, k)| Contact {
                    id: i as u64 + 1,
                    phase: Phase::Down,
                    pos: [f64::from(k.x) / 800.0, f64::from(k.y) / 480.0],
                    time: Duration::ZERO,
                    force: None,
                    area: None,
                    raw: Default::default(),
                })
                .collect();
            tx.send(Msg::Frame { contacts, seen: Instant::now() }).unwrap();
        }
        frame += 1;
        p.show(ui);
    });
    assert_eq!(p.model.held_notes().len(), 3);
    assert!(p.texts.iter().any(|t| t.text == "touch: direct (saved)"), "the badge is drawn");
    assert_fits(&p.texts, "badge");
}

#[test]
fn a_plain_panel_has_no_direct_path() {
    let tmp = TempDir::new("direct-none");
    let host = FakeHost::with(lists());
    let p = open(&tmp, &host);
    assert!(p.direct.is_none());
}
