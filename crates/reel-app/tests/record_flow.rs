//! Recording onto the tape as a newcomer does it, through the window's own passes with the
//! tape's workers on their own threads: by mouse, by touch and by the computer's keys, in both
//! layouts. Each case is judged by what is on the display and what ends up on the tape.

mod common;
mod glue;

use egui::{Key, Rect};
use glue::*;
use reel_app::panel::record::Tone;
use reel_app::panel::{Control, Light, Mode, Skin};
use reel_app::ui::render::Canvas;

const PNG: &str = "record-flow";

type Step = Box<dyn Fn(&mut Glue)>;

#[derive(Clone, Copy, Debug)]
enum Via {
    Mouse,
    Touch,
    Keys,
}

const ALL: [Via; 3] = [Via::Mouse, Via::Touch, Via::Keys];

fn fresh(tag: &str, skin: Skin) -> Glue {
    let mut g = Glue::threaded(tag);
    g.skin(skin);
    g
}

fn press(g: &mut Glue, via: Via, c: Control) {
    let key = match c {
        Control::Rec => Some(Key::R),
        Control::Play => Some(Key::Space),
        Control::Mode(Mode::Tape) => Some(Key::F7),
        _ => None,
    };
    match (via, key) {
        (Via::Keys, Some(k)) => g.tap_key(k),
        (Via::Touch, _) => g.tap_control(c),
        _ => g.press(c),
    }
}

fn notes(g: &mut Glue, via: Via, secs: f64) {
    let at = g.key_at(0);
    match via {
        Via::Mouse => g.mouse_down(at),
        Via::Touch => g.finger_down(2, at),
        Via::Keys => g.key_down(Key::A),
    }
    g.seconds(secs);
    match via {
        Via::Mouse => g.mouse_up(at),
        Via::Touch => g.finger_up(2, at),
        Via::Keys => g.key_up(Key::A),
    }
    g.seconds(0.2);
}

/// The loudest sample on every take of the tape, read back from the tape itself.
fn on_tape(g: &Glue) -> f32 {
    let t = &g.app.panel.model.tape.tape;
    let mut peak = 0f32;
    for tr in 0..4 {
        for k in &t.tracks[tr].takes {
            for p in (k.start..k.end()).step_by(5) {
                let f = t.frame_at(tr, p);
                peak = peak.max(f[0].abs()).max(f[1].abs());
            }
        }
    }
    peak
}

fn banner(g: &Glue) -> (String, String, Tone, bool) {
    let b = g.view().banner.unwrap_or_else(|| panic!("no banner; status {}", g.status()));
    (b.title, b.sub, b.tone, b.big)
}

fn title(g: &Glue) -> String {
    g.view().banner.map(|b| b.title).unwrap_or_default()
}

fn count(c: &Canvas, r: Rect, want: impl Fn([u8; 3]) -> bool) -> usize {
    let (x0, y0) = (r.left().max(0.0) as usize, r.top().max(0.0) as usize);
    let (x1, y1) = ((r.right() as usize).min(c.width), (r.bottom() as usize).min(c.height));
    (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|(x, y)| want(c.rgb(*x, *y))).count()
}

fn amber(p: [u8; 3]) -> bool {
    p[0] > 235 && (180..215).contains(&p[1]) && p[2] < 90
}

fn red(p: [u8; 3]) -> bool {
    p[0] > 200 && p[1] < 80 && p[2] < 70
}

fn pulse(p: [u8; 3]) -> bool {
    p[0] > 200 && (120..205).contains(&p[1]) && p[2] < 110 && p[0] as i32 - p[2] as i32 > 120
}

/// Where the tape's notices are drawn: above the panel in the hardware layout, on the display
/// otherwise.
fn notice_area(l: &reel_app::ui::Layout) -> Rect {
    if l.grid() { l.notice } else { l.display }
}

fn control_rect(l: &reel_app::ui::Layout, c: Control) -> Rect {
    l.controls().into_iter().find(|(k, _)| *k == c).map(|(_, r)| r).unwrap()
}

/// Draws the state at both sizes, writes the pictures, and checks the banner and the pulse.
fn pictures(g: &mut Glue, name: &str, banner: Option<fn([u8; 3]) -> bool>, pulsing: &[Control]) {
    for (size_name, size) in [("1280x800", [1280.0, 800.0]), ("800x480", [800.0, 480.0])] {
        let skin = g.app.panel.model.skin().id();
        let (c, l) = g.picture(size, PNG, &format!("{skin}-{name}-{size_name}"));
        if let Some(colour) = banner {
            let n = count(&c, notice_area(&l), colour);
            assert!(n > 200, "{name} {skin} {size_name}: the banner is drawn ({n} pixels)");
        }
        for k in pulsing {
            let n = count(&c, control_rect(&l, *k).expand(9.0), pulse);
            assert!(n > 20, "{name} {skin} {size_name}: {k:?} pulses ({n} pixels)");
        }
    }
    g.idle(1);
}

#[test]
fn rec_then_play_records_by_mouse_touch_and_keys_in_both_layouts() {
    for &skin in Skin::ALL {
        for via in ALL {
            let what = format!("{skin:?} {via:?}");
            let mut g = fresh("rf-basic", skin);
            press(&mut g, via, Control::Rec);
            let (t, sub, tone, big) = banner(&g);
            assert!(t.starts_with("ARMED - TRACK 1") && sub.contains("PLAY") && tone == Tone::Armed && big, "{what}");
            assert!(
                reel_app::panel::coach_line(&g.app.panel.model).contains("armed"),
                "{what}: {}",
                reel_app::panel::coach_line(&g.app.panel.model)
            );
            assert_eq!(g.view().light(Control::Rec), Light::Armed, "{what}");
            assert!(g.view().pulse.contains(&Control::Play), "{what}: PLAY is the next step");
            if matches!(via, Via::Mouse) {
                pictures(&mut g, "1-armed", Some(amber), &[Control::Play]);
            }
            press(&mut g, via, Control::Play);
            assert!(title(&g).parse::<u32>().is_ok(), "{what}: the count shows: {}", title(&g));
            if matches!(via, Via::Mouse) {
                pictures(&mut g, "2-count-in", Some(amber), &[]);
            }
            g.seconds(2.2);
            assert_eq!(g.app.panel.model.tape.live.recording, Some(0), "{what}: {}", g.status());
            assert!(title(&g).starts_with("REC  TRACK 1"), "{what}: {}", title(&g));
            notes(&mut g, via, 0.6);
            if matches!(via, Via::Mouse) {
                pictures(&mut g, "3-recording", Some(red), &[Control::Stop]);
            }
            press(&mut g, via, Control::Stop);
            g.seconds(0.5);
            let (t, sub, _, big) = banner(&g);
            assert!(t.starts_with("RECORDED 0:") && big, "{what}: {t}");
            assert!(
                sub.contains("on track 1") && sub.contains("PLAY plays it") && sub.contains("undo"),
                "{what}: {sub}"
            );
            if matches!(via, Via::Mouse) {
                pictures(&mut g, "4-recorded", None, &[]);
            }
            assert!(on_tape(&g) > 0.02, "{what}: the notes are on the tape");
        }
    }
}

#[test]
fn in_tape_mode_the_take_grows_on_its_lane_while_recording() {
    for &skin in Skin::ALL {
        let mut g = fresh("rf-lane", skin);
        g.press(Control::Mode(Mode::Tape));
        g.press(Control::Rec);
        g.press(Control::Play);
        g.seconds(2.2);
        g.key_down(Key::A);
        g.seconds(0.5);
        let a = g.view().tape.unwrap().growing.expect("the take is drawn while it records");
        g.seconds(0.8);
        let b = g.view().tape.unwrap().growing.unwrap();
        assert!(a.0 == 0 && b.2 > a.2 + 0.01, "{skin:?}: it grows: {a:?} then {b:?}");
        let (c, l) = g.picture([1280.0, 800.0], PNG, &format!("{}-5-lane-growing-1280x800", skin.id()));
        if l.grid() {
            assert!(count(&c, l.lanes(), red) > 20, "{skin:?}: the growing take is drawn on its lane");
            assert!(count(&c, l.notice, red) > 200, "{skin:?}: the REC notice is drawn above the panel");
        } else {
            assert!(count(&c, l.display, red) > 200, "{skin:?}: the growing take is drawn");
        }
        g.picture([800.0, 480.0], PNG, &format!("{}-5-lane-growing-800x480", skin.id()));
        g.key_up(Key::A);
        g.press(Control::Stop);
        g.seconds(0.5);
        assert!(g.view().tape.unwrap().growing.is_none());
        assert_eq!(g.app.panel.model.tape.tape.tracks[0].takes.len(), 1);
    }
}

#[test]
fn a_take_made_on_the_synth_screen_is_found_from_the_start_and_plays_back() {
    for &skin in Skin::ALL {
        let mut g = fresh("rf-back", skin);
        g.press(Control::Rec);
        g.press(Control::Play);
        g.seconds(2.2);
        notes(&mut g, Via::Mouse, 0.8);
        g.press(Control::Stop);
        for _ in 0..50 {
            if g.view().banner.is_some_and(|b| b.title.starts_with("RECORDED")) {
                break;
            }
            g.seconds(0.1);
        }
        assert_eq!(g.app.panel.model.mode, Mode::Synth);
        assert!(banner(&g).1.contains("TAPE then <<"), "{:?}", banner(&g));
        g.press(Control::OctaveDown);
        assert_eq!(
            g.app.panel.model.octave, -1,
            "{skin:?}: on the synth screen the arrow is the octave, as on the hardware"
        );
        g.press(Control::OctaveUp);
        let stop = g.control(Control::Stop);
        let left = g.control(Control::OctaveDown);
        g.finger_down(1, stop);
        g.finger_down(2, left);
        g.finger_up(2, left);
        g.finger_up(1, stop);
        assert!(
            g.app.panel.model.tape.live.head < 100.0,
            "{skin:?}: STOP held with << goes to the start: {}",
            g.status()
        );
        assert_eq!(g.app.panel.model.octave, 0, "the octave stays");
        g.tap_control(Control::Play);
        let heard = g.listen(0.8);
        assert!(rms(&heard) > 0.005, "{skin:?}: the take plays back: {} {}", rms(&heard), g.status());
        g.press(Control::Stop);
        g.press(Control::Mode(Mode::Tape));
        g.press(Control::OctaveDown);
        assert!(g.app.panel.model.tape.live.head < 100.0, "{skin:?}: TAPE then << goes to the start");

        let mut g = fresh("rf-back-ease", skin);
        g.app.panel.model.settings.set(reel_app::panel::ease::ALL[reel_app::panel::ease::STOP_ARROWS].key, Some("on"));
        g.press(Control::Rec);
        g.press(Control::Play);
        g.seconds(2.2);
        notes(&mut g, Via::Mouse, 0.8);
        g.press(Control::Stop);
        g.seconds(0.4);
        assert!(banner(&g).1.contains("STOP then <<"), "{:?}", banner(&g));
        g.press(Control::Stop);
        g.press(Control::OctaveDown);
        assert!(g.app.panel.model.tape.live.head < 100.0, "{skin:?}: with the setting, STOP then << jumps");
        assert_eq!(g.app.panel.model.octave, 0);
        g.press(Control::Stop);
        g.seconds(4.0);
        g.press(Control::OctaveDown);
        assert_eq!(g.app.panel.model.octave, -1, "a while after STOP the arrows shift octaves again");
    }
}

#[test]
fn rec_held_with_play_records_at_once_as_on_the_hardware() {
    for &skin in Skin::ALL {
        for via in [Via::Keys, Via::Touch, Via::Mouse] {
            let what = format!("{skin:?} {via:?}");
            let mut g = fresh("rf-held", skin);
            let rec = g.control(Control::Rec);
            match via {
                Via::Keys => {
                    g.key_down(Key::R);
                    g.tap_key(Key::Space);
                    g.key_up(Key::R);
                }
                Via::Touch => {
                    g.finger_down(1, rec);
                    let play = g.control(Control::Play);
                    g.finger_down(3, play);
                    g.finger_up(3, play);
                    g.finger_up(1, rec);
                }
                Via::Mouse => {
                    g.press(Control::Rec);
                    g.press(Control::Play);
                }
            }
            g.idle(2);
            let recording = g.app.panel.model.tape.live.recording;
            match via {
                Via::Mouse => assert_eq!(recording, None, "{what}: tapped REC then PLAY counts in"),
                _ => assert_eq!(recording, Some(0), "{what}: no count-in: {}", g.status()),
            }
            g.seconds(2.2);
            notes(&mut g, via, 0.5);
            press(&mut g, via, Control::Stop);
            g.seconds(0.5);
            assert!(on_tape(&g) > 0.02, "{what}");
        }
    }
}

#[test]
fn rec_held_and_a_key_records_from_that_note() {
    for &skin in Skin::ALL {
        for via in [Via::Keys, Via::Touch] {
            let what = format!("{skin:?} {via:?}");
            let mut g = fresh("rf-held-key", skin);
            let rec = g.control(Control::Rec);
            match via {
                Via::Keys => g.key_down(Key::R),
                _ => g.finger_down(1, rec),
            }
            g.idle(2);
            assert_eq!(g.app.panel.model.tape.live.recording, None, "{what}: REC alone arms");
            notes(&mut g, via, 0.5);
            assert_eq!(g.app.panel.model.tape.live.recording, Some(0), "{what}: the note started it");
            match via {
                Via::Keys => g.key_up(Key::R),
                _ => g.finger_up(1, rec),
            }
            press(&mut g, via, Control::Stop);
            g.seconds(0.5);
            let t = &g.app.panel.model.tape.tape.tracks[0].takes;
            assert_eq!(t.len(), 1, "{what}");
            assert!(t[0].start < 4_000 && on_tape(&g) > 0.02, "{what}: from the note on: {:?}", t[0]);
        }
    }
}

#[test]
fn rec_twice_records_after_the_count_in_unless_its_setting_is_off() {
    for &skin in Skin::ALL {
        let mut g = fresh("rf-twice", skin);
        g.press(Control::Rec);
        g.press(Control::Rec);
        assert_eq!(g.app.panel.model.tape.live.state, reel_tape::live::COUNT_IN, "{skin:?}: {}", g.status());
        g.seconds(2.2);
        assert_eq!(g.app.panel.model.tape.live.recording, Some(0));
        g.press(Control::Stop);
        g.app.panel.model.settings.set("ease.rec_again", Some("off"));
        g.seconds(0.5);
        g.press(Control::Rec);
        g.press(Control::Rec);
        assert_eq!(g.app.panel.model.tape.live.armed, None, "off: REC again disarms: {}", g.status());
        assert_eq!(title(&g), "DISARMED");
    }
}

#[test]
fn play_then_rec_says_not_recording_then_punches_in_and_out() {
    for &skin in Skin::ALL {
        let mut g = fresh("rf-punch", skin);
        g.press(Control::Play);
        let (t, sub, ..) = banner(&g);
        assert_eq!(t, "PLAYING", "{skin:?}");
        g.seconds(2.0);
        let (t, sub2, ..) = banner(&g);
        assert!(t == "PLAYING - NOT RECORDING" && sub2.contains("REC records"), "{t} {sub} {sub2}");
        notes(&mut g, Via::Mouse, 0.2);
        let coach = reel_app::panel::coach_line(&g.app.panel.model);
        assert!(coach.contains("not recording"), "{coach}");
        pictures(&mut g, "6-playing-not-recording", None, &[]);
        g.press(Control::Rec);
        assert_eq!(g.app.panel.model.tape.live.recording, Some(0), "REC while playing records at once");
        assert!(title(&g).starts_with("REC  TRACK 1"));
        notes(&mut g, Via::Mouse, 0.5);
        g.press(Control::Rec);
        g.seconds(0.3);
        assert_eq!(g.app.panel.model.tape.live.recording, None, "REC again ends it");
        assert!(g.app.panel.model.tape.live.rolling(), "and the tape plays on");
        g.press(Control::Stop);
        g.seconds(0.4);
        assert!(on_tape(&g) > 0.02);
    }
}

#[test]
fn rolling_without_a_track_armed_says_nothing_was_recorded() {
    for &skin in Skin::ALL {
        let mut g = fresh("rf-unarmed", skin);
        g.press(Control::Play);
        notes(&mut g, Via::Mouse, 0.5);
        g.press(Control::Stop);
        let (t, sub, tone, big) = banner(&g);
        assert!(t == "NOTHING RECORDED" && sub.contains("no track was armed") && tone == Tone::Warn && big, "{t}");
        pictures(&mut g, "7-nothing-recorded-unarmed", None, &[]);
        assert!(g.app.panel.model.tape.tape.tracks.iter().all(|t| t.takes.is_empty()));
    }
}

#[test]
fn a_key_while_armed_starts_recording_only_with_its_setting_on() {
    let mut g = fresh("rf-note-starts", Skin::DEFAULT);
    g.press(Control::Rec);
    notes(&mut g, Via::Mouse, 0.3);
    assert_eq!(g.app.panel.model.tape.live.recording, None, "off by default: a key only plays");
    g.app.panel.model.settings.set("ease.note_starts", Some("on"));
    notes(&mut g, Via::Mouse, 0.5);
    assert_eq!(g.app.panel.model.tape.live.recording, Some(0), "on: the key starts recording");
    g.press(Control::Stop);
    g.seconds(0.5);
    assert!(on_tape(&g) > 0.02);
}

#[test]
fn the_input_key_does_not_leave_the_keys_silent() {
    for &skin in Skin::ALL {
        let mut g = fresh("rf-input", skin);
        let engine = g.app.panel.model.sound().engine;
        g.press(Control::Sample);
        assert!(g.app.panel.model.sampling.is_some());
        g.press(Control::Sample);
        assert_eq!(g.app.panel.model.sound().engine, engine, "{skin:?}: {}", g.status());
        g.press(Control::Sample);
        g.press(Control::Mode(Mode::Tape));
        assert!(g.app.panel.model.sampling.is_none(), "another mode leaves the input screen");
        assert_eq!(g.app.panel.model.sound().engine, engine);
        g.press(Control::Rec);
        g.press(Control::Play);
        g.seconds(2.2);
        notes(&mut g, Via::Mouse, 0.5);
        g.press(Control::Stop);
        g.seconds(0.5);
        assert!(on_tape(&g) > 0.02, "{skin:?}: {}", g.status());
    }
}

#[test]
fn an_empty_sampler_level_zero_and_no_output_say_why() {
    let mut g = fresh("rf-why", Skin::DEFAULT);
    g.press(Control::Mode(Mode::Tape));
    for _ in 0..60 {
        g.tap_key(Key::Period);
    }
    g.press(Control::Rec);
    g.press(Control::Play);
    g.seconds(2.2);
    notes(&mut g, Via::Mouse, 0.4);
    g.press(Control::Stop);
    g.seconds(0.5);
    let (t, sub, tone, _) = banner(&g);
    assert!(t.contains("ONLY SILENCE") && sub.contains("record level is 0") && tone == Tone::Warn, "{t}: {sub}");
    pictures(&mut g, "8-silence-level-zero", None, &[]);

    let mut g = fresh("rf-why-sampler", Skin::DEFAULT);
    let i = g.app.panel.model.bank().selected();
    g.app.panel.model.sounds.synth.swap_engine(i, reel_dsp::Kind::Sampler).unwrap();
    g.press(Control::Sound(0));
    g.press(Control::Rec);
    g.press(Control::Play);
    g.seconds(2.2);
    notes(&mut g, Via::Mouse, 0.4);
    g.press(Control::Stop);
    g.seconds(0.5);
    let (_, sub, ..) = banner(&g);
    assert!(sub.contains("sampler with nothing sampled"), "{sub}");

    let host = reel_app::host::FakeHost::with(reel_app::host::DeviceLists::default());
    host.0.borrow_mut().threaded = true;
    let mut g = Glue::with("rf-why-output", host, [1280.0, 800.0]);
    g.press(Control::Rec);
    let (t, sub, ..) = banner(&g);
    assert!(t == "NO SOUND OUTPUT" && sub.contains("Settings"), "{t}: {sub}");
    pictures(&mut g, "9-no-output", None, &[]);
}

#[test]
fn midi_notes_are_recorded() {
    let mut g = fresh("rf-midi", Skin::DEFAULT);
    g.host.0.borrow_mut().midi_open = Some("fake-midi-1".into());
    g.press(Control::Rec);
    g.press(Control::Play);
    g.seconds(2.2);
    g.host.midi_in(reel_audio::MidiEvent::NoteOn { channel: 0, note: 64, velocity: 100 });
    g.seconds(0.5);
    g.host.midi_in(reel_audio::MidiEvent::NoteOff { channel: 0, note: 64 });
    g.press(Control::Stop);
    g.seconds(0.5);
    assert!(on_tape(&g) > 0.02, "{}", g.status());
}

#[test]
fn the_armed_track_survives_changing_screens_and_follows_the_track_keys() {
    for &skin in Skin::ALL {
        let mut g = fresh("rf-screens", skin);
        g.press(Control::Rec);
        g.press(Control::Mode(Mode::Tape));
        assert_eq!(g.app.panel.model.tape.live.armed.map(|a| a.0), Some(0));
        g.press(Control::T(1));
        g.idle(2);
        assert_eq!(g.app.panel.model.tape.live.armed.map(|a| a.0), Some(1), "{skin:?}");
        assert!(title(&g).starts_with("ARMED - TRACK 2"));
        g.press(Control::Mode(Mode::Mixer));
        g.press(Control::Play);
        g.seconds(2.2);
        assert_eq!(g.app.panel.model.tape.live.recording, Some(1));
        g.press(Control::Stop);
    }
}

#[test]
fn a_shift_left_on_before_rec_or_play_still_records_and_says_which_way() {
    for &skin in Skin::ALL {
        let mut g = fresh("rf-shift", skin);
        g.press(Control::Shift);
        g.press(Control::Rec);
        assert!(!g.app.panel.model.shift(), "{skin:?}: REC uses up the SHIFT");
        g.press(Control::Play);
        g.seconds(2.2);
        assert_eq!(g.app.panel.model.tape.live.recording, Some(0), "{skin:?}");
        assert!(!g.app.panel.model.tape.live.reverse, "{skin:?}");
        notes(&mut g, Via::Mouse, 0.4);
        g.press(Control::Stop);
        g.seconds(0.5);
        assert!(on_tape(&g) > 0.02, "{skin:?}");

        let mut g = fresh("rf-shift-play", skin);
        g.press(Control::Mode(Mode::Tape));
        g.press(Control::Play);
        g.seconds(4.0);
        g.press(Control::Stop);
        g.seconds(0.2);
        g.press(Control::Rec);
        g.press(Control::Shift);
        g.press(Control::Play);
        assert!(banner(&g).1.contains("backwards"), "{skin:?}: {:?}", banner(&g));
        g.seconds(2.2);
        notes(&mut g, Via::Mouse, 0.4);
        assert_eq!(g.app.panel.model.tape.live.recording, Some(0), "{skin:?}");
        assert!(banner(&g).1.contains("backwards"), "{skin:?}: {:?}", banner(&g));
        g.press(Control::Stop);
        g.seconds(0.5);
        assert!(on_tape(&g) > 0.02, "{skin:?}");
    }
}

#[test]
fn every_tape_press_says_what_it_did_on_the_display() {
    for &skin in Skin::ALL {
        let mut g = fresh("rf-confirm", skin);
        g.press(Control::Mode(Mode::Tape));
        g.press(Control::Rec);
        g.press(Control::Play);
        g.seconds(2.2);
        notes(&mut g, Via::Mouse, 1.0);
        g.press(Control::Stop);
        g.seconds(0.4);
        let steps: Vec<(&str, Step)> = vec![
            ("AT THE START", Box::new(|g: &mut Glue| g.press(Control::OctaveDown))),
            ("PLAYING", Box::new(|g: &mut Glue| g.press(Control::Play))),
            ("LOOP IN", Box::new(|g: &mut Glue| g.press(Control::Sound(0)))),
            (
                "LOOP OUT",
                Box::new(|g: &mut Glue| {
                    g.seconds(0.6);
                    g.press(Control::Sound(1))
                }),
            ),
            ("LOOP ON", Box::new(|g: &mut Glue| g.press(Control::Sound(2)))),
            ("LOOP OFF", Box::new(|g: &mut Glue| g.press(Control::Sound(2)))),
            ("STOPPED", Box::new(|g: &mut Glue| g.press(Control::Stop))),
            ("SPEED", Box::new(|g: &mut Glue| g.tap_key(Key::Comma))),
            ("TRACK 2", Box::new(|g: &mut Glue| g.press(Control::T(1)))),
            ("TRACK 1", Box::new(|g: &mut Glue| g.press(Control::T(0)))),
            ("SPLIT", Box::new(|g: &mut Glue| g.press(Control::Split))),
            ("LIFTED", Box::new(|g: &mut Glue| g.press(Control::Lift))),
            ("DROPPED", Box::new(|g: &mut Glue| g.press(Control::Drop))),
            ("UNDONE", Box::new(|g: &mut Glue| ctrl_z(g, false))),
            ("REDONE", Box::new(|g: &mut Glue| ctrl_z(g, true))),
        ];
        for (want, step) in steps {
            step(&mut g);
            let t = title(&g);
            assert!(t.starts_with(want), "{skin:?}: {want}: the display says {t:?}; {}", g.status());
            assert!(!g.view().banner.unwrap().sub.is_empty());
        }
        pictures(&mut g, "10-confirm-redone", None, &[]);
        g.seconds(2.0);
        assert!(g.view().banner.is_none(), "a confirmation goes after a moment");
    }
}

fn ctrl_z(g: &mut Glue, redo: bool) {
    let mods = if redo { egui::Modifiers::COMMAND | egui::Modifiers::SHIFT } else { egui::Modifiers::COMMAND };
    g.hold_mods(mods);
    g.tap_key(Key::Z);
    g.hold_mods(egui::Modifiers::NONE);
}
