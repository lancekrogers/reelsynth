//! The phase engine's picture: a PHASE panel with the bent wave and a FILTER panel with the
//! harmonics the filter and the tilt leave.

mod common;
use common::*;
use egui::{Pos2, Shape};
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control};
use reel_dsp::Kind;

const SIZE: [f32; 2] = [800.0, 480.0];

/// A panel on the phase engine's screen.
fn phase_panel(tmp: &TempDir, host: &FakeHost) -> reel_app::ui::Panel {
    let mut p = open(tmp, host);
    press(&mut p.model, Control::Sound(6));
    assert_eq!(p.model.sound().engine, Kind::Phase);
    p
}

/// The long curves drawn in the right half of the picture: the filter panel's responses.
fn filter_curves(p: &mut reel_app::ui::Panel) -> Vec<Vec<Pos2>> {
    let shapes = shapes_of(p, SIZE);
    let picture = p.layout.as_ref().unwrap().picture();
    shapes
        .into_iter()
        .filter_map(|s| match s {
            Shape::Path(path) if path.points.len() > 60 && path.points[0].x > picture.center().x => Some(path.points),
            _ => None,
        })
        .collect()
}

#[test]
fn the_phase_picture_has_a_phase_panel_and_a_filter_panel() {
    let tmp = TempDir::new("phase-panels");
    let host = FakeHost::default();
    let mut p = phase_panel(&tmp, &host);
    let shapes = shapes_of(&mut p, SIZE);
    let picture = p.layout.as_ref().unwrap().picture();
    let texts = texts_in(&shapes);
    let at = |name: &str| {
        texts.iter().find(|t| t.0 == name).map(|t| t.1.center()).unwrap_or_else(|| panic!("{name} is drawn: {texts:?}"))
    };
    for (name, right) in [("PHASE", false), ("DIST", false), ("FILTER", true), ("TILT", true)] {
        assert_eq!(
            at(name).x > picture.center().x,
            right,
            "{name} is in the {} panel",
            if right { "right" } else { "left" }
        );
    }
    assert_eq!(filter_curves(&mut p).len(), 1, "the filter panel draws one solid response");
}

#[test]
fn the_filter_response_moves_with_the_filter_and_the_tilt() {
    let tmp = TempDir::new("phase-filter");
    let host = FakeHost::default();
    let mut p = phase_panel(&tmp, &host);
    p.model.act(Action::Turn { encoder: 1, steps: 40 });
    let before = filter_curves(&mut p);
    p.model.act(Action::Turn { encoder: 2, steps: 40 });
    let closed = filter_curves(&mut p);
    assert_ne!(before, closed, "closing the filter moves the response");
    let area = |c: &[Pos2]| c.iter().map(|q| -q.y).sum::<f32>();
    assert!(area(&closed[0]) < area(&before[0]), "and leaves fewer harmonics");
    p.model.act(Action::Turn { encoder: 3, steps: 40 });
    let tilted = filter_curves(&mut p);
    assert_ne!(closed, tilted, "the tilt moves it too");
}
