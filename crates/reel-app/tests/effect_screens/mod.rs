//! Drives an effect's screen, on a sound or as the master effect.

#![allow(dead_code)]

use crate::common::*;
use egui::Color32;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Mode};
use reel_app::ui::Panel;
use reel_core::{EffectKind, Module};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum On {
    Sound,
    Master,
}

/// Blue, ochre, gray and orange, as the hardware layout draws the four encoders.
const COLOURS: [Color32; 4] = [
    Color32::from_rgb(86, 128, 255),
    Color32::from_rgb(226, 182, 96),
    Color32::from_rgb(208, 208, 210),
    Color32::from_rgb(255, 108, 52),
];

pub fn effect(p: &Panel, on: On) -> Module<EffectKind> {
    match on {
        On::Sound => p.model.sound().effect,
        On::Master => p.model.mixer.mix.fx,
    }
}

pub fn choose(p: &mut Panel, kind: EffectKind) {
    choose_on(p, On::Sound, kind);
}

pub fn choose_on(p: &mut Panel, on: On, kind: EffectKind) {
    let place = EffectKind::ALL.iter().position(|k| *k == kind).unwrap() as i32;
    if on == On::Master {
        press(&mut p.model, Control::Mode(Mode::Mixer));
    }
    press(&mut p.model, Control::T(2));
    p.model.act(Action::Press(Control::Shift));
    press(&mut p.model, Control::T(2));
    p.model.act(Action::Release(Control::Shift));
    p.model.act(Action::Turn { encoder: 0, steps: -20 });
    p.model.act(Action::Turn { encoder: 0, steps: place });
    press(&mut p.model, Control::T(2));
    assert_eq!(effect(p, on).kind, kind, "{}", p.model.status);
    assert!(effect(p, on).on);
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

/// Each encoder is named, shows its value on one line from end to end, and moves the part of
/// the picture in its own colour.
pub fn each_encoder_moves_its_colour(on: On, kind: EffectKind, names: [&str; 4]) {
    let file = if on == On::Master { format!("master-{}", kind.id()) } else { kind.id().to_string() };
    let dir = png_dir("effects");
    let tmp = TempDir::new(&file);
    let host = FakeHost::default();
    let mut p = open(&tmp, &host);
    choose_on(&mut p, on, kind);
    for size in SIZES {
        let (texts, _) = shot(&mut p, size.1, vec![], dir.as_deref(), &format!("{file}-{}", size.0));
        assert_fits(&texts, &format!("{file} at {}", size.0));
        for name in names {
            assert!(texts.iter().any(|t| t.text.starts_with(name)), "{}: {name} is named: {texts:?}", size.0);
        }
    }
    for (encoder, name) in names.iter().enumerate() {
        let tmp = TempDir::new(&file);
        let mut p = open(&tmp, &host);
        choose_on(&mut p, on, kind);
        for steps in [-25, 50] {
            let before = drawn(&mut p, COLOURS[encoder]);
            assert!(!before.is_empty(), "{name} has a part of the picture in its colour");
            let value = effect(&p, on).params[encoder];
            p.model.act(Action::Turn { encoder, steps });
            assert_ne!(effect(&p, on).params[encoder], value, "{name} turned");
            assert_ne!(drawn(&mut p, COLOURS[encoder]), before, "{name}: the picture moves with it");
        }
        let (texts, _) = shot(&mut p, SIZES[1].1, vec![], dir.as_deref(), &format!("{file}-{name}-high"));
        assert_fits(&texts, &format!("{file} with {name} high"));
        p.model.act(Action::Turn { encoder, steps: -200 });
        shot(&mut p, SIZES[1].1, vec![], dir.as_deref(), &format!("{file}-{name}-low"));
        loop {
            for size in SIZES {
                let (texts, _) = shot(&mut p, size.1, vec![], None, "");
                assert_fits(&texts, &format!("{file} at {}", size.0));
                let label =
                    texts.iter().rfind(|t| t.text.starts_with(&format!("{name} "))).expect("the value is shown");
                assert_eq!(label.rows, 1, "{}: {label:?}", size.0);
            }
            let value = effect(&p, on).params[encoder];
            p.model.act(Action::Turn { encoder, steps: 3 });
            if effect(&p, on).params[encoder] == value {
                break;
            }
        }
    }
}
