//! The dual-wave engine's screen (waveforms, the output's left against its right, the filter's
//! response) and the gated space's picture, at the three window sizes.

#![cfg(not(feature = "release"))]

mod common;
use common::*;
use egui::{Pos2, Rect, Shape, vec2};
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Source};
use reel_app::ui::{Panel, scope_points};
use reel_core::EffectKind;
use reel_dsp::Kind;

const SIZES: [[f32; 2]; 3] = [[1280.0, 800.0], [800.0, 480.0], [400.0, 800.0]];

fn square() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0))
}

fn tone(l: f32, r: f32) -> Vec<[f32; 2]> {
    (0..200).map(|i| (i as f32 * 0.07).sin()).map(|x| [l * x, r * x]).collect()
}

#[test]
fn the_scope_draws_mono_upright_and_the_side_across() {
    let c = square().center();
    let mono = scope_points(&tone(0.5, 0.5), square());
    assert!(mono.iter().all(|q| (q.x - c.x).abs() < 1e-3), "mono is a vertical line");
    assert!(mono.iter().any(|q| (q.y - c.y).abs() > 20.0), "and a long one");
    let side = scope_points(&tone(0.5, -0.5), square());
    assert!(side.iter().all(|q| (q.y - c.y).abs() < 1e-3), "left against inverted right is horizontal");
    let left = scope_points(&tone(0.5, 0.0), square());
    assert!(left.iter().all(|q| ((q.x - c.x) + (q.y - c.y)).abs() < 1e-3), "one side alone leans 45 degrees");
    assert!(scope_points(&tone(0.5, 0.5), square()).iter().all(|q| square().expand(0.5).contains(*q)));
}

fn choose(p: &mut Panel, t: usize, sel: i32) {
    p.model.act(Action::Press(Control::Shift));
    press(&mut p.model, Control::T(t));
    p.model.act(Action::Release(Control::Shift));
    p.model.act(Action::Turn { encoder: 0, steps: sel });
    press(&mut p.model, Control::T(t));
}

fn dual(tmp: &TempDir, host: &FakeHost) -> Panel {
    let mut p = open(tmp, host);
    choose(&mut p, 0, 3);
    assert_eq!(p.model.sound().engine, Kind::Dual, "{}", p.model.status);
    p
}

/// The scope's trace: the one path with a point per scope frame.
fn trace(p: &mut Panel, size: [f32; 2]) -> Vec<Pos2> {
    shapes_of(p, size)
        .into_iter()
        .find_map(|s| match s {
            Shape::Path(path) if path.points.len() == reel_audio::SCOPE_FRAMES => Some(path.points),
            _ => None,
        })
        .unwrap_or_default()
}

#[test]
fn the_dual_wave_screen_shows_what_is_playing_and_changes_as_it_plays() {
    let tmp = TempDir::new("dual-scope");
    let host = FakeHost::with(lists());
    let mut p = dual(&tmp, &host);
    let size = [800.0, 480.0];
    p.model.act(Action::Turn { encoder: 1, steps: 60 });
    p.model.act(Action::KeyDown { key: 12, source: Source::Mouse, position: None });
    let mut seen = Vec::new();
    for _ in 0..3 {
        host.render(4_800);
        p.model.act(Action::Tick(1.0));
        seen.push(trace(&mut p, size));
    }
    assert!(seen.iter().all(|t| !t.is_empty()), "the scope is drawn while the note plays");
    assert!(seen[0] != seen[1] && seen[1] != seen[2], "and moves with the sound");
    let xs =
        |t: &[Pos2]| t.iter().map(|q| q.x).fold(f32::MIN, f32::max) - t.iter().map(|q| q.x).fold(f32::MAX, f32::min);
    assert!(xs(&seen[2]) > 5.0, "spread by the modulation, the trace opens out sideways: {:.1}", xs(&seen[2]));
    p.model.act(Action::Turn { encoder: 1, steps: -400 });
    host.render(4_800);
    p.model.act(Action::Tick(2.0));
    assert!(xs(&trace(&mut p, size)) < 0.5, "no modulation: the trace is a vertical line");
    p.model.act(Action::KeyUp { source: Source::Mouse });
}

#[test]
fn the_dual_wave_screen_fits_at_every_size() {
    let tmp = TempDir::new("dual-sizes");
    let host = FakeHost::with(lists());
    let mut p = dual(&tmp, &host);
    p.model.act(Action::Turn { encoder: 1, steps: 40 });
    p.model.act(Action::KeyDown { key: 12, source: Source::Mouse, position: None });
    host.render(9_600);
    p.model.act(Action::Tick(1.0));
    for size in SIZES {
        let (texts, l) =
            shot(&mut p, size, vec![], png_dir("newer-sound").as_deref(), &format!("dual-{}x{}", size[0], size[1]));
        assert_fits(&texts, &format!("dual-wave at {size:?}"));
        for name in ["waveform", "modulation", "cutoff", "resonance"] {
            assert!(texts.iter().any(|t| t.text.starts_with(name)), "{size:?}: {name} is named: {texts:?}");
        }
        let picture = l.picture();
        let drawn = texts_in(&shapes_of(&mut p, size));
        for mark in ["-1", "0", "1"] {
            let t = drawn.iter().find(|t| t.0 == mark && picture.contains(t.1.center()));
            assert!(t.is_some(), "{size:?}: the scope's {mark} mark is in the picture: {drawn:?}");
        }
    }
}

fn space(tmp: &TempDir, host: &FakeHost) -> Panel {
    let mut p = open(tmp, host);
    choose(&mut p, 2, 3);
    assert_eq!(p.model.sound().effect.kind, EffectKind::GatedSpace, "{}", p.model.status);
    assert!(p.model.sound().effect.on);
    p
}

#[test]
fn the_gated_space_picture_draws_a_listener_a_gate_and_a_mix_meter() {
    let tmp = TempDir::new("space-picture");
    let host = FakeHost::default();
    let mut p = space(&tmp, &host);
    let size = [800.0, 480.0];
    let lit = |p: &mut Panel| {
        let shapes = shapes_of(p, size);
        let picture = p.layout.as_ref().unwrap().picture();
        shapes
            .into_iter()
            .filter(|s| matches!(s, Shape::Rect(r) if picture.contains_rect(r.rect) && r.rect.width() <= 12.0 && r.fill.r() > 150 && r.fill.b() < 120))
            .count()
    };
    let gate_lines = |p: &mut Panel| {
        shapes_of(p, size)
            .into_iter()
            .filter(|s| matches!(s, Shape::Path(path) if path.points.len() == 2 && path.stroke.width == 2.0))
            .count()
    };
    let (mix_before, open) = (lit(&mut p), gate_lines(&mut p));
    p.model.act(Action::Turn { encoder: 3, steps: 30 });
    assert!(lit(&mut p) > mix_before, "more mix lights more of the meter: {mix_before} then {}", lit(&mut p));
    p.model.act(Action::Turn { encoder: 1, steps: 30 });
    assert_eq!(gate_lines(&mut p), open + 1, "a gate draws the line where the space is cut");
    for size in SIZES {
        let (texts, _) =
            shot(&mut p, size, vec![], png_dir("newer-sound").as_deref(), &format!("space-{}x{}", size[0], size[1]));
        assert_fits(&texts, &format!("gated space at {size:?}"));
        for name in ["distance", "gate", "color", "mix"] {
            assert!(texts.iter().any(|t| t.text.starts_with(name)), "{size:?}: {name} is named: {texts:?}");
        }
    }
}

#[test]
fn every_engine_effect_and_modulator_title_fits_beside_no_output() {
    let tmp = TempDir::new("titles-no-output");
    let host = FakeHost::default();
    let mut p = open(&tmp, &host);
    let lists = [(0, Kind::ALL.len()), (2, EffectKind::ALL.len()), (3, reel_core::ModKind::ALL.len())];
    for (t, n) in lists {
        for k in 0..n {
            choose(&mut p, t, -10);
            choose(&mut p, t, k as i32);
            for size in [[800.0, 480.0], [1280.0, 800.0]] {
                let (texts, _) = shot(&mut p, size, vec![], None, "");
                assert!(texts.iter().any(|x| x.text == "no output"), "no output is shown");
                assert_fits(&texts, &format!("T{} choice {k} at {size:?}", t + 1));
            }
        }
    }
}
