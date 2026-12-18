mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Mode, Model, RowAction};
use reel_app::ui::MIN_TARGET;

type Setup = fn(&mut Model);

/// Picks row `row` of the chooser SHIFT then T`t + 1` opens, so that module is on.
fn choose(m: &mut Model, t: usize, row: usize) {
    press(m, Control::Shift);
    press(m, Control::T(t));
    m.act(Action::Row(RowAction::Tap(row)));
    m.act(Action::Row(RowAction::Tap(row)));
    assert!(m.overlay.is_none());
}

fn screens() -> Vec<(&'static str, Setup)> {
    vec![
        ("synth-fm", |_| {}),
        ("synth-string", |m| press(m, Control::Sound(3))),
        ("synth-phase", |m| press(m, Control::Sound(6))),
        ("envelope", |m| press(m, Control::T(1))),
        ("play-mode", |m| {
            press(m, Control::T(1));
            press(m, Control::Shift);
        }),
        ("effect", |m| press(m, Control::T(2))),
        ("modulator", |m| {
            press(m, Control::T(3));
            press(m, Control::T(3));
        }),
        ("effect-reverb", |m| choose(m, 2, 1)),
        ("effect-low-pass-drive", |m| choose(m, 2, 2)),
        ("effect-delay-synced", |m| {
            choose(m, 2, 0);
            press(m, Control::Encoder(0));
        }),
        ("modulator-value", |m| choose(m, 3, 0)),
        ("modulator-value-shift", |m| {
            choose(m, 3, 0);
            press(m, Control::Shift);
        }),
        ("modulator-tremolo", |m| choose(m, 3, 1)),
        ("modulator-velocity", |m| choose(m, 3, 2)),
        ("drum", |m| press(m, Control::Mode(Mode::Drum))),
        ("tape", |m| press(m, Control::Mode(Mode::Tape))),
        ("mixer", |m| {
            press(m, Control::Mode(Mode::Mixer));
            press(m, Control::T(3));
        }),
        ("engine-chooser", |m| {
            press(m, Control::Shift);
            press(m, Control::T(0));
        }),
        ("sound-chooser", |m| {
            press(m, Control::Shift);
            press(m, Control::Sound(1));
        }),
        ("effect-chooser", |m| {
            press(m, Control::Shift);
            press(m, Control::T(2));
        }),
        ("modulator-chooser", |m| {
            press(m, Control::Shift);
            press(m, Control::T(3));
        }),
        ("shift-latched", |m| press(m, Control::Shift)),
        ("help", |m| press(m, Control::Help)),
        ("menu", |m| press(m, Control::Menu)),
        ("menu-tape", |m| {
            press(m, Control::Mode(Mode::Tape));
            press(m, Control::Menu);
        }),
        ("settings", |m| reel_app::panel::run_cmd(m, reel_app::panel::Cmd::Settings)),
        ("tape-armed-overdub", |m| {
            press(m, Control::Mode(Mode::Tape));
            press(m, Control::Rec);
            press(m, Control::Rec);
            let take = vec![[0.25f32, 0.25]; 4410];
            m.tape.tape.record(0, 0.0, &take, |_| 1.0, reel_tape::WriteModel::Resampled);
            press(m, Control::Rec);
        }),
        ("tapes", |m| {
            press(m, Control::Mode(Mode::Tape));
            reel_app::panel::run_cmd(m, reel_app::panel::Cmd::Tapes);
        }),
        ("tape-naming", |m| {
            press(m, Control::Mode(Mode::Tape));
            reel_app::panel::run_cmd(m, reel_app::panel::Cmd::Tapes);
            reel_app::panel::browser::run(m, reel_app::panel::browser::Item::Rename);
            for c in "new song".chars() {
                m.act(Action::Type(c));
            }
        }),
        ("sound-naming", |m| reel_app::panel::run_cmd(m, reel_app::panel::Cmd::SaveNamed)),
        ("played", |m| {
            m.act(Action::KeyDown { key: 4, source: reel_app::panel::Source::Mouse, position: Some(0.5) });
            m.act(Action::Turn { encoder: 0, steps: 12 });
        }),
    ]
}

#[test]
fn every_screen_renders_at_three_sizes_and_its_text_fits() {
    let dir = png_dir("screens");
    for (name, setup) in screens() {
        for (size_name, size) in SIZES {
            let tmp = TempDir::new("screens");
            let host = FakeHost::with(lists());
            let mut p = open(&tmp, &host);
            setup(&mut p.model);
            let (texts, layout) = shot(&mut p, size, vec![], dir.as_deref(), &format!("{name}-{size_name}"));
            assert_fits(&texts, &format!("{name} at {size_name}"));
            let view = reel_app::panel::View::of(&p.model);
            let said = view.coach_for(layout.grid(), !layout.list_keys.is_positive());
            let line = texts.iter().find(|t| t.text == said && layout.coach.contains_rect(t.rect));
            assert!(line.is_some(), "{name} at {size_name}: the coach line is drawn");
            if size_name == "800x480" && layout.skin == reel_app::panel::Skin::Studio {
                assert_eq!(line.unwrap().rows, 1, "{name}: the coach line is one line at 800x480: {said:?}");
            }
        }
    }
}

#[test]
fn every_touch_target_is_at_least_44_points() {
    for (size_name, size, skin) in
        SIZES.iter().flat_map(|(n, s)| reel_app::panel::Skin::ALL.iter().map(move |k| (n, s, *k)))
    {
        let size_name = format!("{size_name} {skin:?}");
        let l =
            reel_app::ui::Layout::new(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size[0], size[1])), skin);
        for (c, r) in l.controls() {
            assert!(r.width() >= MIN_TARGET && r.height() >= MIN_TARGET, "{c:?} at {size_name}: {r:?}");
        }
        for (i, r) in l.encoders.iter().enumerate() {
            assert!(r.width() >= MIN_TARGET && r.height() >= MIN_TARGET, "encoder {i} at {size_name}");
        }
        for (k, r, black) in l.keys() {
            assert!(r.height() >= MIN_TARGET, "key {k} at {size_name}");
            let min_w = if black { 0.62 * MIN_TARGET } else { MIN_TARGET };
            assert!(r.width() >= min_w, "key {k} at {size_name}: {r:?}");
        }
        assert!(l.row_height() >= MIN_TARGET, "list rows at {size_name}");
        for caps in [false, true] {
            let keys = l.type_keys(caps);
            assert_eq!(keys.len(), 43, "letters, digits, - . space and four keys");
            for (i, k) in keys.iter().enumerate() {
                assert!(k.rect.width() >= MIN_TARGET && k.rect.height() >= MIN_TARGET, "{k:?} at {size_name}");
                assert!(l.type_area().contains_rect(k.rect), "{k:?} leaves the typing sheet at {size_name}");
                for o in &keys[i + 1..] {
                    assert!(k.rect.intersect(o.rect).area() < 1.0, "{k:?} overlaps {o:?} at {size_name}");
                }
            }
        }
        let all: Vec<egui::Rect> =
            l.controls().iter().map(|(_, r)| *r).chain(l.encoders).chain([l.display, l.keyboard, l.coach]).collect();
        for (i, a) in all.iter().enumerate() {
            assert!(l.screen.contains_rect(*a), "{a:?} leaves the window at {size_name}");
            for b in &all[i + 1..] {
                assert!(a.intersect(*b).area() < 1.0, "{a:?} overlaps {b:?} at {size_name}");
            }
        }
    }
}

#[test]
fn no_pixel_is_left_undrawn_or_broken() {
    let tmp = TempDir::new("holes");
    let host = FakeHost::with(lists());
    for (name, setup) in screens() {
        let mut p = open(&tmp, &host);
        setup(&mut p.model);
        let c = reel_app::ui::render::render([800.0, 480.0], 1.0, &[], |ui| p.show(ui));
        let black = (0..c.width * c.height).filter(|i| c.rgb(i % c.width, i / c.width) == [0, 0, 0]).count();
        assert_eq!(black, 0, "{name}: {black} pixels left black (a hole or a broken shape)");
        if p.model.overlay.is_some() {
            let s = p.layout.clone().unwrap().sheet;
            for (cx, cy) in [
                (s.left(), s.top()),
                (s.right() - 4.0, s.top()),
                (s.left(), s.bottom() - 4.0),
                (s.right() - 4.0, s.bottom() - 4.0),
            ] {
                for dy in 0..4 {
                    for dx in 0..4 {
                        let px = c.rgb(cx as usize + dx, cy as usize + dy);
                        assert!(
                            px.iter().all(|v| *v < 80),
                            "{name}: something shows through the sheet corner at ({cx}, {cy})"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn the_window_opens_with_no_audio_device_and_says_why() {
    let tmp = TempDir::new("noaudio");
    let host = FakeHost::with(Default::default());
    let mut p = open(&tmp, &host);
    let dir = png_dir("screens");
    for (size_name, size) in SIZES {
        let (texts, _) = shot(&mut p, size, vec![], dir.as_deref(), &format!("no-output-{size_name}"));
        assert_fits(&texts, size_name);
        assert!(texts.iter().any(|t| t.text.contains("No sound output")), "{size_name}: the coach says why");
        assert!(texts.iter().any(|t| t.text == "no output"), "{size_name}: the display says so");
    }
}
