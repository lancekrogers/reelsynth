//! The dynamic low-pass's and the coil reverb's screens: each encoder moves the part of the
//! picture in its own colour, and every value is named and fits at the three window sizes.

#![cfg(not(feature = "release"))]

mod common;
use common::*;
use egui::Color32;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control};
use reel_app::ui::Panel;
use reel_core::EffectKind;

/// Blue, ochre, gray and orange, as the hardware layout draws the four encoders.
const COLOURS: [Color32; 4] = [
    Color32::from_rgb(86, 128, 255),
    Color32::from_rgb(226, 182, 96),
    Color32::from_rgb(208, 208, 210),
    Color32::from_rgb(255, 108, 52),
];

fn choose(p: &mut Panel, kind: EffectKind) {
    let place = EffectKind::ALL.iter().position(|k| *k == kind).unwrap() as i32;
    p.model.act(Action::Press(Control::Shift));
    press(&mut p.model, Control::T(2));
    p.model.act(Action::Release(Control::Shift));
    p.model.act(Action::Turn { encoder: 0, steps: place });
    press(&mut p.model, Control::T(2));
    assert_eq!(p.model.sound().effect.kind, kind, "{}", p.model.status);
    assert!(p.model.sound().effect.on);
}

/// The picture's shapes drawn in `colour`, as text.
fn drawn(p: &mut Panel, colour: Color32) -> Vec<String> {
    let shapes = shapes_of(p, [800.0, 480.0]);
    let picture = p.layout.as_ref().unwrap().picture();
    let name = format!("{colour:?}");
    shapes
        .iter()
        .filter(|s| picture.expand(1.0).contains_rect(s.visual_bounding_rect()))
        .map(|s| format!("{s:?}"))
        .filter(|s| s.contains(&name))
        .collect()
}

fn each_encoder_moves_its_colour(kind: EffectKind, file: &str, names: [&str; 4]) {
    let tmp = TempDir::new(file);
    let host = FakeHost::default();
    let mut p = open(&tmp, &host);
    choose(&mut p, kind);
    for size in SIZES {
        let (texts, _) = shot(&mut p, size.1, vec![], png_dir("effects").as_deref(), &format!("{file}-{}", size.0));
        assert_fits(&texts, &format!("{file} at {}", size.0));
        for name in names {
            assert!(texts.iter().any(|t| t.text.starts_with(name)), "{}: {name} is named: {texts:?}", size.0);
        }
    }
    for (encoder, name) in names.iter().enumerate() {
        for steps in [-25, 50] {
            let before = drawn(&mut p, COLOURS[encoder]);
            assert!(!before.is_empty(), "{name} has a part of the picture in its colour");
            let value = p.model.sound().effect.params[encoder];
            p.model.act(Action::Turn { encoder, steps });
            assert_ne!(p.model.sound().effect.params[encoder], value, "{name} turned");
            assert_ne!(drawn(&mut p, COLOURS[encoder]), before, "{name}: the picture moves with it");
        }
        let (texts, _) =
            shot(&mut p, SIZES[1].1, vec![], png_dir("effects").as_deref(), &format!("{file}-{name}-high"));
        assert_fits(&texts, &format!("{file} with {name} high"));
        p.model.act(Action::Turn { encoder, steps: -25 });
    }
}

#[test]
fn the_dynamic_low_pass_screen_moves_a_cutoff_an_opening_a_corner_and_a_wave() {
    let names = ["frequency", "punch", "rounds", "power"];
    each_encoder_moves_its_colour(EffectKind::DynamicLowPass, "dynamic-low-pass", names);
}

#[test]
fn the_coil_reverb_screen_moves_a_bar_a_coil_a_tail_and_a_mix_meter() {
    let names = ["tone", "turns", "damping", "mix"];
    each_encoder_moves_its_colour(EffectKind::CoilReverb, "coil-reverb", names);
}

#[test]
fn every_frequency_is_named_on_one_line() {
    let tmp = TempDir::new("frequency-line");
    let host = FakeHost::default();
    let mut p = open(&tmp, &host);
    choose(&mut p, EffectKind::DynamicLowPass);
    p.model.act(Action::Turn { encoder: 0, steps: -200 });
    for _ in 0..=25 {
        for size in SIZES {
            let (texts, _) = shot(&mut p, size.1, vec![], None, "");
            let label = texts.iter().rfind(|t| t.text.starts_with("frequency ")).expect("the frequency is named");
            assert_eq!(label.rows, 1, "{}: {label:?}", size.0);
        }
        p.model.act(Action::Turn { encoder: 0, steps: 4 });
    }
}
