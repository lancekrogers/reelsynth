//! The two-tone drums' and the drum sampler's screens: what each encoder turns, says and draws,
//! for the key picked, at the three window sizes.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Mode, Skin, Source, View, coach_line};
use reel_app::ui::Panel;
use reel_core::Command;
use reel_dsp::Kind;
use reel_dsp::sampler::{DrumSlice, FadeEnd, MAX_SLICE_LEVEL};
use reel_dsp::two_tone::{Tone, first_kit};

const FIRST: [&str; 4] = ["pitch", "waveform", "envelope", "cross mod"];
const SECOND: [&str; 4] = ["pitch 2", "waveform 2", "envelope 2", "cutoff"];
const SLICE: [&str; 4] = ["pitch", "in", "out", "play mode"];
const SLICE_SHIFT: [&str; 4] = ["direction", "pan", "fade", "gain"];

fn names(p: &Panel) -> [String; 4] {
    View::of(&p.model).encoders.map(|e| e.name)
}

fn value(p: &Panel, i: usize) -> String {
    View::of(&p.model).encoders[i].value.clone()
}

fn hit(p: &mut Panel, key: i32) {
    p.model.act(Action::KeyDown { key, source: Source::Mouse, position: None });
    p.model.act(Action::KeyUp { source: Source::Mouse });
}

fn tap_shifted(p: &mut Panel, encoder: usize) {
    press(&mut p.model, Control::Shift);
    press(&mut p.model, Control::Encoder(encoder));
}

/// A drum kit of eight hits recorded through the panel.
fn drum_kit(tmp: &TempDir, host: &FakeHost) -> Panel {
    let hit = |i: usize| {
        let (k, n) = (i / 6_000, (i % 6_000) as f32);
        let x = 0.8 * (-n / (400.0 + 150.0 * k as f32)).exp() * (n * (0.04 + 0.03 * k as f32)).sin();
        [x, -0.6 * x]
    };
    host.0.borrow_mut().input_script = (0..48_000).map(hit).collect();
    let mut p = open(tmp, host);
    let m = &mut p.model;
    m.settings.set("input.device", Some("fake:mic"));
    press(m, Control::Mode(Mode::Drum));
    press(m, Control::Sample);
    m.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
    host.render(48_000);
    m.act(Action::KeyUp { source: Source::Mouse });
    assert!(m.status.starts_with("Recorded"), "{}", m.status);
    assert_eq!(m.sound().engine, Kind::Drums);
    p
}

fn slice(p: &Panel) -> DrumSlice {
    p.model.sound().slices[p.model.slice]
}

#[test]
fn the_encoders_turn_the_sound_of_the_key_last_hit_and_no_other() {
    let tmp = TempDir::new("tone-keys");
    let host = FakeHost::with(lists());
    let mut p = with_engine(&tmp, &host, Kind::TwoTone);
    assert_eq!(p.model.sound().tones, first_kit());
    assert_eq!(names(&p), FIRST.map(String::from));
    for (key, shift) in [(5, false), (9, true)] {
        hit(&mut p, key);
        let was = p.model.sound().tones;
        if shift {
            press(&mut p.model, Control::Shift);
            assert_eq!(names(&p), SECOND.map(String::from));
        }
        for encoder in 0..4 {
            p.model.act(Action::Turn { encoder, steps: -2 });
        }
        let now = p.model.sound().tones;
        for (k, (a, b)) in was.iter().zip(&now).enumerate() {
            assert_eq!(a != b, k == key as usize, "key {k} after turning key {key}");
        }
        let (a, b) = (was[key as usize], now[key as usize]);
        assert_eq!((a.main == b.main, a.shifted == b.shifted), (shift, !shift));
        let sent = host.0.borrow().sent.iter().rev().find_map(|c| match c {
            Command::Tone(k, t) => Some((*k as i32, *t)),
            _ => None,
        });
        assert_eq!(sent, Some((key, b)), "the instrument has it");
        if shift {
            press(&mut p.model, Control::Shift);
        }
    }
    assert!(View::of(&p.model).key.is_some_and(|(k, _)| k == 9));
}

#[test]
fn a_key_s_sound_copies_with_lift_and_drop() {
    let tmp = TempDir::new("tone-copy");
    let host = FakeHost::with(lists());
    let mut p = with_engine(&tmp, &host, Kind::TwoTone);
    press(&mut p.model, Control::Drop);
    assert!(p.model.status.contains("Nothing lifted yet"), "{}", p.model.status);
    assert_eq!(p.model.sound().tones, first_kit());
    hit(&mut p, 1);
    press(&mut p.model, Control::Lift);
    hit(&mut p, 7);
    press(&mut p.model, Control::Drop);
    let mut want = first_kit();
    want[7] = want[1];
    assert_eq!(p.model.sound().tones, want);
    assert!(coach_line(&p.model).contains("LIFT then DROP"), "{}", coach_line(&p.model));
}

#[test]
fn the_two_tone_values_are_shown_in_what_they_are_heard_as() {
    let tmp = TempDir::new("tone-words");
    let host = FakeHost::default();
    let mut p = with_engine(&tmp, &host, Kind::TwoTone);
    for (encoder, shown) in [
        (0, vec![(0, "E0 21 Hz"), (53, "A4 440 Hz"), (96, "E8 5.3 kHz")]),
        (1, vec![(0, "sine"), (1, "triangle"), (2, "saw"), (3, "square"), (4, "noise")]),
        (2, vec![(0, "off"), (50, "fall 3.00 s"), (100, "drop 60 ms")]),
        (3, vec![(0, "0"), (100, "100")]),
    ] {
        for (steps, want) in shown {
            set(&mut p, encoder, steps);
            assert_eq!(value(&p, encoder), want, "encoder {encoder}, {steps} steps up");
        }
    }
    press(&mut p.model, Control::Shift);
    for (steps, want) in [(0, "60 Hz"), (100, "18.0 kHz")] {
        set(&mut p, 3, steps);
        assert_eq!(value(&p, 3), want);
    }
}

#[cfg(not(feature = "release"))]
#[test]
fn the_two_tone_picture_moves_with_every_encoder_in_its_colour() {
    let tmp = TempDir::new("tone-picture");
    let host = FakeHost::default();
    let mut p = with_engine(&tmp, &host, Kind::TwoTone);
    for shift in [false, true] {
        if shift {
            p.model.act(Action::Press(Control::Shift));
        }
        let turns = [(20, 80), (1, 3), (20, 45), (30, 90)];
        for (encoder, (_, to)) in turns.into_iter().enumerate() {
            for (e, (from, _)) in turns.into_iter().enumerate() {
                set(&mut p, e, from);
            }
            let before = drawn_in(&mut p, WALK_SIZE, HUES[encoder]);
            set(&mut p, encoder, to);
            let after = drawn_in(&mut p, WALK_SIZE, HUES[encoder]);
            assert!(!after.is_empty() && before != after, "shift {shift}: encoder {encoder} moves nothing");
        }
    }
}

#[test]
fn the_drum_sampler_s_second_row_is_direction_pan_fade_and_gain() {
    let tmp = TempDir::new("slice-shift");
    let host = FakeHost::with(lists());
    let mut p = drum_kit(&tmp, &host);
    hit(&mut p, 2);
    assert_eq!(names(&p), SLICE.map(String::from));
    let others = p.model.sound().slices;
    press(&mut p.model, Control::Shift);
    assert_eq!(names(&p), SLICE_SHIFT.map(String::from));
    assert_eq!([0, 1, 2, 3].map(|i| value(&p, i)), ["forward", "middle", "off", "+0.0 dB"]);
    p.model.act(Action::Turn { encoder: 0, steps: 1 });
    p.model.act(Action::Turn { encoder: 1, steps: -25 });
    p.model.act(Action::Turn { encoder: 2, steps: 40 });
    p.model.act(Action::Turn { encoder: 3, steps: -12 });
    let s = slice(&p);
    assert!(s.reverse && (s.pan + 0.5).abs() < 1e-6 && (s.fade - 0.4).abs() < 0.01, "{s:?}");
    assert_eq!([0, 1, 2].map(|i| value(&p, i)), ["reverse", "left 50", "release 40 %"]);
    assert!(value(&p, 3).starts_with("-5."), "{}", value(&p, 3));
    set(&mut p, 3, 200);
    assert_eq!((value(&p, 3).as_str(), slice(&p).level), ("+12.0 dB", MAX_SLICE_LEVEL));
    set(&mut p, 3, 0);
    assert_eq!((value(&p, 3).as_str(), slice(&p).level), ("silent", 0.0));
    let now = p.model.sound().slices;
    assert!((0..24).all(|k| k == 2 || now[k] == others[k]), "the other keys stay");
}

#[test]
fn taps_with_shift_stack_the_channels_and_move_the_fade() {
    let tmp = TempDir::new("slice-taps");
    let host = FakeHost::with(lists());
    let mut p = drum_kit(&tmp, &host);
    hit(&mut p, 1);
    tap_shifted(&mut p, 1);
    assert!(slice(&p).stacked, "{}", p.model.status);
    assert!(p.model.status.contains("stacked in the middle"), "{}", p.model.status);
    assert!(View::of(&p.model).wave.unwrap().label.contains("stacked"));
    press(&mut p.model, Control::Encoder(1));
    assert!(!slice(&p).stacked, "SHIFT stays latched, and a second tap parts them");
    press(&mut p.model, Control::Encoder(2));
    assert_eq!(slice(&p).fade_end, FadeEnd::Attack);
    assert!(p.model.status.contains("attack"), "{}", p.model.status);
    press(&mut p.model, Control::Encoder(2));
    assert_eq!(slice(&p).fade_end, FadeEnd::Release);
    assert_eq!(p.model.zoom, None, "SHIFT never zooms");
    let sent = host.0.borrow().sent.iter().rev().find_map(|c| match c {
        Command::Slice(1, s) => Some(*s),
        _ => None,
    });
    assert_eq!(sent, Some(slice(&p)), "the instrument has the slice");
}

#[test]
fn a_tap_on_a_point_zooms_until_tapped_again_and_turns_it_finely() {
    let tmp = TempDir::new("slice-zoom");
    let host = FakeHost::with(lists());
    let mut p = drum_kit(&tmp, &host);
    hit(&mut p, 3);
    let span = |p: &Panel| {
        let w = View::of(&p.model).wave.unwrap().window;
        w.1 - w.0
    };
    for (encoder, point) in [(1usize, (|s: DrumSlice| s.start) as fn(DrumSlice) -> f32), (2, |s| s.end)] {
        let step = |p: &mut Panel| {
            let was = point(slice(p));
            p.model.act(Action::Turn { encoder, steps: -1 });
            was - point(slice(p))
        };
        let coarse = step(&mut p);
        assert_eq!(span(&p), 1.0);
        press(&mut p.model, Control::Encoder(encoder));
        assert_eq!(p.model.zoom, Some(encoder));
        assert!(span(&p) < 0.05 && coach_line(&p.model).contains("zoomed in"), "{}", coach_line(&p.model));
        let w = View::of(&p.model).wave.unwrap().window;
        assert!(w.0 <= point(slice(&p)) && w.1 >= point(slice(&p)), "the point is in view");
        let fine = step(&mut p);
        assert!((coarse / fine - 10.0).abs() < 0.2, "{coarse} then {fine}");
        press(&mut p.model, Control::Encoder(encoder));
        assert_eq!((p.model.zoom, span(&p)), (None, 1.0));
    }
}

#[test]
fn a_tap_on_the_pitch_tunes_in_cents_that_coarse_turns_keep() {
    let tmp = TempDir::new("slice-fine");
    let host = FakeHost::with(lists());
    let mut p = drum_kit(&tmp, &host);
    hit(&mut p, 0);
    press(&mut p.model, Control::Encoder(0));
    assert_eq!(names(&p)[0], "fine tune");
    assert_eq!(value(&p, 0), "+0 ct");
    p.model.act(Action::Turn { encoder: 0, steps: 23 });
    assert_eq!(value(&p, 0), "+23 ct");
    press(&mut p.model, Control::Encoder(0));
    assert_eq!((names(&p)[0].as_str(), value(&p, 0).as_str()), ("pitch", "+0 st +23"));
    p.model.act(Action::Turn { encoder: 0, steps: 5 });
    assert!((slice(&p).semis - 5.23).abs() < 1e-3, "{}", slice(&p).semis);
    press(&mut p.model, Control::Encoder(0));
    for (steps, want) in [(200, 5.495), (-200, 4.505)] {
        p.model.act(Action::Turn { encoder: 0, steps });
        assert!((slice(&p).semis - want).abs() < 1e-3, "the semitone stays: {}", slice(&p).semis);
    }
}

#[test]
fn every_drum_screen_fits_at_every_size_in_both_looks() {
    let looks: &[(&str, Skin)] = if cfg!(feature = "release") {
        &[("studio", Skin::Studio)]
    } else {
        &[("device", Skin::Device), ("studio", Skin::Studio)]
    };
    for (look, skin) in looks {
        for engine in ["tone", "slice"] {
            let tmp = TempDir::new("drum-sizes");
            let host = FakeHost::with(lists());
            let mut p = if engine == "tone" { with_engine(&tmp, &host, Kind::TwoTone) } else { drum_kit(&tmp, &host) };
            p.model.settings.set("panel.skin", (*skin == Skin::Studio).then_some("studio"));
            hit(&mut p, 2);
            let rows = if engine == "tone" { [FIRST, SECOND] } else { [SLICE, SLICE_SHIFT] };
            for (shift, want) in [false, true].into_iter().zip(rows) {
                if shift {
                    press(&mut p.model, Control::Shift);
                    if engine == "slice" {
                        p.model.act(Action::Turn { encoder: 2, steps: 45 });
                    }
                }
                for (size_name, size) in SIZES {
                    let name = format!("{engine}{}-{look}-{size_name}", if shift { "-shift" } else { "" });
                    let (texts, _) = shot(&mut p, size, vec![], png_dir("drums").as_deref(), &name);
                    assert_fits(&texts, &name);
                    for n in want {
                        assert!(texts.iter().any(|t| t.text.starts_with(n)), "{name}: {n} is named");
                    }
                }
            }
            for shift in [true, false] {
                for step in 0..=20 {
                    (0..4).for_each(|e| set(&mut p, e, step * 5));
                    let (texts, _) = shot(&mut p, SIZES[2].1, vec![], None, "");
                    assert_fits(&texts, &format!("{engine} {shift} {look} with every value at {}", step * 5));
                }
                press(&mut p.model, Control::Shift);
            }
        }
    }
}

#[test]
fn the_tones_are_made_and_turned_within_their_ranges() {
    let tmp = TempDir::new("tone-ranges");
    let host = FakeHost::default();
    let mut p = with_engine(&tmp, &host, Kind::TwoTone);
    for shift in [false, true] {
        if shift {
            press(&mut p.model, Control::Shift);
        }
        for encoder in 0..4 {
            for steps in [-500, 500] {
                p.model.act(Action::Turn { encoder, steps });
                let Tone { main, shifted } = p.model.sound().tones[0];
                assert!(main.iter().chain(&shifted).all(|v| (0.0..=1.0).contains(v)), "{main:?} {shifted:?}");
            }
        }
    }
}
