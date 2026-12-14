//! LEARN's own behaviour through the window: the first launch's offer, the lesson list as
//! MENU's first row, wrong presses explained without being blocked, Back, Skip step and Quit
//! by button and key, progress kept in the settings, and "What is this?" for every control.

mod common;
mod glue;

use egui::Key;
use glue::*;
use reel_app::host::FakeHost;
use reel_app::panel::learn::{self, LESSONS, Nav, explain::explain};
use reel_app::panel::{Control, Mode, Skin};

fn glue(tag: &str, skin: Skin) -> Glue {
    let mut g = Glue::new(tag);
    g.app.panel.model.learn.practice = Some(g.tmp.0.join("practice"));
    g.skin(skin);
    g
}

fn fresh(tag: &str) -> Glue {
    let mut g = Glue::with(tag, FakeHost::with(common::lists()), [1280.0, 800.0]);
    let p = common::open_fresh(&g.tmp, &g.host);
    g.app.panel.model = p.model;
    g.app.panel.model.learn.practice = Some(g.tmp.0.join("practice"));
    g.idle(2);
    g
}

fn button(g: &Glue, n: Nav) -> egui::Pos2 {
    reel_app::ui::learn_button(&g.layout(), &g.view(), n).unwrap_or_else(|| panic!("{n:?} shows")).center()
}

fn at(g: &Glue) -> Option<(usize, usize)> {
    g.app.panel.model.learn.run.as_ref().map(|r| (r.lesson, r.at))
}

#[test]
fn the_first_launch_offers_the_lessons_and_start_begins_the_first() {
    let mut g = fresh("learn-offer");
    assert!(g.app.panel.model.learn.offer, "offered on the first launch");
    assert!(g.shows("New here? Learn the panel"), "the offer is on the display");
    let start = button(&g, Nav::Start);
    g.click(start);
    assert_eq!(at(&g), Some((0, 0)), "Start begins lesson 1");
    assert!(!g.app.panel.model.learn.offer);
    g.app.panel.model.save_now();
    let again = common::open_fresh(&g.tmp, &g.host);
    assert!(!again.model.learn.offer, "offered once only");
}

#[test]
fn not_now_and_any_control_put_the_offer_away_and_all_lessons_opens_the_list() {
    let mut g = fresh("learn-offer-not-now");
    let p = button(&g, Nav::NotNow);
    g.tap(p);
    assert!(!g.app.panel.model.learn.offer && at(&g).is_none());
    assert!(g.status().contains("MENU"), "{}", g.status());

    let mut g = fresh("learn-offer-any");
    g.press(Control::Mode(Mode::Drum));
    assert!(!g.app.panel.model.learn.offer, "any press puts it away");
    assert_eq!(g.app.panel.model.mode, Mode::Drum, "and the press does its job");

    let mut g = fresh("learn-offer-list");
    let p = button(&g, Nav::List);
    g.click(p);
    let v = g.view();
    let rows: Vec<String> = v.list.unwrap().rows.iter().map(|r| r.label.clone()).collect();
    for (i, l) in LESSONS.iter().enumerate() {
        assert!(rows.iter().any(|r| r == &format!("{}. {}", i + 1, l.name)), "{rows:?}");
    }
}

#[test]
fn lessons_are_menu_s_first_row_and_f12_opens_them() {
    for &skin in Skin::ALL {
        let mut g = glue("learn-menu", skin);
        g.press(Control::Menu);
        let v = g.view();
        let list = v.list.unwrap();
        let first = list.rows.iter().find(|r| !r.heading).unwrap();
        assert!(first.label.starts_with("Lessons") && first.detail == "F12", "{skin:?}: {first:?}");
        g.press(Control::Menu);
        g.tap_key(Key::F12);
        assert!(g.view().list.is_some_and(|l| l.rows.iter().any(|r| r.label.starts_with("3. Record"))), "{skin:?}");
        g.row("3. Record");
        assert_eq!(at(&g), Some((2, 0)), "{skin:?}");
        g.tap_key(Key::F12);
        assert!(at(&g).is_none(), "{skin:?}: F12 in a lesson leaves it");
    }
}

#[test]
fn a_wrong_press_is_explained_and_still_does_its_job() {
    for &skin in Skin::ALL {
        let mut g = glue("learn-wrong", skin);
        g.press(Control::Menu);
        g.row("Lessons");
        g.row("3. Record");
        g.press(Control::Mode(Mode::Drum));
        assert_eq!(g.app.panel.model.mode, Mode::Drum, "{skin:?}: not blocked");
        let b = g.view().banner.expect("explained on the display");
        assert!(b.title == "That was DRUM" && b.sub.contains("This step: Press TAPE"), "{skin:?}: {b:?}");
        assert_eq!(at(&g), Some((2, 0)), "{skin:?}: still on the step");
        g.press(Control::Mode(Mode::Tape));
        assert!(
            g.view().banner.is_none_or(|b| !b.title.starts_with("That was")),
            "{skin:?}: the right press clears it"
        );
        g.seconds(learn::CONFIRM + 0.2);
        assert_eq!(at(&g), Some((2, 1)), "{skin:?}");
        g.press(Control::T(1));
        g.seconds(learn::NOTE + 0.2);
        assert!(g.view().banner.is_none_or(|b| !b.title.starts_with("That was")), "{skin:?}: the note goes in time");
    }
}

#[test]
fn back_skip_and_quit_by_button_touch_and_key() {
    for &skin in Skin::ALL {
        let mut g = glue("learn-nav", skin);
        g.press(Control::Menu);
        g.row("Lessons");
        g.row("5. Tape tricks");
        let skip = button(&g, Nav::Skip);
        g.click(skip);
        g.click(skip);
        assert_eq!(at(&g), Some((4, 2)), "{skin:?}: two skips");
        let back = button(&g, Nav::Back);
        g.click(back);
        assert_eq!(at(&g), Some((4, 1)), "{skin:?}: back one");
        g.tap_key(Key::PageDown);
        g.tap_key(Key::PageDown);
        g.tap_key(Key::PageUp);
        assert_eq!(at(&g), Some((4, 2)), "{skin:?}: by key");
        let quit = button(&g, Nav::Quit);
        g.tap(quit);
        assert!(at(&g).is_none(), "{skin:?}: Quit by touch");
        assert!(learn::done(&g.app.panel.model).is_empty(), "{skin:?}: a lesson left is not done");
        g.tap_key(Key::F12);
        for _ in 0..6 {
            g.tap_key(Key::ArrowDown);
        }
        g.tap_key(Key::Enter);
        assert_eq!(at(&g), Some((6, 0)), "{skin:?}: the list by keys");
        for _ in 0..LESSONS[6].steps.len() {
            g.tap_key(Key::PageDown);
        }
        assert!(at(&g).is_none(), "{skin:?}: skipping the last step ends it");
        assert_eq!(learn::done(&g.app.panel.model), vec!["mixer".to_string()], "{skin:?}");
        g.app.panel.model.save_now();
        let again = common::open(&g.tmp, &g.host);
        assert_eq!(learn::done(&again.model), vec!["mixer".to_string()], "{skin:?}: kept in the settings");
        g.press(Control::Menu);
        assert!(g.view().list.unwrap().rows.iter().any(|r| r.label.contains("1 of 8 done")), "{skin:?}");
    }
}

#[test]
fn help_then_any_control_says_what_it_does_and_does_nothing() {
    for &skin in Skin::ALL {
        let mut g = glue("learn-what", skin);
        g.press(Control::Help);
        let before = (g.app.panel.model.mode, g.app.panel.model.tape.live.state);
        g.press(Control::Mode(Mode::Tape));
        assert_eq!(g.app.panel.model.mode, before.0, "{skin:?}: explained, not done");
        let b = g.view().banner.expect("the card");
        assert!(b.title == "TAPE" && b.sub.starts_with("tape mode"), "{skin:?}: {b:?}");
        g.press(Control::Play);
        assert_eq!(g.app.panel.model.tape.live.state, before.1, "{skin:?}: PLAY explained, the tape still");
        assert!(g.view().banner.unwrap().sub.contains("plays the tape"), "{skin:?}");
        g.press(Control::Shift);
        g.press(Control::T(0));
        let b = g.view().banner.unwrap();
        assert!(b.title == "SHIFT + T1" && b.sub.contains("engine list"), "{skin:?}: {b:?}");
        assert!(g.app.panel.model.overlay.is_none(), "{skin:?}: the engine list stays shut");
        g.press(Control::Help);
        assert!(g.view().banner.is_none(), "{skin:?}: help off, the card goes");
        g.press(Control::Mode(Mode::Tape));
        assert_eq!(g.app.panel.model.mode, Mode::Tape, "{skin:?}: and presses work again");
        g.tap_key(Key::Backtick);
        g.tap_key(Key::Space);
        assert!(g.view().banner.unwrap().sub.contains("plays the tape"), "{skin:?}: by key");
        assert!(!g.app.panel.model.tape.live.rolling(), "{skin:?}");
    }
}

#[test]
fn every_control_in_both_layouts_has_an_explanation_alone_with_shift_and_in_each_mode() {
    for &skin in Skin::ALL {
        let mut g = glue("learn-explain-all", skin);
        for (portrait, size) in [(false, [1280.0, 800.0]), (true, [480.0, 800.0])] {
            g.size = size;
            g.idle(2);
            let mut controls: Vec<Control> = g.layout().controls().into_iter().map(|(c, _)| c).collect();
            controls.extend((0..4).map(Control::Encoder));
            controls.push(Control::Encoder(reel_app::panel::VOLUME));
            assert!(controls.len() > 30, "{skin:?} {portrait}: {} controls", controls.len());
            for c in controls {
                for mode in Mode::ALL {
                    for shift in [false, true] {
                        let (name, job) = explain(c, shift, mode);
                        assert!(!name.is_empty() && job.len() > 12, "{skin:?} {c:?} {mode:?} {shift}: {job}");
                    }
                }
            }
        }
    }
}
