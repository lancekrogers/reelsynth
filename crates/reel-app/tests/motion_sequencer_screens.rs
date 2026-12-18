//! The screens of the paired loops, the drawn line and the bouncing notes at the three window
//! sizes, and that each part of their pictures follows the encoder whose colour it has.

#![cfg(not(feature = "release"))]

mod common;
use common::*;
use egui::{Color32, Shape};
use reel_app::host::FakeHost;
use reel_app::panel::sequencer::{choose, phrase, view};
use reel_app::panel::{Action, Control, Source};
use reel_app::ui::Panel;
use reel_core::seq::{SHAPES, SeqKind};

fn turn(p: &mut Panel, encoder: usize, steps: i32) {
    p.model.act(Action::Turn { encoder, steps });
}

fn shifted(p: &mut Panel, encoder: usize, steps: i32) {
    p.model.act(Action::Press(Control::Shift));
    turn(p, encoder, steps);
    p.model.act(Action::Release(Control::Shift));
}

fn keys(p: &mut Panel, keys: &[i32], down: bool) {
    for k in keys {
        let source = Source::Touch(*k as u64 + 100);
        p.model.act(if down {
            Action::KeyDown { key: *k, source, position: Some(0.5) }
        } else {
            Action::KeyUp { source }
        });
    }
}

fn play(p: &mut Panel, host: &FakeHost, frames: usize) {
    let mut left = frames;
    while left > 0 {
        let n = left.min(512);
        host.render(n);
        host.settle();
        left -= n;
    }
    let now = p.model.now + 0.02;
    p.model.act(Action::Tick(now));
}

fn check(p: &mut Panel, tag: &str, plain: &[&str], shift: &[&str]) {
    for on in [false, true] {
        if on {
            press(&mut p.model, Control::Shift);
        }
        for (size_name, size) in SIZES {
            let name = format!("{tag}{}-{size_name}", if on { "-shift" } else { "" });
            let (texts, _) = shot(p, size, vec![], png_dir("motion").as_deref(), &name);
            assert_fits(&texts, &name);
            for label in if on { shift } else { plain } {
                assert!(texts.iter().any(|t| t.text.starts_with(label)), "{name}: {label}: {texts:?}");
            }
        }
        if on {
            press(&mut p.model, Control::Shift);
        }
    }
}

/// What the picture draws in each encoder's colour.
fn parts(p: &mut Panel) -> [Vec<String>; 4] {
    HUES.map(|h| drawn_in(p, SIZES[0].1, h))
}

/// Turning `encoder` changes what is drawn in its colour.
fn follows(p: &mut Panel, encoder: usize, steps: i32, shift: bool) {
    let before = parts(p);
    if shift {
        shifted(p, encoder, steps);
    } else {
        turn(p, encoder, steps);
    }
    let after = parts(p);
    assert_ne!(before[encoder], after[encoder], "encoder {encoder} (SHIFT {shift}) moves what has its colour");
}

/// Every shape of the picture stays inside the display.
fn inside(p: &mut Panel, what: &str) {
    for (_, size) in SIZES {
        let (_, l) = shot(p, size, vec![], None, "");
        let display = l.display.expand(1.0);
        for s in shapes_of(p, size) {
            let r = s.visual_bounding_rect();
            if r.is_positive() && l.picture().contains(r.center()) {
                assert!(display.contains_rect(r), "{what} at {size:?}: {r:?} leaves {display:?}");
            }
        }
    }
}

const PAIRS: ([&str; 4], [&str; 2]) = (["cursor", "swing", "length", "hold"], ["erase", "play mode"]);

#[test]
fn the_paired_loops_screen_shows_both_loops_side_by_side() {
    let tmp = TempDir::new("motion-pairs");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    choose(&mut p.model, SeqKind::Pairs);
    check(&mut p, "pairs-waiting", &PAIRS.0, &PAIRS.1);
    let (texts, _) = shot(&mut p, SIZES[0].1, vec![], None, "");
    assert!(reel_app::panel::coach_line(&p.model).contains("Hold a white key"), "{texts:?}");
    follows(&mut p, 0, 3, false);
    follows(&mut p, 1, 10, false);
    follows(&mut p, 2, 6, false);
    follows(&mut p, 3, 1, false);
    let white = Color32::from_rgb(232, 234, 238);
    let notes = |p: &mut Panel| {
        let is = |s: &Shape| matches!(s, Shape::Rect(r) if r.fill == white);
        shapes_of(p, SIZES[0].1).iter().filter(|s| is(s)).count()
    };
    let one = notes(&mut p);
    keys(&mut p, &[0, 4], true);
    play(&mut p, &host, 20_000);
    let v = view(&p.model).unwrap();
    assert_eq!(v.keys, [60, 64], "both keys' loops play");
    assert!(notes(&mut p) > one + 4, "the second loop's notes are drawn and two keys lit");
    assert!(reel_app::panel::coach_line(&p.model).contains("C4 and E4"), "{}", reel_app::panel::coach_line(&p.model));
    check(&mut p, "pairs", &PAIRS.0, &PAIRS.1);
    inside(&mut p, "pairs");
    shifted(&mut p, 3, 2);
    check(&mut p, "pairs-fill", &PAIRS.0, &PAIRS.1);
    press(&mut p.model, Control::Shift);
    keys(&mut p, &[5], true);
    keys(&mut p, &[5], false);
    assert!(p.model.seq.entering);
    let cursor = |p: &mut Panel| parts(p)[0].len();
    assert_eq!(cursor(&mut p), 2, "the cursor, and the key whose loop it is in");
    for (n, size) in SIZES {
        let name = format!("pairs-entering-{n}");
        let (texts, _) = shot(&mut p, size, vec![], png_dir("motion").as_deref(), &name);
        assert_fits(&texts, &name);
    }
}

const LINE: ([&str; 4], [&str; 4]) = (["draw x", "draw y", "move x", "move y"], ["erase", "divider", "grid", "hold"]);

#[test]
fn the_drawn_line_screen_shows_the_line_the_cursor_and_the_playhead() {
    let tmp = TempDir::new("motion-line");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    choose(&mut p.model, SeqKind::Line);
    check(&mut p, "line-empty", &LINE.0, &LINE.1);
    follows(&mut p, 0, 6, false);
    follows(&mut p, 1, 5, false);
    follows(&mut p, 2, 3, false);
    follows(&mut p, 3, -4, false);
    for (dx, dy) in [(8, 6), (6, -9), (9, 4), (5, 4), (4, -8), (12, 2)] {
        turn(&mut p, 0, dx);
        turn(&mut p, 1, dy);
    }
    turn(&mut p, 0, -10);
    follows(&mut p, 0, -3, true);
    let plain = shapes_of(&mut p, SIZES[0].1).len();
    shifted(&mut p, 2, 1);
    assert!(shapes_of(&mut p, SIZES[0].1).len() >= plain + 10, "the grid's beats and Cs are drawn");
    follows(&mut p, 3, 1, true);
    shifted(&mut p, 1, 1);
    play(&mut p, &host, 30_000);
    let at = view(&p.model).unwrap().at;
    assert!(at.is_some_and(|a| a > 4), "it plays: {at:?}");
    check(&mut p, "line", &LINE.0, &LINE.1);
    inside(&mut p, "line");
}

const BOUNCE: ([&str; 4], [&str; 1]) = (["rotation", "heaviness", "shape", "bounciness"], ["by hand"]);

#[test]
fn the_bouncing_notes_screen_shows_the_container_and_every_ball() {
    let tmp = TempDir::new("motion-bounce");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    choose(&mut p.model, SeqKind::Bounce);
    check(&mut p, "bounce-empty", &BOUNCE.0, &BOUNCE.1);
    for (encoder, steps) in [(0, 4), (1, 4), (2, -1), (3, -5)] {
        follows(&mut p, encoder, steps, false);
    }
    turn(&mut p, 2, 1);
    for (i, k) in [0, 3, 7, 10, 14].into_iter().enumerate() {
        keys(&mut p, &[k], true);
        play(&mut p, &host, 9_000 + 700 * i);
        keys(&mut p, &[k], false);
    }
    play(&mut p, &host, 24_000);
    let v = view(&p.model).unwrap();
    assert_eq!(v.balls.iter().map(|b| b.0).collect::<Vec<_>>(), [60, 63, 67, 70, 74]);
    let circles = |p: &mut Panel| {
        let (_, l) = shot(p, SIZES[0].1, vec![], None, "");
        let white = Color32::from_rgb(232, 234, 238);
        let ball = |s: &Shape| matches!(s, Shape::Circle(c) if l.picture().contains(c.center) && (c.fill == HUES[1] || c.fill == white));
        shapes_of(p, SIZES[0].1).iter().filter(|s| ball(s)).count()
    };
    assert_eq!(circles(&mut p), 5, "a ball for each key");
    check(&mut p, "bounce", &BOUNCE.0, &BOUNCE.1);
    inside(&mut p, "bounce");
    shifted(&mut p, 0, 1);
    check(&mut p, "bounce-by-hand", &BOUNCE.0, &BOUNCE.1);
    shifted(&mut p, 0, -1);
    turn(&mut p, 2, 3);
    assert_eq!(phrase(&p.model).tumble.shape as usize, SHAPES.len() - 1);
    play(&mut p, &host, 20_000);
    check(&mut p, "bounce-open", &BOUNCE.0, &BOUNCE.1);
    inside(&mut p, "open");
    for _ in 0..40 {
        play(&mut p, &host, 24_000);
    }
    assert!(view(&p.model).unwrap().balls.is_empty(), "all of them fell out");
    assert!(reel_app::panel::coach_line(&p.model).contains("Press keys to drop notes in"));
}
