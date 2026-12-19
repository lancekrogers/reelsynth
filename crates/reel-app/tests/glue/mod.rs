//! The window as eframe drives it: one egui context kept across frames, the panel's own clock,
//! modifiers carried by the raw input, presses and releases in separate frames, and the fake
//! output rendering a frame's worth of sound after every frame.

#![allow(dead_code)]

use crate::common::{TempDir, lists, open};
use eframe::App;
use egui::{Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, RawInput, Rect, TouchPhase, vec2};
use reel_app::app::ReelApp;
use reel_app::host::FakeHost;
use reel_app::panel::{Control, View};
use reel_app::ui::Layout;
use std::cell::Cell;
use std::rc::Rc;

pub const RATE: usize = 48_000;
pub const FRAME: f64 = 1.0 / 60.0;
const FRAME_SAMPLES: usize = RATE / 60;

pub struct Glue {
    pub ctx: egui::Context,
    frame: eframe::Frame,
    clock: Rc<Cell<f64>>,
    pub app: ReelApp,
    pub host: FakeHost,
    pub tmp: TempDir,
    pub t: f64,
    pub size: [f32; 2],
    pub mods: Modifiers,
    /// Every sample rendered, interleaved stereo.
    pub heard: Vec<f32>,
    pub ppp: f32,
    /// Pictures of every `every`th frame, written as numbered PNGs.
    pub film: Option<Film>,
    painter: reel_app::ui::render::Painter,
}

pub struct Film {
    pub dir: std::path::PathBuf,
    pub every: usize,
    pub frames: usize,
    pub written: usize,
}

impl Film {
    pub fn new(dir: &std::path::Path, every: usize) -> Film {
        std::fs::create_dir_all(dir).unwrap();
        Film { dir: dir.to_path_buf(), every, frames: 0, written: 0 }
    }
}

impl Glue {
    pub fn new(tag: &str) -> Glue {
        Glue::with(tag, FakeHost::with(lists()), [1280.0, 800.0])
    }

    /// The tape and mixdown workers on their own threads, racing the output as on a device.
    pub fn threaded(tag: &str) -> Glue {
        let host = FakeHost::with(lists());
        host.0.borrow_mut().threaded = true;
        Glue::with(tag, host, [1280.0, 800.0])
    }

    pub fn with(tag: &str, host: FakeHost, size: [f32; 2]) -> Glue {
        let tmp = TempDir::new(tag);
        let clock = Rc::new(Cell::new(1.0));
        let read = clock.clone();
        let app = ReelApp::with_clock(open(&tmp, &host).model, Box::new(move || read.get()));
        let frame = eframe::Frame::_new_kittest();
        let ctx = egui::Context::default();
        let mods = Modifiers::NONE;
        let mut g = Glue {
            ctx,
            frame,
            clock,
            app,
            host,
            tmp,
            t: 1.0,
            size,
            mods,
            heard: vec![],
            ppp: 2.0,
            film: None,
            painter: Default::default(),
        };
        g.idle(2);
        g
    }

    /// One frame: the window's events, then the output renders a frame of sound.
    pub fn frame(&mut self, events: Vec<Event>) {
        let mut raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(self.size[0], self.size[1]))),
            time: Some(self.t),
            events,
            ..RawInput::default()
        };
        raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(self.ppp);
        self.clock.set(self.t);
        let (app, frame) = (&mut self.app, &mut self.frame);
        app.logic(&self.ctx, frame);
        let mut out = self.ctx.run_ui(raw, |ui| app.ui(ui, frame));
        let size = self.film.as_mut().and_then(|f| {
            f.frames += 1;
            ((f.frames - 1) % f.every == 0).then_some(self.size)
        });
        if let Some(c) = self.painter.take(&self.ctx, &mut out, size)
            && let Some(f) = self.film.as_mut()
        {
            c.write_png(&f.dir.join(format!("f{:05}.png", f.written))).unwrap();
            f.written += 1;
        }
        self.sound_frame();
    }

    /// A pass while the window is minimised or covered: logic runs, nothing is drawn.
    pub fn hidden_frame(&mut self) {
        self.clock.set(self.t);
        self.app.logic(&self.ctx, &mut self.frame);
        self.sound_frame();
    }

    fn sound_frame(&mut self) {
        self.t += FRAME;
        let block = self.host.render(FRAME_SAMPLES);
        self.heard.extend(block);
        if self.host.0.borrow().threaded {
            std::thread::sleep(std::time::Duration::from_millis(4));
        } else {
            self.host.settle();
        }
    }

    pub fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.frame(vec![]);
        }
    }

    pub fn seconds(&mut self, s: f64) {
        self.idle((s / FRAME).ceil() as usize);
    }

    pub fn layout(&self) -> Layout {
        self.app.panel.layout.clone().expect("a frame has been drawn")
    }

    pub fn view(&self) -> View {
        View::of(&self.app.panel.model)
    }

    pub fn shows(&self, text: &str) -> bool {
        self.app.panel.texts.iter().any(|t| t.text.contains(text))
    }

    pub fn status(&self) -> String {
        self.app.panel.model.status.clone()
    }

    pub fn control(&self, c: Control) -> Pos2 {
        let l = self.layout();
        if c == Control::Menu && self.app.panel.model.overlay.is_some() && l.sheet_close.is_positive() {
            return l.sheet_close.center();
        }
        l.controls()
            .into_iter()
            .find(|(k, _)| *k == c)
            .unwrap_or_else(|| panic!("{c:?} is not on the panel"))
            .1
            .center()
    }

    pub fn encoder(&self, i: usize) -> Pos2 {
        self.layout().encoders[i].center()
    }

    pub fn key_at(&self, k: i32) -> Pos2 {
        self.layout().keys().into_iter().find(|x| x.0 == k).expect("key on the strip").1.center()
    }

    pub fn mouse_down(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![button(p, true, self.mods)]);
    }

    pub fn mouse_up(&mut self, p: Pos2) {
        self.frame(vec![button(p, false, self.mods)]);
    }

    /// A press and a release a few frames apart, as a hand clicks.
    pub fn click(&mut self, p: Pos2) {
        self.mouse_down(p);
        self.idle(3);
        self.mouse_up(p);
        self.idle(1);
    }

    pub fn press(&mut self, c: Control) {
        let at = self.control(c);
        self.click(at);
    }

    pub fn finger_down(&mut self, id: u64, p: Pos2) {
        self.frame(vec![finger(id, TouchPhase::Start, p)]);
    }

    pub fn finger_up(&mut self, id: u64, p: Pos2) {
        self.frame(vec![finger(id, TouchPhase::End, p)]);
    }

    /// A finger tap, as a touchscreen delivers it to the window.
    pub fn tap(&mut self, p: Pos2) {
        self.finger_down(1, p);
        self.idle(3);
        self.finger_up(1, p);
        self.idle(1);
    }

    pub fn tap_control(&mut self, c: Control) {
        let at = self.control(c);
        self.tap(at);
    }

    /// The panel drawn offscreen at `size`, written as `<name>.png` under `REELSYNTH_PNG_DIR/<dir>`
    /// when that is set; checks that every text fits. The next frame draws at the glue's size.
    pub fn picture(&mut self, size: [f32; 2], dir: &str, name: &str) -> (reel_app::ui::render::Canvas, Layout) {
        let p = &mut self.app.panel;
        p.layout = None;
        let canvas = reel_app::ui::render::render(size, 1.0, &[], |ui| p.show(ui));
        if let Some(d) = crate::common::png_dir(dir) {
            canvas.write_png(&d.join(format!("{name}.png"))).unwrap();
        }
        crate::common::assert_fits(&p.texts, name);
        let layout = p.layout.clone().unwrap();
        crate::common::assert_legible(p, size, name);
        p.layout = None;
        (canvas, layout)
    }

    /// Switches the panel's look as the settings page does.
    pub fn skin(&mut self, skin: reel_app::panel::Skin) {
        self.app.panel.model.settings.set("panel.skin", Some(skin.id()));
        self.idle(2);
    }

    /// Holds the mouse on `c` for `secs`, then lets go.
    pub fn long_press(&mut self, c: Control, secs: f64) {
        let at = self.control(c);
        self.mouse_down(at);
        self.seconds(secs);
        self.mouse_up(at);
        self.idle(1);
    }

    /// Presses at `p`, moves up by `dy` points over several frames, lets go.
    pub fn drag(&mut self, p: Pos2, dy: f32) {
        self.mouse_down(p);
        let n = 8;
        for i in 1..=n {
            self.frame(vec![Event::PointerMoved(p - vec2(0.0, dy * i as f32 / n as f32))]);
        }
        let end = p - vec2(0.0, dy);
        self.mouse_up(end);
        self.frame(vec![Event::PointerMoved(p)]);
    }

    pub fn turn_drag(&mut self, i: usize, steps: i32) {
        let d = steps as f32 * reel_app::ui::DRAG_STEP + steps.signum() as f32 * 2.0;
        self.drag(self.encoder(i), d);
    }

    /// A mouse wheel: `notches` lines, one event a frame, pointer over `p`.
    pub fn wheel(&mut self, p: Pos2, notches: i32) {
        self.frame(vec![Event::PointerMoved(p)]);
        for _ in 0..notches.abs() {
            let d = notches.signum() as f32;
            let e =
                wheel_event(MouseWheelUnit::Line, vec2(0.0, d), MouseWheelSource::Wheel, TouchPhase::Move, self.mods);
            self.frame(vec![e]);
        }
    }

    /// A mouse wheel with Shift held, as macOS delivers it: the movement arrives sideways.
    pub fn shift_wheel_mac(&mut self, p: Pos2, notches: i32) {
        self.frame(vec![Event::PointerMoved(p)]);
        for _ in 0..notches.abs() {
            let d = notches.signum() as f32;
            let e =
                wheel_event(MouseWheelUnit::Line, vec2(d, 0.0), MouseWheelSource::Wheel, TouchPhase::Move, self.mods);
            self.frame(vec![e]);
        }
    }

    /// Two fingers on a trackpad: small point deltas each frame, then momentum.
    pub fn trackpad(&mut self, p: Pos2, points: f32) {
        self.frame(vec![Event::PointerMoved(p)]);
        let src = MouseWheelSource::Trackpad;
        self.frame(vec![wheel_event(MouseWheelUnit::Point, vec2(0.0, 0.0), src, TouchPhase::Start, self.mods)]);
        let step = 3.0 * points.signum();
        let mut left = points.abs();
        while left > 0.0 {
            let d = step.abs().min(left) * points.signum();
            left -= d.abs();
            self.frame(vec![wheel_event(MouseWheelUnit::Point, vec2(0.0, d), src, TouchPhase::Move, self.mods)]);
        }
        self.frame(vec![wheel_event(MouseWheelUnit::Point, vec2(0.0, 0.0), src, TouchPhase::End, self.mods)]);
    }

    pub fn key_down(&mut self, k: Key) {
        let e = Event::Key { key: k, physical_key: Some(k), pressed: true, repeat: false, modifiers: self.mods };
        self.frame(vec![e]);
    }

    pub fn key_up(&mut self, k: Key) {
        let e = Event::Key { key: k, physical_key: Some(k), pressed: false, repeat: false, modifiers: self.mods };
        self.frame(vec![e]);
    }

    pub fn tap_key(&mut self, k: Key) {
        self.key_down(k);
        self.idle(2);
        self.key_up(k);
        self.idle(1);
    }

    /// Holds a modifier as the window reports it: on every frame's input, no key event.
    pub fn hold_mods(&mut self, m: Modifiers) {
        self.mods = m;
        self.frame(vec![Event::ModifiersChanged(m)]);
    }

    pub fn row(&mut self, label: &str) {
        let v = self.view();
        let list = v.list.as_ref().expect("a list is open");
        let i = list.rows.iter().position(|r| r.label.contains(label)).unwrap_or_else(|| {
            panic!("no row {label:?}: {:?}", list.rows.iter().map(|r| &r.label).collect::<Vec<_>>())
        });
        self.row_index(i);
    }

    /// Scrolls the open list with the trackpad until row `i` shows, then clicks it.
    pub fn row_index(&mut self, i: usize) {
        for _ in 0..30 {
            let v = self.view();
            let list = v.list.as_ref().expect("a list is open");
            let l = self.layout();
            if let Some(r) = reel_app::ui::row_on_screen(&l, list, self.app.panel.input.list_scroll, i) {
                self.click(r.center());
                return;
            }
            let shown = (0..list.rows.len())
                .find(|k| reel_app::ui::row_on_screen(&l, list, self.app.panel.input.list_scroll, *k).is_some());
            let dir = if shown.is_some_and(|k| k > i) { 120.0 } else { -120.0 };
            self.trackpad(l.sheet.center(), dir);
        }
        panic!("row {i} never came into view");
    }

    /// The last `secs` of sound, both channels summed.
    pub fn last(&self, secs: f64) -> Vec<f32> {
        let n = ((secs * RATE as f64) as usize * 2).min(self.heard.len());
        self.heard[self.heard.len() - n..].chunks(2).map(|f| (f[0] + f[1]) * 0.5).collect()
    }

    pub fn listen(&mut self, secs: f64) -> Vec<f32> {
        self.seconds(secs);
        self.last(secs)
    }
}

pub fn finger(id: u64, phase: TouchPhase, pos: Pos2) -> Event {
    Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(id), phase, pos, force: None }
}

pub fn button(p: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers }
}

pub fn wheel_event(
    unit: MouseWheelUnit,
    delta: egui::Vec2,
    source: MouseWheelSource,
    phase: TouchPhase,
    modifiers: Modifiers,
) -> Event {
    Event::MouseWheel { unit, delta, phase, source, modifiers }
}

pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// How bright a sound is: the share of its energy in the change from sample to sample.
pub fn brightness(x: &[f32]) -> f32 {
    let d: f32 = x.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
    let e: f32 = x.iter().map(|s| s * s).sum();
    d / e.max(1e-12)
}

/// The level of one frequency in `x`.
pub fn tone(x: &[f32], hz: f32) -> f32 {
    let w = std::f32::consts::TAU * hz / RATE as f32;
    let (mut re, mut im) = (0.0f32, 0.0f32);
    for (n, s) in x.iter().enumerate() {
        re += s * (w * n as f32).cos();
        im += s * (w * n as f32).sin();
    }
    (re * re + im * im).sqrt() / x.len().max(1) as f32
}

/// Whether two stretches of sound differ more than a hair in level or colour.
pub fn differs(a: &[f32], b: &[f32]) -> bool {
    let (ra, rb) = (rms(a), rms(b));
    let (ba, bb) = (brightness(a), brightness(b));
    (ra - rb).abs() > 0.02 * ra.max(rb) || (ba - bb).abs() > 0.02 * ba.max(bb)
}
