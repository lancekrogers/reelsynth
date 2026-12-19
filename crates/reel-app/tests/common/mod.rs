#![allow(dead_code)]

pub mod legible;

use egui::{Color32, Event, Shape};
use reel_app::dirs::Dirs;
use reel_app::host::{DeviceLists, FakeHost};
use reel_app::panel::{Action, Control, Model};
use reel_app::ui::{Layout, Panel, TextLog, render};
use reel_audio::DeviceEntry;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

pub const SIZES: [(&str, [f32; 2]); 3] =
    [("1280x800", [1280.0, 800.0]), ("800x480", [800.0, 480.0]), ("400x800", [400.0, 800.0])];

/// A folder under the system temp folder, removed when dropped.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(tag: &str) -> TempDir {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("reelsynth-app-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }

    pub fn dirs(&self) -> Dirs {
        Dirs::under(&self.0)
    }

    /// Every file under the folder, relative to it.
    pub fn files(&self) -> Vec<String> {
        fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, base, out);
                } else {
                    out.push(
                        p.strip_prefix(base).unwrap().display().to_string().replace(std::path::MAIN_SEPARATOR, "/"),
                    );
                }
            }
        }
        let mut v = Vec::new();
        walk(&self.0, &self.0, &mut v);
        v.sort();
        v
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn device(id: &str, label: &str, detail: &str, channels: u16) -> DeviceEntry {
    DeviceEntry { id: id.into(), label: label.into(), detail: detail.into(), channels }
}

pub fn lists() -> DeviceLists {
    DeviceLists {
        outputs: vec![
            device("fake:speakers", "Built-in speakers", "48000 Hz, 2 ch, buffer 64-4096", 2),
            device("fake:usb-out", "USB audio interface", "48000 Hz, 4 ch, buffer 32-2048", 4),
        ],
        inputs: vec![
            device("fake:mic", "Built-in microphone", "48000 Hz, 1 ch", 1),
            device("fake:usb-in", "USB audio interface", "48000 Hz, 4 ch", 4),
        ],
        midi: vec![device("fake-midi-1", "Keys 25", "", 0)],
        midi_outputs: vec![device("fake-midi-out-1", "Sound module", "", 0)],
        problems: Vec::new(),
    }
}

/// A fresh panel over fake devices with its files under `tmp`.
pub fn open(tmp: &TempDir, host: &FakeHost) -> Panel {
    let mut p = open_fresh(tmp, host);
    p.model.learn.offer = false;
    p
}

/// As the app opens on a first launch, with the lessons offered.
pub fn open_fresh(tmp: &TempDir, host: &FakeHost) -> Panel {
    let mut p = Panel::new(reel_app::session::open(Box::new(host.clone()), Some(tmp.dirs()), 0.0));
    p.clock = false;
    p
}

pub fn press(m: &mut Model, c: Control) {
    m.act(Action::Press(c));
    m.act(Action::Release(c));
}

/// Where test PNGs go, if `REELSYNTH_PNG_DIR` names a folder.
pub fn png_dir(sub: &str) -> Option<PathBuf> {
    let d = PathBuf::from(std::env::var("REELSYNTH_PNG_DIR").ok().filter(|s| !s.is_empty())?).join(sub);
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

/// Draws the panel at `size` with `events` as a second frame, writes `<name>.png` when a PNG
/// folder is set, and returns the text drawn and the layout.
pub fn shot(
    p: &mut Panel,
    size: [f32; 2],
    events: Vec<Event>,
    dir: Option<&Path>,
    name: &str,
) -> (Vec<TextLog>, Layout) {
    p.layout = None;
    let frames = if events.is_empty() { vec![] } else { vec![events] };
    let canvas = render::render(size, 1.0, &frames, |ui| p.show(ui));
    if let Some(d) = dir {
        canvas.write_png(&d.join(format!("{name}.png"))).unwrap();
    }
    let drawn = (p.texts.clone(), p.layout.clone().unwrap());
    assert_legible(p, size, name);
    drawn
}

/// Everything drawn at `size` is large enough to read and runs into nothing else.
pub fn assert_legible(p: &mut Panel, size: [f32; 2], what: &str) {
    let (scroll, layout) = (p.input.list_scroll, p.layout.clone());
    let faults = legible::faults(p, size);
    p.input.list_scroll = scroll;
    p.layout = layout;
    assert!(faults.is_empty(), "{what} at {size:?}:\n{}", faults.join("\n"));
}

/// Every piece of text fits its place and uses only characters the font has.
pub fn assert_fits(texts: &[TextLog], what: &str) {
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
    out.textures_delta.clear();
    for t in texts {
        assert!(t.width <= t.rect.width() + 0.5 && t.height <= t.rect.height() + 0.5, "{what}: {t:?} does not fit");
        let ok = ctx.fonts_mut(|f| f.has_glyphs(&egui::FontId::proportional(t.size), &t.text));
        assert!(ok, "{what}: the font lacks a character of {:?}", t.text);
    }
}

pub fn click(p: egui::Pos2) -> Vec<Event> {
    let button = |pressed| Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    vec![Event::PointerMoved(p), button(true), button(false)]
}

pub fn drag(p: egui::Pos2, dy: f32) -> Vec<Event> {
    let mut v = click(p);
    v.insert(2, Event::PointerMoved(p + egui::vec2(0.0, -dy / 2.0)));
    v.insert(3, Event::PointerMoved(p + egui::vec2(0.0, -dy)));
    v
}

pub fn key(k: egui::Key, mods: egui::Modifiers) -> Vec<Event> {
    let e = |pressed| Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: mods };
    vec![e(true), e(false)]
}

/// What a step presses, found on the layout the user sees.
pub enum Press {
    Control(Control),
    Encoder(usize, i32),
    Key(i32),
    Row(&'static str),
    Events(Vec<Event>),
}

/// A first-time user's walk: each step must be named by text on screen before it is pressed;
/// every step is drawn at three sizes.
pub struct Walk {
    pub p: Panel,
    pub host: FakeHost,
    pub tmp: TempDir,
    pub dir: Option<PathBuf>,
    pub n: usize,
    pub texts: Vec<TextLog>,
    pub layout: Layout,
    pub steps: Vec<String>,
}

pub const WALK_SIZE: [f32; 2] = [800.0, 480.0];

impl Walk {
    pub fn new(tag: &str, host: FakeHost) -> Walk {
        let tmp = TempDir::new(tag);
        let mut p = open(&tmp, &host);
        let dir = png_dir(tag);
        let (texts, layout) = shot(&mut p, WALK_SIZE, vec![], None, "");
        let mut w = Walk { p, host, tmp, dir, n: 0, texts, layout, steps: Vec::new() };
        w.pictures("start");
        w
    }

    pub fn coach(&self) -> String {
        reel_app::panel::coach_line(&self.p.model)
    }

    /// Whether `hint` is on screen now.
    pub fn shows(&self, hint: &str) -> bool {
        self.texts.iter().any(|t| t.text.contains(hint))
    }

    /// Takes the window to `size` with a list scrolled by hand to `scroll`, as a resize brings the
    /// highlighted row back.
    fn resize(&mut self, size: [f32; 2], scroll: f32) {
        if reel_app::panel::View::of(&self.p.model).list.is_some() {
            let _ = render::render(size, 1.0, &[], |ui| self.p.show(ui));
            self.p.input.list_scroll = scroll;
        }
    }

    fn pictures(&mut self, name: &str) {
        let scroll = self.p.input.list_scroll;
        for (size_name, size) in SIZES {
            self.resize(size, scroll);
            let (texts, _) =
                shot(&mut self.p, size, vec![], self.dir.as_deref(), &format!("{:02}-{name}-{size_name}", self.n));
            assert_fits(&texts, &format!("step {} {name} at {size_name}", self.n));
        }
        self.resize(WALK_SIZE, scroll);
        let (texts, layout) = shot(&mut self.p, WALK_SIZE, vec![], None, "");
        self.texts = texts;
        self.layout = layout;
        self.steps.push(format!("{:02}\t{name}\t{}\t{}", self.n, self.coach(), self.p.model.status));
    }

    /// Whether `c` is drawn on the panel as an icon: the hardware layout names its keys by icon
    /// and place, not text.
    pub fn on_panel(&self, c: Control) -> bool {
        self.layout.skin != reel_app::panel::Skin::Studio && self.layout.controls().iter().any(|(k, _)| *k == c)
    }

    /// Presses what `hint` (on screen now) says, then draws the result.
    pub fn step(&mut self, name: &str, hint: &str, press: Press) {
        let named = |c: &Control| c.label().contains(hint) || hint.starts_with(&format!("{} ", c.label()));
        let icon = matches!(&press, Press::Control(c) if self.on_panel(*c) && named(c));
        assert!(
            self.shows(hint) || icon,
            "step {name}: nothing on screen says {hint:?}; coach says {:?}",
            self.coach()
        );
        let l = &self.layout;
        let events = match press {
            Press::Control(Control::Menu) if self.p.model.overlay.is_some() => click(l.sheet_close.center()),
            Press::Control(c) => click(l.controls().into_iter().find(|(k, _)| *k == c).unwrap().1.center()),
            Press::Encoder(i, steps) => {
                drag(l.encoders[i].center(), steps as f32 * reel_app::ui::DRAG_STEP + steps.signum() as f32)
            }
            Press::Key(k) => click(l.keys().into_iter().find(|(n, _, _)| *n == k).unwrap().1.center()),
            Press::Row(label) => {
                let v = reel_app::panel::View::of(&self.p.model);
                let list = v.list.expect("a list is open");
                let i = list.rows.iter().position(|r| r.label.contains(label)).expect("row exists");
                let scroll = self.p.input.list_scroll;
                let r = reel_app::ui::row_on_screen(l, &list, scroll, i)
                    .unwrap_or_else(|| panic!("row {label:?} is not in view"));
                click(r.center())
            }
            Press::Events(e) => e,
        };
        self.p.layout = None;
        let _ = render::render(WALK_SIZE, 1.0, &[events], |ui| self.p.show(ui));
        self.n += 1;
        self.pictures(name);
    }

    /// Quits as the window does and starts again over `host` with the same folders.
    pub fn reopen(&mut self, name: &str, host: FakeHost) {
        reel_app::panel::mixdown::quit(&mut self.p.model);
        self.host = host;
        self.p = open(&self.tmp, &self.host);
        self.n += 1;
        self.pictures(name);
    }

    pub fn finish(&self) {
        if let Some(d) = &self.dir {
            std::fs::write(d.join("steps.tsv"), self.steps.join("\n") + "\n").unwrap();
        }
    }
}

/// The shapes the panel draws in one frame at `size`.
pub fn shapes_of(p: &mut Panel, size: [f32; 2]) -> Vec<egui::Shape> {
    render::shapes(size, |ui| p.show(ui))
}

/// Every piece of text among `shapes`, with where it was drawn.
pub fn texts_in(shapes: &[egui::Shape]) -> Vec<(String, egui::Rect)> {
    shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect())),
            _ => None,
        })
        .collect()
}

/// The encoders' colours on the hardware layout's screen: blue, ochre, gray, orange.
pub const HUES: [Color32; 4] = [
    Color32::from_rgb(86, 128, 255),
    Color32::from_rgb(226, 182, 96),
    Color32::from_rgb(208, 208, 210),
    Color32::from_rgb(255, 108, 52),
];

/// A panel whose sound has had its engine changed to `kind` in the chooser.
pub fn with_engine(tmp: &TempDir, host: &FakeHost, kind: reel_dsp::Kind) -> Panel {
    let mut p = open(tmp, host);
    p.model.act(Action::Press(Control::Shift));
    press(&mut p.model, Control::T(0));
    p.model.act(Action::Release(Control::Shift));
    let row = reel_dsp::Kind::ALL.iter().position(|k| *k == kind).unwrap() as i32;
    p.model.act(Action::Turn { encoder: 0, steps: row });
    press(&mut p.model, Control::T(0));
    assert_eq!(p.model.sound().engine, kind, "{}", p.model.status);
    p
}

/// Turns an encoder to its start, then up by `steps`.
pub fn set(p: &mut Panel, encoder: usize, steps: i32) {
    p.model.act(Action::Turn { encoder, steps: -200 });
    p.model.act(Action::Turn { encoder, steps });
}

/// The shapes inside the picture drawn in one encoder's colour, as text to compare.
pub fn drawn_in(p: &mut Panel, size: [f32; 2], hue: Color32) -> Vec<String> {
    let shapes = shapes_of(p, size);
    let picture = p.layout.as_ref().unwrap().picture().expand(2.0);
    let same = |c: Color32| c.r() == hue.r() && c.g() == hue.g() && c.b() == hue.b();
    shapes
        .into_iter()
        .filter(|s| picture.contains_rect(s.visual_bounding_rect()))
        .filter_map(|s| match s {
            Shape::Path(path) => {
                let egui::epaint::ColorMode::Solid(c) = path.stroke.color else { return None };
                same(c).then(|| format!("{:?}", path.points))
            }
            Shape::LineSegment { points, stroke } => same(stroke.color).then(|| format!("{points:?}")),
            Shape::Circle(c) => same(c.fill).then(|| format!("{:?} {}", c.center, c.radius)),
            Shape::Rect(r) => (same(r.fill) || same(r.stroke.color)).then(|| format!("{:?}", r.rect)),
            _ => None,
        })
        .collect()
}

/// A drum kit of eight hits recorded through the panel.
pub fn drum_kit(tmp: &TempDir, host: &FakeHost) -> Panel {
    let hit = |i: usize| {
        let (k, n) = (i / 6_000, (i % 6_000) as f32);
        let x = 0.8 * (-n / (400.0 + 150.0 * k as f32)).exp() * (n * (0.04 + 0.03 * k as f32)).sin();
        [x, -0.6 * x]
    };
    host.0.borrow_mut().input_script = (0..48_000).map(hit).collect();
    let mut p = open(tmp, host);
    let m = &mut p.model;
    m.settings.set("input.device", Some("fake:mic"));
    press(m, Control::Mode(reel_app::panel::Mode::Drum));
    press(m, Control::Sample);
    m.act(Action::KeyDown { key: 0, source: reel_app::panel::Source::Mouse, position: None });
    host.render(48_000);
    m.act(Action::KeyUp { source: reel_app::panel::Source::Mouse });
    assert!(m.status.starts_with("Recorded"), "{}", m.status);
    assert_eq!(m.sound().engine, reel_dsp::Kind::Drums);
    p
}
