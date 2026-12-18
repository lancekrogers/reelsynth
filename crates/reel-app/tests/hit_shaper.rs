//! The drum sampler's second screen: the hit shaper's encoders, words and picture, the envelope
//! behind it, and the label that stays off the recording.

mod common;
use common::*;
use egui::Shape;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Param, View, coach_line};
use reel_app::ui::Panel;
use reel_audio::MidiEvent;
use reel_core::Command;
use reel_dsp::Kind;

const SHAPER: [&str; 4] = ["attack", "gain", "release", "timing"];
const PLAY: [&str; 4] = ["play mode", "portamento", "bend range", "volume"];

fn shaper(tag: &str) -> (TempDir, FakeHost, Panel) {
    let (tmp, host) = (TempDir::new(tag), FakeHost::with(lists()));
    let mut p = drum_kit(&tmp, &host);
    press(&mut p.model, Control::T(1));
    (tmp, host, p)
}

fn names(p: &Panel) -> [String; 4] {
    View::of(&p.model).encoders.map(|e| e.name)
}

#[test]
fn t2_turns_the_hit_shaper_in_decibels_and_the_middle_is_exact() {
    let (_tmp, host, mut p) = shaper("hits-turn");
    assert_eq!(names(&p), SHAPER.map(String::from));
    let v = View::of(&p.model);
    assert_eq!((v.title.as_str(), v.page_names[1]), ("Hit shaper", "hit shaper"));
    assert_eq!(v.encoders.map(|e| e.value), ["+0.0 dB", "+0.0 dB", "+0.0 dB", "10 ms"]);
    let env = p.model.sound().env;
    for encoder in 0..4 {
        for (steps, want) in [(100, "+12.0 dB"), (-100, "-12.0 dB"), (50, "+0.0 dB")] {
            p.model.act(Action::Turn { encoder, steps });
            if encoder < 3 {
                assert_eq!(View::of(&p.model).encoders[encoder].value, want);
            }
        }
        for step in [-1, -1, 3, -7, 6] {
            p.model.act(Action::Turn { encoder, steps: step });
        }
    }
    assert_eq!(p.model.sound().params, [0.5; 4], "back at the middle to the last bit");
    p.model.act(Action::Turn { encoder: 2, steps: 10 });
    assert_eq!(p.model.sound().env, env, "the envelope stays");
    let sent = host.0.borrow().sent.iter().rev().find_map(|c| match c {
        Command::Sound(v) => Some(v.params),
        _ => None,
    });
    assert_eq!(sent, Some(p.model.sound().params));
}

#[test]
fn volume_play_mode_and_the_envelope_stay_in_reach_and_the_rest_says_why_it_is_not() {
    let (_tmp, _host, mut p) = shaper("hits-reach");
    press(&mut p.model, Control::Shift);
    assert_eq!(names(&p), PLAY.map(String::from));
    let before = p.model.sound().clone();
    for encoder in [1, 2] {
        p.model.act(Action::Turn { encoder, steps: 5 });
        assert!(p.model.status.contains("have none"), "{}", p.model.status);
    }
    assert_eq!(p.model.sound(), &before);
    p.model.act(Action::Turn { encoder: 0, steps: 2 });
    p.model.act(Action::Turn { encoder: 3, steps: -30 });
    let play = p.model.sound().play;
    assert!(play.mode == reel_dsp::PlayMode::Legato && play.volume < before.play.volume, "{play:?}");
    press(&mut p.model, Control::Shift);
    press(&mut p.model, Control::T(1));
    assert_eq!(names(&p), ["attack", "decay", "sustain", "release"].map(String::from));
    assert!(View::of(&p.model).title.contains("follower"));
    assert!(coach_line(&p.model).contains("T2 again"), "{}", coach_line(&p.model));
    p.model.act(Action::Turn { encoder: 3, steps: 10 });
    assert!(p.model.sound().env.release > before.env.release && p.model.sound().params == before.params);
    press(&mut p.model, Control::T(2));
    press(&mut p.model, Control::T(1));
    assert_eq!(names(&p), SHAPER.map(String::from), "the shaper again after another screen");
}

#[test]
fn the_drum_synth_and_the_synth_engines_keep_their_envelope_on_t2() {
    for kind in [Kind::TwoTone, Kind::Fm, Kind::Sampler] {
        let tmp = TempDir::new("hits-others");
        let mut p = with_engine(&tmp, &FakeHost::with(lists()), kind);
        for _ in 0..2 {
            press(&mut p.model, Control::T(1));
            assert_eq!(names(&p), ["attack", "decay", "sustain", "release"].map(String::from), "{kind:?}");
        }
    }
}

#[test]
fn controllers_50_to_53_turn_what_t2_shows() {
    let (_tmp, host, mut p) = shaper("hits-cc");
    let m = &mut p.model;
    m.settings.set("midi.input", Some("fake-midi-1"));
    reel_app::panel::settings_page::apply_midi(m);
    let env = m.sound().env;
    for i in 0..4u8 {
        host.midi_in(MidiEvent::ControlChange { channel: 0, controller: 50 + i, value: 127 });
        m.act(Action::Tick(1.0 + i as f64));
        assert_eq!(Param::Engine(i as usize).position(m.sound()), 1.0, "{}", m.status);
        assert!(m.status.starts_with(SHAPER[i as usize]), "{}", m.status);
    }
    assert_eq!(m.sound().env, env);
}

#[cfg(not(feature = "release"))]
#[test]
fn the_picture_moves_with_every_encoder_in_its_colour() {
    let (_tmp, _host, mut p) = shaper("hits-picture");
    for (encoder, to) in [80, 20, 75, 90].into_iter().enumerate() {
        (0..4).for_each(|e| set(&mut p, e, 50));
        let before = drawn_in(&mut p, WALK_SIZE, HUES[encoder]);
        set(&mut p, encoder, to);
        let after = drawn_in(&mut p, WALK_SIZE, HUES[encoder]);
        assert!(!after.is_empty() && before != after, "encoder {encoder} moves nothing");
    }
}

fn looks() -> &'static [&'static str] {
    if cfg!(feature = "release") { &["studio"] } else { &["device", "studio"] }
}

#[test]
fn every_hit_shaper_screen_fits_at_every_size_in_both_looks() {
    for look in looks() {
        let (_tmp, _host, mut p) = shaper("hits-sizes");
        p.model.settings.set("panel.skin", (*look == "studio").then_some("studio"));
        for (what, want) in
            [("shaper", SHAPER), ("shift", PLAY), ("envelope", ["attack", "decay", "sustain", "release"])]
        {
            match what {
                "shaper" => [40, -10, 25, 20].into_iter().enumerate().for_each(|(encoder, steps)| {
                    p.model.act(Action::Turn { encoder, steps });
                }),
                "shift" => press(&mut p.model, Control::Shift),
                _ => {
                    press(&mut p.model, Control::Shift);
                    press(&mut p.model, Control::T(1));
                }
            }
            for (size_name, size) in SIZES {
                let name = format!("{what}-{look}-{size_name}");
                let (texts, _) = shot(&mut p, size, vec![], png_dir("hit-shaper").as_deref(), &name);
                assert_fits(&texts, &name);
                for n in want {
                    assert!(texts.iter().any(|t| t.text.starts_with(n)), "{name}: {n} is named");
                }
            }
        }
    }
}

#[test]
fn the_slice_label_never_covers_the_recording() {
    for look in looks() {
        let (tmp, host) = (TempDir::new("slice-label"), FakeHost::with(lists()));
        let mut p = drum_kit(&tmp, &host);
        p.model.settings.set("panel.skin", (*look == "studio").then_some("studio"));
        for (size_name, size) in SIZES {
            let label = View::of(&p.model).wave.unwrap().label;
            let shapes = shapes_of(&mut p, size);
            let picture = p.layout.as_ref().unwrap().display;
            let text = texts_in(&shapes).into_iter().find(|t| t.0 == label).expect("the label is drawn").1;
            assert!(picture.contains_rect(text), "{look} {size_name}: {text:?} in {picture:?}");
            let over = shapes.iter().filter(|s| !matches!(s, Shape::Text(_))).find(|s| {
                let r = s.visual_bounding_rect();
                let wave = match s {
                    Shape::Mesh(_) | Shape::LineSegment { .. } => true,
                    Shape::Rect(q) => q.fill.a() > 0 && r.height() < 0.95 * picture.height(),
                    _ => false,
                };
                wave && picture.contains_rect(r) && r.intersects(text)
            });
            assert!(over.is_none(), "{look} {size_name}: {over:?} under {label}");
        }
    }
}
