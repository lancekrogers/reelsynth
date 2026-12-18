//! The stacked, shaped, pulse, spectral and bit-pattern engines' screens: each encoder moves
//! its own part of the picture, at the three window sizes.

#![cfg(not(feature = "release"))]

mod common;
use common::*;
use egui::{Color32, Shape};
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, View};
use reel_app::ui::Panel;
use reel_dsp::Kind;

const SIZES: [[f32; 2]; 3] = [[1280.0, 800.0], [800.0, 480.0], [400.0, 800.0]];
const SIZE: [f32; 2] = [800.0, 480.0];
/// Each engine, its label, and what its blue, ochre, gray and orange encoders are called.
const ENGINES: [(Kind, &str, [&str; 4]); 5] = [
    (Kind::Stack, "Wave stack", ["waves", "wave envelope", "spread", "unison"]),
    (Kind::Shaper, "Wave shaper", ["shaper", "octave", "detune / ring", "bit crush"]),
    (Kind::PulsePair, "Pulse pair", ["filter", "amplitude", "second pulse", "modulation"]),
    (Kind::Spectral, "Spectral wave", ["wave", "filter", "phase", "chorus"]),
    (Kind::Bits, "Bit pattern", ["filter", "wave number", "wave modifier", "noise"]),
];
/// The encoders' colours on the hardware layout's screen: blue, ochre, gray, orange.
const HUES: [Color32; 4] = [
    Color32::from_rgb(86, 128, 255),
    Color32::from_rgb(226, 182, 96),
    Color32::from_rgb(208, 208, 210),
    Color32::from_rgb(255, 108, 52),
];

fn with_engine(tmp: &TempDir, host: &FakeHost, kind: Kind) -> Panel {
    let mut p = open(tmp, host);
    p.model.act(Action::Press(Control::Shift));
    press(&mut p.model, Control::T(0));
    p.model.act(Action::Release(Control::Shift));
    let row = Kind::ALL.iter().position(|k| *k == kind).unwrap() as i32;
    p.model.act(Action::Turn { encoder: 0, steps: row });
    press(&mut p.model, Control::T(0));
    assert_eq!(p.model.sound().engine, kind, "{}", p.model.status);
    p
}

fn set(p: &mut Panel, encoder: usize, steps: i32) {
    p.model.act(Action::Turn { encoder, steps: -200 });
    p.model.act(Action::Turn { encoder, steps });
}

/// The shapes inside the picture drawn in one encoder's colour, as text to compare.
fn drawn_in(p: &mut Panel, hue: Color32) -> Vec<String> {
    let shapes = shapes_of(p, SIZE);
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

fn check_picture(kind: Kind, turns: [(i32, i32); 4]) {
    let tmp = TempDir::new("oscillator-picture");
    let host = FakeHost::default();
    let mut p = with_engine(&tmp, &host, kind);
    for (encoder, (_, to)) in turns.into_iter().enumerate() {
        for (e, (f, _)) in turns.into_iter().enumerate() {
            set(&mut p, e, f);
        }
        let before = drawn_in(&mut p, HUES[encoder]);
        set(&mut p, encoder, to);
        let after = drawn_in(&mut p, HUES[encoder]);
        assert!(!after.is_empty(), "{kind:?}: nothing in encoder {encoder}'s colour");
        assert_ne!(before, after, "{kind:?}: encoder {encoder} moves nothing in its colour");
    }
}

#[test]
fn the_wave_stack_picture_shows_each_value_in_its_colour() {
    check_picture(Kind::Stack, [(1, 4), (30, 80), (40, 90), (20, 90)]);
    let tmp = TempDir::new("stack-count");
    let host = FakeHost::default();
    let mut p = with_engine(&tmp, &host, Kind::Stack);
    for n in 1..=6 {
        set(&mut p, 0, n - 1);
        let texts = texts_in(&shapes_of(&mut p, SIZE));
        assert!(texts.iter().any(|t| t.0 == format!("{n} of 6")), "{n} waves: {texts:?}");
    }
}

#[test]
fn the_wave_shaper_picture_shows_each_value_in_its_colour() {
    check_picture(Kind::Shaper, [(10, 70), (1, 3), (20, 80), (50, 90)]);
}

#[test]
fn the_pulse_pair_picture_shows_each_value_in_its_colour() {
    check_picture(Kind::PulsePair, [(20, 80), (20, 80), (0, 7), (30, 90)]);
}

#[test]
fn the_spectral_wave_picture_shows_each_value_in_its_colour() {
    check_picture(Kind::Spectral, [(1, 6), (20, 80), (20, 90), (20, 90)]);
}

#[test]
fn the_bit_pattern_picture_shows_each_value_in_its_colour() {
    check_picture(Kind::Bits, [(20, 80), (1, 5), (2, 6), (30, 90)]);
}

#[test]
fn the_oscillator_engine_screens_fit_at_every_size() {
    for (kind, label, names) in ENGINES {
        let tmp = TempDir::new("oscillator-sizes");
        let host = FakeHost::with(lists());
        let mut p = with_engine(&tmp, &host, kind);
        assert_eq!(View::of(&p.model).encoders.map(|e| e.name), names.map(String::from), "{label}");
        p.model.act(Action::Tick(0.4));
        for turned in [None, Some([60, 45, 70, 65])] {
            for (e, steps) in turned.into_iter().flatten().enumerate() {
                set(&mut p, e, steps);
            }
            for size in SIZES {
                let state = if turned.is_some() { "-turned" } else { "" };
                let name = format!("{}{state}-{}x{}", kind.name(), size[0], size[1]);
                let (texts, _) = shot(&mut p, size, vec![], png_dir("oscillators").as_deref(), &name);
                assert_fits(&texts, &name);
                assert!(texts.iter().any(|t| t.text.contains(label)), "{name}: titled {label}: {texts:?}");
                for value in names {
                    assert!(texts.iter().any(|t| t.text.starts_with(value)), "{name}: {value} is named: {texts:?}");
                }
            }
        }
        for step in 0..=20 {
            for encoder in 0..4 {
                set(&mut p, encoder, step * 5);
            }
            let (texts, _) = shot(&mut p, SIZES[2], vec![], None, "");
            assert_fits(&texts, &format!("{} with every value at {}", kind.name(), step * 5));
        }
    }
}

#[test]
fn the_engine_list_fits_with_every_engine_in_it() {
    let tmp = TempDir::new("engine-list");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    p.model.act(Action::Press(Control::Shift));
    press(&mut p.model, Control::T(0));
    p.model.act(Action::Release(Control::Shift));
    for size in SIZES {
        for (end, steps, label) in [("top", -20, "FM"), ("end", 20, "Drum sampler")] {
            p.model.act(Action::Turn { encoder: 0, steps });
            let name = format!("engine-list-{end}-{}x{}", size[0], size[1]);
            let (texts, _) = shot(&mut p, size, vec![], png_dir("oscillators").as_deref(), &name);
            assert_fits(&texts, &name);
            let row = texts.iter().find(|t| t.text == label).unwrap_or_else(|| panic!("{name}: no {label}"));
            assert!(row.rect.bottom() <= size[1], "{name}: {label} is inside the window: {row:?}");
        }
    }
}

#[test]
fn tapping_an_engine_encoder_names_its_value() {
    let tmp = TempDir::new("encoder-tap");
    let host = FakeHost::default();
    for kind in ENGINES.map(|e| e.0).into_iter().chain([Kind::Fm]) {
        let mut p = with_engine(&tmp, &host, kind);
        for i in 0..4 {
            press(&mut p.model, Control::Encoder(i));
            let shown = &View::of(&p.model).encoders[i];
            let want = format!("{}: {}; ", shown.name, shown.value);
            assert!(p.model.status.starts_with(&want), "{kind:?} encoder {i}: {} not {want}", p.model.status);
        }
    }
}
