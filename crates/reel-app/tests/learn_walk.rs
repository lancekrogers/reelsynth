//! Every lesson walked as a newcomer walks it, through the window, by mouse and by touch, in
//! both layouts and at both sizes: each step's controls are outlined on screen, each step
//! completes from what the hand did, sound reaches the practice tape where a step records,
//! and the newcomer's own tape and settings are as they were when the lesson ends.

mod common;
mod glue;

use egui::{Pos2, Rect, TouchPhase, vec2};
use glue::*;
use reel_app::host::FakeHost;
use reel_app::panel::learn::{self, CONFIRM, LESSONS};
use reel_app::panel::{Control, Mode, Skin};
use reel_app::ui::render::Canvas;

const PNG: &str = "learn";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hand {
    Mouse,
    Touch,
}

#[derive(Clone, Copy, PartialEq)]
enum Do {
    C(Control),
    Turn(usize, i32),
    /// Turns blue a step at a time until the head is inside a take on track 1.
    IntoTake,
    Notes(usize),
    Wait(f64),
    Row(&'static str),
}

use Do::*;

const REC_TAKE: &[Do] = &[C(Control::Rec), C(Control::Play), Wait(2.4), Notes(6), C(Control::Stop), Wait(0.6)];
const TO_START: &[Do] = &[C(Control::Stop), C(Control::OctaveDown)];

fn script(lesson: usize) -> Vec<&'static [Do]> {
    match lesson {
        0 => vec![
            &[C(Control::Mode(Mode::Synth))],
            &[Notes(3)],
            &[Turn(0, 3)],
            &[Turn(1, 3), Turn(2, 3), Turn(3, 3)],
            &[C(Control::T(1)), Turn(0, 3)],
        ],
        1 => vec![
            &[C(Control::Sound(1))],
            &[C(Control::Shift), C(Control::Sound(2))],
            &[Turn(0, 1), C(Control::Sound(2))],
            &[C(Control::Shift), C(Control::T(0))],
            &[Turn(0, 1), C(Control::T(0))],
            &[Notes(2)],
        ],
        2 => vec![
            &[C(Control::Mode(Mode::Tape))],
            &[C(Control::T(0))],
            &[C(Control::Rec)],
            &[C(Control::Play), Wait(2.4), Notes(4)],
            &[C(Control::Stop), Wait(0.6)],
            TO_START,
            &[C(Control::Play)],
        ],
        3 => vec![
            REC_TAKE,
            TO_START,
            &[C(Control::T(1))],
            &[C(Control::Rec), C(Control::Play), Wait(2.4), Notes(4)],
            &[C(Control::Stop), Wait(0.6)],
        ],
        4 => vec![
            REC_TAKE,
            TO_START,
            &[C(Control::Play)],
            &[Turn(2, 2)],
            &[C(Control::Sound(4))],
            &[C(Control::Sound(4))],
            &[C(Control::Sound(0)), Wait(0.5), C(Control::Sound(1))],
            &[C(Control::Sound(2))],
            &[C(Control::Stop)],
        ],
        5 => vec![
            REC_TAKE,
            TO_START,
            &[IntoTake],
            &[C(Control::Split)],
            &[C(Control::Lift)],
            &[Turn(0, 4), C(Control::Drop)],
            &[C(Control::Mode(Mode::Tape)), C(Control::OctaveDown)],
        ],
        6 => vec![
            REC_TAKE,
            TO_START,
            &[C(Control::Mode(Mode::Mixer))],
            &[C(Control::Play), Turn(0, -3)],
            &[C(Control::Shift), C(Control::T(0))],
            &[C(Control::Shift), C(Control::T(0))],
            &[C(Control::T(3)), Turn(2, 3)],
            &[C(Control::Stop)],
        ],
        _ => vec![
            REC_TAKE,
            TO_START,
            &[C(Control::Output)],
            &[Row("Record mixdown 1")],
            &[C(Control::Play)],
            &[Wait(1.0), C(Control::Output), Row("Stop recording mixdown 1"), Wait(0.5)],
            &[Row("Export mixdown 1 as a WAV file"), Row("Export here")],
        ],
    }
}

fn glue(tag: &str, skin: Skin, size: [f32; 2]) -> Glue {
    let mut g = Glue::with(tag, FakeHost::with(common::lists()), size);
    g.app.panel.model.learn.practice = Some(g.tmp.0.join("practice"));
    g.skin(skin);
    g
}

fn touch_drag(g: &mut Glue, p: Pos2, dy: f32) {
    g.finger_down(3, p);
    for i in 1..=8 {
        g.frame(vec![finger(3, TouchPhase::Move, p - vec2(0.0, dy * i as f32 / 8.0))]);
    }
    g.finger_up(3, p - vec2(0.0, dy));
    g.idle(1);
}

fn press(g: &mut Glue, hand: Hand, c: Control) {
    if c == Control::Output && g.layout().output.width() <= 0.0 {
        press(g, hand, Control::Menu);
        row(g, hand, "Mixdowns");
        return;
    }
    match hand {
        Hand::Mouse => g.press(c),
        Hand::Touch => g.tap_control(c),
    }
}

fn row(g: &mut Glue, hand: Hand, label: &str) {
    if hand == Hand::Mouse {
        g.row(label);
        return;
    }
    let v = g.view();
    let list = v.list.as_ref().expect("a list is open");
    let i = list.rows.iter().position(|r| r.label.contains(label)).unwrap_or_else(|| panic!("no row {label:?}"));
    let r = reel_app::ui::row_on_screen(&g.layout(), list, g.app.panel.input.list_scroll, i).expect("row shows");
    g.tap(r.center());
}

fn turn(g: &mut Glue, hand: Hand, i: usize, steps: i32) {
    match hand {
        Hand::Mouse => g.turn_drag(i, steps),
        Hand::Touch => {
            let d = steps as f32 * reel_app::ui::DRAG_STEP + steps.signum() as f32 * 2.0;
            touch_drag(g, g.encoder(i), d);
        }
    }
}

fn notes(g: &mut Glue, hand: Hand, n: usize) {
    for k in 0..n {
        let at = g.key_at([0, 4, 7, 12][k % 4]);
        match hand {
            Hand::Mouse => g.mouse_down(at),
            Hand::Touch => g.finger_down(2, at),
        }
        g.seconds(0.25);
        match hand {
            Hand::Mouse => g.mouse_up(at),
            Hand::Touch => g.finger_up(2, at),
        }
        g.seconds(0.1);
    }
}

fn inside_take(g: &Glue) -> bool {
    let m = &g.app.panel.model;
    let h = m.tape.live.head as i64;
    m.tape.tape.tracks[0].takes.iter().any(|t| t.start + 2000 < h && h + 2000 < t.end())
}

fn act(g: &mut Glue, hand: Hand, d: Do) {
    match d {
        C(c) => press(g, hand, c),
        Turn(i, s) => turn(g, hand, i, s),
        IntoTake => {
            for _ in 0..40 {
                if inside_take(g) {
                    return;
                }
                turn(g, hand, 0, 1);
            }
            panic!("the head never came inside the take");
        }
        Notes(n) => notes(g, hand, n),
        Wait(s) => g.seconds(s),
        Row(label) => row(g, hand, label),
    }
}

fn pulse(p: [u8; 3]) -> bool {
    p[0] > 200 && (120..205).contains(&p[1]) && p[2] < 110 && p[0] as i32 - p[2] as i32 > 120
}

fn count(c: &Canvas, r: Rect, want: impl Fn([u8; 3]) -> bool) -> usize {
    let (x0, y0) = (r.left().max(0.0) as usize, r.top().max(0.0) as usize);
    let (x1, y1) = ((r.right() as usize).min(c.width), (r.bottom() as usize).min(c.height));
    (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|(x, y)| want(c.rgb(*x, *y))).count()
}

fn rect_of(l: &reel_app::ui::Layout, c: Control) -> Option<Rect> {
    match c {
        Control::Encoder(i) => Some(l.encoders[i]),
        _ => l.controls().into_iter().find(|(k, _)| *k == c).map(|(_, r)| r),
    }
}

/// The step drawn at both sizes: its sentence on the coach line, its controls outlined.
fn pictures(g: &mut Glue, name: &str, hand: Hand) {
    let skin = g.app.panel.model.skin().id();
    let want = learn::outlined(&g.app.panel.model);
    for (size_name, size) in [("1280x800", [1280.0, 800.0]), ("800x480", [800.0, 480.0])] {
        let dir = if hand == Hand::Mouse { PNG } else { "learn-touch" };
        let (c, l) = g.picture(size, dir, &format!("{skin}-{name}-{size_name}"));
        for k in &want {
            let Some(r) = rect_of(&l, *k) else { continue };
            let n = count(&c, r.expand(9.0), pulse);
            assert!(n > 20, "{name} {skin} {size_name}: {k:?} is outlined ({n} pixels)");
        }
    }
    g.idle(1);
}

/// The scratch config and data folders' files and bytes.
fn files(root: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for sub in ["config", "data"] {
        let mut stack = vec![root.join(sub)];
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    let name =
                        p.strip_prefix(root).unwrap().display().to_string().replace(std::path::MAIN_SEPARATOR, "/");
                    out.push((name, std::fs::read(&p).unwrap()));
                }
            }
        }
    }
    out.sort();
    out
}

fn open_lesson(g: &mut Glue, hand: Hand, i: usize) {
    press(g, hand, Control::Menu);
    let first = g.view().list.unwrap().rows.iter().position(|r| !r.heading).unwrap();
    assert!(g.view().list.unwrap().rows[first].label.starts_with("Lessons"), "LEARN is MENU's first row");
    row(g, hand, "Lessons");
    row(g, hand, &format!("{}. ", i + 1));
}

/// A take of the newcomer's own on track 3, so the restore has something to keep.
fn own_take(g: &mut Glue) {
    g.press(Control::Mode(Mode::Tape));
    g.press(Control::T(2));
    g.press(Control::Rec);
    g.press(Control::Play);
    g.seconds(2.4);
    notes(g, Hand::Mouse, 3);
    g.press(Control::Stop);
    g.seconds(1.0);
    g.press(Control::Mode(Mode::Synth));
    g.app.panel.model.save_now();
    g.idle(2);
}

fn walk(lesson: usize, skin: Skin, hand: Hand, size: [f32; 2]) {
    let what = format!("lesson {} {skin:?} {hand:?}", lesson + 1);
    let mut g = glue(&format!("lw-{lesson}"), skin, size);
    if hand == Hand::Touch {
        g.finger_down(9, Pos2::ZERO);
        g.finger_up(9, Pos2::ZERO);
    }
    own_take(&mut g);
    let before = files(&g.tmp.0);
    let own = g.app.panel.model.tape.tape.tracks[2].takes.clone();
    open_lesson(&mut g, hand, lesson);
    let steps = LESSONS[lesson].steps;
    let script = script(lesson);
    assert_eq!(script.len(), steps.len(), "{what}: a script line per step");
    for (i, line) in script.iter().enumerate() {
        let run = g.app.panel.model.learn.run.as_ref().unwrap_or_else(|| panic!("{what}: lesson ran"));
        assert_eq!((run.lesson, run.at), (lesson, i), "{what}: on step {}", i + 1);
        let coach = reel_app::panel::coach_line(&g.app.panel.model);
        assert!(coach.contains(&steps[i].said()), "{what} step {}: coach says the step: {coach}", i + 1);
        pictures(&mut g, &format!("{}-{:02}", LESSONS[lesson].id, i + 1), hand);
        for d in line.iter() {
            act(&mut g, hand, *d);
        }
        for _ in 0..40 {
            if g.app.panel.model.learn.run.as_ref().is_none_or(|r| r.done_at.is_some()) {
                break;
            }
            g.seconds(0.1);
        }
        let run = g.app.panel.model.learn.run.as_ref();
        assert!(
            run.is_none_or(|r| r.done_at.is_some()),
            "{what} step {} ({}) done; status {}",
            i + 1,
            steps[i].say,
            g.status()
        );
        if i == 0 && script[0] == REC_TAKE {
            let peak = on_tape(&g);
            assert!(peak > 0.01, "{what}: sound is on the practice tape ({peak})");
        }
        g.seconds(CONFIRM + 0.2);
    }
    assert!(g.app.panel.model.learn.run.is_none(), "{what}: the lesson ended");
    assert!(learn::done(&g.app.panel.model).contains(&LESSONS[lesson].id.to_string()), "{what}: saved as done");
    assert_eq!(g.app.panel.model.tape.tape.tracks[2].takes, own, "{what}: the own take is back");
    assert!(g.app.panel.model.tape.tape.tracks[0].takes.is_empty(), "{what}: no practice take on the own tape");
    let exports = std::fs::read_dir(g.tmp.0.join("exports")).map_or(0, |d| d.count());
    assert_eq!(exports, 0, "{what}: nothing was exported among the own files");
    g.app.panel.model.save_now();
    g.idle(2);
    let after = files(&g.tmp.0);
    let changed: Vec<&String> =
        after.iter().filter(|(p, b)| !before.iter().any(|(q, c)| p == q && b == c)).map(|(p, _)| p).collect();
    let only_progress = changed.iter().all(|p| p.ends_with("config/settings"));
    assert!(only_progress, "{what}: only the settings changed: {changed:?}");
    let settings = |f: &[(String, Vec<u8>)]| {
        f.iter()
            .filter(|(p, _)| p.ends_with("config/settings"))
            .flat_map(|(_, b)| String::from_utf8_lossy(b).lines().map(String::from).collect::<Vec<_>>())
            .filter(|l| !l.starts_with("learn."))
            .collect::<Vec<_>>()
    };
    assert_eq!(settings(&before), settings(&after), "{what}: the settings but progress are as they were");
}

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

fn every_way(lesson: usize) {
    for &skin in Skin::ALL {
        walk(lesson, skin, Hand::Mouse, [1280.0, 800.0]);
        walk(lesson, skin, Hand::Touch, [800.0, 480.0]);
    }
}

#[test]
fn lesson_1_play_and_shape_walks_through() {
    every_way(0);
}

#[test]
fn lesson_2_choose_a_sound_and_engine_walks_through() {
    every_way(1);
}

#[test]
fn lesson_3_record_a_first_track_walks_through() {
    every_way(2);
}

#[test]
fn lesson_4_add_a_second_track_walks_through() {
    every_way(3);
}

#[test]
fn lesson_5_tape_tricks_walk_through() {
    every_way(4);
}

#[test]
fn lesson_6_lift_drop_and_split_walk_through() {
    every_way(5);
}

#[test]
fn lesson_7_mixer_and_master_walk_through() {
    every_way(6);
}

#[test]
fn lesson_8_mix_down_and_export_walks_through() {
    every_way(7);
}

#[test]
fn a_lesson_left_halfway_puts_everything_back() {
    for &skin in Skin::ALL {
        let mut g = glue("lw-quit", skin, [1280.0, 800.0]);
        own_take(&mut g);
        let before = files(&g.tmp.0);
        let own = g.app.panel.model.tape.tape.tracks[2].takes.clone();
        open_lesson(&mut g, Hand::Mouse, 3);
        for d in REC_TAKE {
            act(&mut g, Hand::Mouse, *d);
        }
        assert!(!g.app.panel.model.tape.tape.tracks[0].takes.is_empty(), "{skin:?}: the practice take is made");
        let quit = reel_app::ui::learn_button(&g.layout(), &g.view(), learn::Nav::Quit).expect("Quit shows");
        g.click(quit.center());
        assert!(g.app.panel.model.learn.run.is_none(), "{skin:?}: Quit ends it");
        assert!(g.status().contains("Lesson left"), "{skin:?}: {}", g.status());
        assert_eq!(g.app.panel.model.tape.tape.tracks[2].takes, own, "{skin:?}");
        assert!(g.app.panel.model.tape.tape.tracks[0].takes.is_empty(), "{skin:?}");
        assert!(learn::done(&g.app.panel.model).is_empty(), "{skin:?}: not saved as done");
        g.app.panel.model.save_now();
        g.idle(2);
        assert_eq!(before, files(&g.tmp.0), "{skin:?}: the folders are byte for byte as they were");
    }
}
