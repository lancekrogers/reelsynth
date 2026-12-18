//! The tape screen in the hardware layout: the counter over the reels, the reels themselves,
//! the transport sign between them and the ruler under them.

#![cfg(not(feature = "release"))]

mod common;
use common::*;
use egui::{Pos2, Shape};
use reel_app::host::FakeHost;
use reel_app::panel::{Control, Mode};

const SIZE: [f32; 2] = [800.0, 480.0];
const RATE: f64 = reel_tape::RATE as f64;

fn tape_panel(tmp: &TempDir, host: &FakeHost) -> reel_app::ui::Panel {
    let mut p = open(tmp, host);
    press(&mut p.model, Control::Mode(Mode::Tape));
    p
}

/// The filled circles drawn, as centre and radius.
fn discs(shapes: &[Shape]) -> Vec<(Pos2, f32)> {
    shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Circle(c) if c.fill.a() > 0 => Some((c.center, c.radius)),
            _ => None,
        })
        .collect()
}

/// The two reels' tape packs. A reel is a ring with three discs inside it on its centre (pack,
/// disc, hub); its pack is the widest of them.
fn packs(shapes: &[Shape]) -> (f32, f32) {
    let filled = discs(shapes);
    let around = |c: Pos2| filled.iter().filter(|d| d.0.distance(c) < 0.5).map(|d| d.1).collect::<Vec<f32>>();
    let mut reels: Vec<(Pos2, f32)> = shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Circle(c) if c.fill.a() == 0 && c.stroke.width > 0.0 && around(c.center).len() >= 3 => {
                Some((c.center, around(c.center).into_iter().fold(0.0f32, f32::max)))
            }
            _ => None,
        })
        .collect();
    reels.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    assert_eq!(reels.len(), 2, "two reels are drawn: {reels:?}");
    (reels[0].1, reels[1].1)
}

#[test]
fn the_tape_counter_reads_zero_at_the_start_and_follows_the_head() {
    let tmp = TempDir::new("tape-counter");
    let host = FakeHost::default();
    let mut p = tape_panel(&tmp, &host);
    let texts = texts_in(&shapes_of(&mut p, SIZE));
    assert!(texts.iter().any(|t| t.0 == "0:00:00"), "the counter reads 0:00:00 at the start: {texts:?}");
    p.model.tape.live.head = 72.5 * RATE;
    let texts = texts_in(&shapes_of(&mut p, SIZE));
    assert!(texts.iter().any(|t| t.0 == "1:12:12"), "72.5 s reads 1:12:12, the last field in 24ths: {texts:?}");
    p.model.tape.live.head = (59.0 + 23.5 / 24.0) * RATE;
    let texts = texts_in(&shapes_of(&mut p, SIZE));
    assert!(texts.iter().any(|t| t.0 == "0:59:23"), "the last step before a minute: {texts:?}");
}

#[test]
fn the_fuller_reel_has_the_wider_tape_pack() {
    let tmp = TempDir::new("tape-packs");
    let host = FakeHost::default();
    let mut p = tape_panel(&tmp, &host);
    let (left, right) = packs(&shapes_of(&mut p, SIZE));
    assert!(left > right * 1.5, "at the start the tape is on the left reel: {left} against {right}");
    p.model.tape.live.head = p.model.tape.tape.capacity as f64 * 0.95;
    let (left, right) = packs(&shapes_of(&mut p, SIZE));
    assert!(right > left * 1.5, "near the end the tape is on the right reel: {left} against {right}");
}

#[test]
fn the_ruler_has_ticks_and_a_band_between_the_loop_points() {
    let tmp = TempDir::new("tape-ruler");
    let host = FakeHost::default();
    let mut p = tape_panel(&tmp, &host);
    let before = shapes_of(&mut p, SIZE);
    let ticks = |s: &[Shape]| {
        s.iter()
            .filter(
                |s| matches!(s, Shape::Path(path) if path.points.len() == 2 && path.points[0].x == path.points[1].x),
            )
            .count()
    };
    assert!(ticks(&before) >= 17, "the ruler has its ticks: {}", ticks(&before));
    let rects = |s: &[Shape]| s.iter().filter(|s| matches!(s, Shape::Rect(r) if r.fill.a() > 0)).count();
    let capacity = p.model.tape.tape.capacity;
    p.model.tape.live.loop_in = Some(capacity / 50);
    p.model.tape.live.loop_out = Some(capacity / 20);
    p.model.tape.live.looping = true;
    let after = shapes_of(&mut p, SIZE);
    assert!(rects(&after) > rects(&before), "setting the loop points draws a band between them");
}

#[test]
fn the_sign_between_the_reels_says_stopped_running_or_recording() {
    let tmp = TempDir::new("tape-sign");
    let host = FakeHost::default();
    let mut p = tape_panel(&tmp, &host);
    let polygons = |s: &[Shape]| s.iter().filter(|s| matches!(s, Shape::Path(path) if path.closed)).count();
    let stopped = polygons(&shapes_of(&mut p, SIZE));
    p.model.tape.live.state = reel_tape::live::PLAYING;
    let running = polygons(&shapes_of(&mut p, SIZE));
    assert_eq!(running, stopped + 1, "running: a play arrow in place of the two bars");
    p.model.tape.live.recording = Some(0);
    let recording = polygons(&shapes_of(&mut p, SIZE));
    assert_eq!(recording, stopped, "recording: a dot in place of the arrow");
}
