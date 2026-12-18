//! The mixer's strips: a needle meter per track that rests at the left when the track is silent
//! and swings with its level, the pan between L and R, and the level as a large number.
//! These are the hardware layout's; the studio look keeps its bar meters and faders.

#![cfg(not(feature = "release"))]

mod common;
use common::*;
use egui::Shape;
use reel_app::host::FakeHost;
use reel_app::panel::{Control, Mode};

const SIZE: [f32; 2] = [800.0, 480.0];

/// The needles, left to right, as angles from straight up (radians, clockwise positive).
fn needles(shapes: &[Shape]) -> Vec<f32> {
    let mut v: Vec<(f32, f32)> = shapes
        .iter()
        .filter_map(|s| match s {
            Shape::LineSegment { points: [a, b], stroke } if stroke.width == 1.5 && b.y < a.y - 2.0 => {
                Some((a.x, (b.x - a.x).atan2(a.y - b.y)))
            }
            _ => None,
        })
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v.into_iter().map(|n| n.1).collect()
}

#[test]
fn each_needle_rests_left_when_silent_and_swings_with_its_track() {
    let tmp = TempDir::new("mixer-needles");
    let host = FakeHost::default();
    let mut p = open(&tmp, &host);
    press(&mut p.model, Control::Mode(Mode::Mixer));
    let rest = needles(&shapes_of(&mut p, SIZE));
    assert_eq!(rest.len(), 4, "a needle per track: {rest:?}");
    assert!(rest.iter().all(|a| *a < -0.8), "silent tracks rest at the left: {rest:?}");
    p.model.mixer.tracks[1] = 1.0;
    if let Some(d) = png_dir("mixer") {
        let c = reel_app::ui::render::render([1280.0, 800.0], 1.0, &[], |ui| p.show(ui));
        c.write_png(&d.join("strips.png")).unwrap();
    }
    let loud = needles(&shapes_of(&mut p, SIZE));
    assert!(loud[1] > rest[1] + 1.2, "track 2 at full level swings right: {} from {}", loud[1], rest[1]);
    for k in [0, 2, 3] {
        assert!((loud[k] - rest[k]).abs() < 1e-4, "track {} stays where it was", k + 1);
    }
}

#[test]
fn each_track_shows_its_level_as_a_number() {
    let tmp = TempDir::new("mixer-numbers");
    let host = FakeHost::default();
    let mut p = open(&tmp, &host);
    press(&mut p.model, Control::Mode(Mode::Mixer));
    let numbers = |p: &mut reel_app::ui::Panel| {
        texts_in(&shapes_of(p, SIZE)).into_iter().filter(|t| t.0.len() == 2 && t.0.parse::<u8>().is_ok()).count()
    };
    let level = p.model.mixer.mix.tracks[0].level;
    let shown = format!("{level:02.0}");
    let texts = texts_in(&shapes_of(&mut p, SIZE));
    assert_eq!(texts.iter().filter(|t| t.0 == shown).count(), 4, "four tracks at {shown}: {texts:?}");
    p.model.mixer.mix.tracks[2].level = 7.0;
    let texts = texts_in(&shapes_of(&mut p, SIZE));
    assert!(texts.iter().any(|t| t.0 == "07"), "a track turned down to 7 reads 07");
    assert_eq!(numbers(&mut p), 4, "one number per track");
}

#[test]
fn the_studio_look_keeps_its_bar_meters() {
    let tmp = TempDir::new("mixer-studio");
    let host = FakeHost::default();
    let mut p = open(&tmp, &host);
    p.model.settings.set("panel.skin", Some("studio"));
    press(&mut p.model, Control::Mode(Mode::Mixer));
    assert!(needles(&shapes_of(&mut p, SIZE)).is_empty(), "no needles in the studio look");
}
