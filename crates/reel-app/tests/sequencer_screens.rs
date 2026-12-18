//! The sequencers' screens at the three window sizes: the note loop and step grid with their
//! SHIFT rows, the arpeggiator's steps and the note latch's keyboard.

#![cfg(not(feature = "release"))]

mod common;
use common::*;
use egui::Shape;
use reel_app::host::FakeHost;
use reel_app::panel::sequencer::{choose, phrase};
use reel_app::panel::{Action, Control, Skin, Source};
use reel_app::ui::Panel;
use reel_core::seq::{ArpOrder, Gaps, SeqKind};

const SIZES: [[f32; 2]; 3] = [[1280.0, 800.0], [800.0, 480.0], [400.0, 800.0]];

fn chord(p: &mut Panel, keys: &[i32], down: bool) {
    for (i, k) in keys.iter().enumerate() {
        let source = Source::Touch(i as u64);
        if down {
            p.model.act(Action::KeyDown { key: *k, source, position: Some(0.5) });
        } else {
            p.model.act(Action::KeyUp { source });
        }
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

/// Draws at every size, plain and with SHIFT, checking the text and that `names` are shown.
fn check(p: &mut Panel, tag: &str, plain: &[&str], shifted: &[&str]) {
    for shift in [false, true] {
        if shift {
            press(&mut p.model, Control::Shift);
            assert!(p.model.shift(), "{tag}: SHIFT is on");
        }
        for size in SIZES {
            let name = format!("{tag}{}-{}x{}", if shift { "-shift" } else { "" }, size[0], size[1]);
            let (texts, _) = shot(p, size, vec![], png_dir("sequencers").as_deref(), &name);
            assert_fits(&texts, &name);
            for label in if shift { shifted } else { plain } {
                assert!(texts.iter().any(|t| t.text.starts_with(label)), "{name}: {label} is shown: {texts:?}");
            }
        }
        if shift {
            press(&mut p.model, Control::Shift);
        }
    }
}

#[test]
fn the_note_loop_and_step_grid_screens_name_every_encoder_on_both_rows() {
    let tmp = TempDir::new("seq-screens-kept");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    choose(&mut p.model, SeqKind::NoteLoop);
    press(&mut p.model, Control::Shift);
    chord(&mut p, &[0], true);
    chord(&mut p, &[0], false);
    for k in [3, 7, 10] {
        chord(&mut p, &[k], true);
        chord(&mut p, &[k], false);
    }
    press(&mut p.model, Control::Shift);
    for (encoder, steps) in [(1, 8), (2, 5), (3, 1)] {
        p.model.act(Action::Turn { encoder, steps });
    }
    let plain = ["note value", "swing", "trigger", "hold"];
    check(&mut p, "note-loop", &plain, &["rotate", "direction"]);
    press(&mut p.model, Control::Encoder(0));
    assert!(phrase(&p.model).manual);
    let (texts, _) = shot(&mut p, SIZES[1], vec![], png_dir("sequencers").as_deref(), "note-loop-manual");
    assert!(texts.iter().any(|t| t.text.contains("manual")), "manual mode is shown: {texts:?}");

    choose(&mut p.model, SeqKind::Steps);
    for i in [0, 3, 6, 8, 10, 14] {
        reel_app::panel::sequencer::grid_tap(&mut p.model, i);
    }
    p.model.act(Action::Turn { encoder: 2, steps: -6 });
    press(&mut p.model, Control::Shift);
    p.model.act(Action::Turn { encoder: 2, steps: 3 });
    press(&mut p.model, Control::Shift);
    assert_eq!((phrase(&p.model).start, phrase(&p.model).length), (3, 10), "the section starts at step 4");
    let plain = ["cursor", "swing", "length", "hold"];
    check(&mut p, "step-grid", &plain, &["erase", "move notes", "section", "play mode"]);
}

#[test]
fn the_arpeggiator_screen_draws_the_steps_of_the_chord_held() {
    let tmp = TempDir::new("seq-screens-arp");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    choose(&mut p.model, SeqKind::Arp);
    let plain = ["note value", "trigger", "pattern", "hold"];
    let shifted = ["length", "octaves", "gaps", "swing"];
    check(&mut p, "arp-empty", &plain, &shifted);
    for (encoder, steps, shift) in [(2, 2, false), (3, 1, false), (1, 1, true), (2, 3, true), (3, 8, true)] {
        if shift {
            press(&mut p.model, Control::Shift);
        }
        p.model.act(Action::Turn { encoder, steps });
        if shift {
            press(&mut p.model, Control::Shift);
        }
    }
    let a = phrase(&p.model).arp;
    assert_eq!((a.order, a.hold, a.octaves, a.gaps), (ArpOrder::UpDown, true, 2, Gaps::Rest(4)));
    chord(&mut p, &[0, 4, 7], true);
    play(&mut p, &host, 20_000);
    let view = reel_app::panel::sequencer::view(&p.model).unwrap();
    assert_eq!(view.keys, vec![60, 64, 67], "the picture knows the chord");
    assert!(view.at.is_some(), "and the note playing");
    check(&mut p, "arp", &plain, &shifted);
    let dashes = |p: &mut Panel| {
        let is_dash = |s: &Shape| match s {
            Shape::LineSegment { points: [a, b], stroke } => a.y == b.y && b.x > a.x && stroke.width == 2.0,
            _ => false,
        };
        shapes_of(p, SIZES[0]).iter().filter(|s| is_dash(s)).count()
    };
    let notes = |p: &mut Panel| {
        let joined = |s: &Shape| match s {
            Shape::Path(l) if !l.closed && l.stroke.width == 1.0 && l.points.len() > 2 => Some(l.points.len()),
            _ => None,
        };
        shapes_of(p, SIZES[0]).iter().filter_map(joined).collect::<Vec<_>>()
    };
    assert_eq!(dashes(&mut p), 3, "ten notes up and down two octaves, a rest drawn after every three");
    assert_eq!(notes(&mut p), [10], "the line joins every note");
    p.model.act(Action::Turn { encoder: 2, steps: -2 });
    press(&mut p.model, Control::Shift);
    p.model.act(Action::Turn { encoder: 2, steps: 2 });
    press(&mut p.model, Control::Shift);
    assert_eq!(phrase(&p.model).arp.gaps, Gaps::Skip(3));
    assert_eq!(
        (dashes(&mut p), notes(&mut p)),
        (0, vec![5]),
        "up over six, the third passed over: five notes, no rest"
    );
    press(&mut p.model, Control::Shift);
    p.model.act(Action::Turn { encoder: 2, steps: -2 });
    press(&mut p.model, Control::Shift);
    chord(&mut p, &[0, 4, 7], false);
    play(&mut p, &host, 20_000);
    let coach = reel_app::panel::coach_line(&p.model);
    assert!(coach.contains("Playing C4 E4 G4"), "held, it plays on: {coach}");
}

#[test]
fn the_note_latch_screen_shows_the_keys_kept_on_and_the_split() {
    let tmp = TempDir::new("seq-screens-latch");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    choose(&mut p.model, SeqKind::Latch);
    let plain = ["split", "voices", "transpose", "hold"];
    check(&mut p, "latch-empty", &plain, &plain);
    p.model.act(Action::Turn { encoder: 3, steps: 1 });
    p.model.act(Action::Turn { encoder: 0, steps: 60 });
    p.model.act(Action::Turn { encoder: 2, steps: 5 });
    assert_eq!(phrase(&p.model).latch.split, 60);
    chord(&mut p, &[0, 4, 7], true);
    play(&mut p, &host, 2_000);
    chord(&mut p, &[0, 4, 7], false);
    play(&mut p, &host, 2_000);
    let view = reel_app::panel::sequencer::view(&p.model).unwrap();
    assert_eq!(view.keys, vec![60, 64, 67], "hold keeps them after the keys are let go");
    check(&mut p, "latch", &plain, &plain);
    let lit = |p: &mut Panel| {
        let ochre = egui::Color32::from_rgb(226, 182, 96);
        let is_key = |s: &Shape| matches!(s, Shape::Rect(r) if r.fill == ochre && r.rect.height() > 40.0);
        shapes_of(p, SIZES[0]).iter().filter(|s| is_key(s)).count()
    };
    assert_eq!(lit(&mut p), 3, "three keys of the keyboard are lit");
    press(&mut p.model, Control::Encoder(3));
    play(&mut p, &host, 2_000);
    assert!(reel_app::panel::sequencer::view(&p.model).unwrap().keys.is_empty(), "a press on orange clears them");
}

/// Every value of every encoder, in both looks, plain, with SHIFT and with help shown.
#[test]
fn every_setting_fits_in_both_looks_with_and_without_help() {
    let tmp = TempDir::new("seq-screens-sweep");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    for skin in [Skin::Studio, p.model.skin()] {
        p.model.settings.set("panel.skin", Some(skin.id()));
        for kind in SeqKind::ALL {
            choose(&mut p.model, kind);
            for shift in [false, true] {
                if shift {
                    press(&mut p.model, Control::Shift);
                }
                p.model.act(Action::Turn { encoder: 2, steps: -60 });
                p.model.act(Action::Turn { encoder: 0, steps: -200 });
                for k in 0..8 {
                    for help in [false, true] {
                        p.model.help = help;
                        for size in &SIZES[1..] {
                            let what = format!("{skin:?} {kind:?} shift {shift} help {help} step {k} {size:?}");
                            let (texts, _) = shot(&mut p, *size, vec![], None, "");
                            assert_fits(&texts, &what);
                        }
                    }
                    p.model.help = false;
                    for encoder in 0..4 {
                        p.model.act(Action::Turn { encoder, steps: 1 });
                    }
                }
                if shift {
                    press(&mut p.model, Control::Shift);
                }
            }
        }
    }
}

#[test]
fn only_the_note_playing_lights_where_a_pass_plays_it_twice() {
    let tmp = TempDir::new("seq-screens-lit");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    choose(&mut p.model, SeqKind::Arp);
    p.model.act(Action::Turn { encoder: 2, steps: 2 });
    chord(&mut p, &[0, 4, 7], true);
    let lit = |p: &mut Panel| {
        let white = egui::Color32::from_rgb(232, 234, 238);
        let l = { shot(p, SIZES[0], vec![], None, "").1.picture().expand(4.0) };
        let mut at: Vec<f32> = shapes_of(p, SIZES[0])
            .iter()
            .filter_map(|s| match s {
                Shape::Rect(r) if r.fill == white && l.contains_rect(r.rect) => Some(r.rect.left()),
                _ => None,
            })
            .collect();
        at.dedup();
        at
    };
    let mut seen = Vec::new();
    play(&mut p, &host, 1_000);
    for step in 0..8 {
        let at = lit(&mut p);
        assert_eq!(at.len(), 1, "step {step}: one bar of C E G E is lit");
        seen.push(at[0]);
        play(&mut p, &host, 6_000);
    }
    assert!(seen[..4].windows(2).all(|w| w[0] < w[1]), "left to right, the second E apart from the first: {seen:?}");
    assert_eq!(seen[..4], seen[4..], "and round again");
}

#[test]
fn the_hold_line_stays_clear_of_the_title() {
    let tmp = TempDir::new("seq-screens-hold");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    for kind in SeqKind::ALL {
        choose(&mut p.model, kind);
        press(&mut p.model, Control::Shift);
        let shifted = reel_app::panel::View::of(&p.model).encoders[3].name == "hold";
        if !shifted {
            press(&mut p.model, Control::Shift);
        }
        p.model.act(Action::Turn { encoder: 3, steps: 1 });
        if shifted {
            press(&mut p.model, Control::Shift);
        }
        if !phrase(&p.model).holds() {
            continue;
        }
        let title = reel_app::panel::View::of(&p.model).title;
        for size in SIZES {
            let shapes = shapes_of(&mut p, size);
            let text = texts_in(&shapes).into_iter().find(|t| t.0 == title).expect("the title").1;
            let is_line = |s: &&Shape| matches!(s, Shape::LineSegment { points: [a, b], stroke } if a.y == b.y && stroke.width == 2.5 && stroke.color == HUES[3]);
            let Some(line) = shapes.iter().find(is_line) else { continue };
            let top = line.visual_bounding_rect().top();
            assert!(top > text.bottom(), "{kind:?} {size:?}: the line at {top}, the title down to {}", text.bottom());
        }
    }
}

#[test]
fn the_section_stays_on_one_row_at_every_start() {
    let tmp = TempDir::new("seq-screens-section");
    let mut p = open(&tmp, &FakeHost::with(lists()));
    choose(&mut p.model, SeqKind::Steps);
    press(&mut p.model, Control::Shift);
    for start in 1..=16 {
        for size in SIZES {
            let (texts, _) = shot(&mut p, size, vec![], None, "");
            let t = texts.iter().find(|t| t.text.starts_with("section step")).expect("the label");
            assert!(t.height < 1.6 * t.size, "{size:?}, step {start}: {t:?}");
        }
        p.model.act(Action::Turn { encoder: 2, steps: 1 });
    }
}

#[test]
fn a_tap_on_shift_says_what_it_does_on_the_screen_shown() {
    let tmp = TempDir::new("seq-shift-says");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let keeps = |p: &mut Panel, what: &str| {
        press(&mut p.model, Control::Shift);
        let said = p.model.status.clone();
        let next_only = said.contains("next control only");
        assert!(next_only || said.contains("stays on while you turn"), "{what}: {said}");
        for size in SIZES {
            assert_fits(&shot(p, size, vec![], None, "").0, what);
        }
        p.model.act(Action::Turn { encoder: 3, steps: 1 });
        assert_eq!(p.model.shift_latched, !next_only, "{what}: it says {said:?}");
        if p.model.shift_latched {
            press(&mut p.model, Control::Shift);
        }
        !next_only
    };
    assert!(keeps(&mut p, "an engine with one row"));
    for kind in SeqKind::ALL {
        choose(&mut p.model, kind);
        assert!(keeps(&mut p, "a sequencer"));
    }
    press(&mut p.model, Control::Tempo);
    assert!(!keeps(&mut p, "the tempo"));
    press(&mut p.model, Control::Back);
    press(&mut p.model, Control::Mode(reel_app::panel::Mode::Tape));
    assert!(!keeps(&mut p, "the tape"));
    press(&mut p.model, Control::Mode(reel_app::panel::Mode::Mixer));
    for (page, stays) in [(0, true), (1, false), (2, false), (3, true)] {
        if page > 0 {
            press(&mut p.model, Control::T(page));
        }
        assert_eq!(keeps(&mut p, "a mixer page"), stays, "mixer page {page}");
    }
    let mut p = with_engine(&tmp, &host, reel_dsp::Kind::Layers);
    assert!(keeps(&mut p, "an engine with two rows"));
}
