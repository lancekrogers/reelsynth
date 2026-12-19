//! In the hardware layout the tape's notices and the lesson cards sit above the panel, never on
//! its screen, which stays readable while they show.

#![cfg(not(feature = "release"))]

mod common;
mod glue;
use common::*;
use egui::{Pos2, Rect, vec2};
use reel_app::host::FakeHost;
use reel_app::ui::Layout;

fn layout(p: &reel_app::ui::Panel, size: [f32; 2]) -> Layout {
    Layout::new(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1])), p.model.skin())
}

fn placed(texts: &[(String, Rect)], word: &str) -> Rect {
    texts.iter().find(|t| t.0 == word).unwrap_or_else(|| panic!("{word} is drawn: {texts:?}")).1
}

#[test]
fn the_playing_notice_is_above_the_panel_and_off_its_screen() {
    for size in [[1280.0, 800.0], [800.0, 480.0]] {
        let tmp = TempDir::new("notice-play");
        let host = FakeHost::default();
        let mut p = open(&tmp, &host);
        p.model.tape.live.state = reel_tape::live::PLAYING;
        let l = layout(&p, size);
        assert!(l.grid(), "the hardware layout");
        let at = placed(&texts_in(&shapes_of(&mut p, size)), "PLAYING - NOT RECORDING");
        shot(&mut p, size, vec![], png_dir("notice").as_deref(), &format!("playing-{}", size[0]));
        assert!(at.bottom() <= l.body.top(), "{size:?}: the notice {at:?} is above the panel {:?}", l.body);
        assert!(!at.intersects(l.display), "{size:?}: the notice {at:?} is off the screen {:?}", l.display);
    }
}

#[test]
fn a_short_window_puts_the_notice_in_the_coach_strip_not_on_the_screen() {
    let size = [1280.0, 520.0];
    let tmp = TempDir::new("notice-short");
    let host = FakeHost::default();
    let mut p = open(&tmp, &host);
    p.model.tape.live.state = reel_tape::live::PLAYING;
    let l = layout(&p, size);
    shot(&mut p, size, vec![], png_dir("notice").as_deref(), "short");
    assert_eq!(l.notice, l.coach, "no room above the panel: the notice takes the coach strip");
    let at = placed(&texts_in(&shapes_of(&mut p, size)), "PLAYING - NOT RECORDING");
    assert!(!at.intersects(l.display), "the notice {at:?} is off the screen {:?}", l.display);
}

#[test]
fn a_lesson_card_is_above_the_panel_and_off_its_screen() {
    let size = [1280.0, 800.0];
    let tmp = TempDir::new("notice-card");
    let host = FakeHost::default();
    let mut p = open(&tmp, &host);
    p.model.learn.card = Some(("Delay".into(), "Repeats what you play".into()));
    let l = layout(&p, size);
    let at = placed(&texts_in(&shapes_of(&mut p, size)), "Delay");
    shot(&mut p, size, vec![], png_dir("notice").as_deref(), "card");
    assert!(at.bottom() <= l.body.top() && !at.intersects(l.display), "the card {at:?} is above the panel");
}

#[test]
fn the_first_launch_offer_is_above_the_panel_and_off_its_screen() {
    for size in [[1280.0, 800.0], [800.0, 480.0], [1280.0, 520.0]] {
        let tmp = TempDir::new("notice-offer");
        let host = FakeHost::default();
        let mut p = open(&tmp, &host);
        p.model.learn.offer = true;
        let l = layout(&p, size);
        let texts = texts_in(&shapes_of(&mut p, size));
        shot(&mut p, size, vec![], png_dir("notice").as_deref(), &format!("offer-{}x{}", size[0], size[1]));
        for word in ["New here? Learn the panel", "Start", "All lessons", "Not now"] {
            let at = placed(&texts, word);
            assert!(at.bottom() <= l.body.top(), "{size:?}: {word} {at:?} is above the panel {:?}", l.body);
            assert!(!at.intersects(l.display), "{size:?}: {word} {at:?} is off the screen {:?}", l.display);
        }
    }
}

#[test]
fn in_the_tall_layout_a_notice_keeps_to_the_title_row_and_off_the_picture() {
    use reel_app::panel::{Control, Mode};
    let size = [400.0, 800.0];
    for (mode, recording, words) in [
        (Mode::Synth, None, "PLAYING - NOT RECORDING"),
        (Mode::Synth, Some(0), "REC  TRACK 1"),
        (Mode::Mixer, Some(0), "REC  TRACK 1"),
    ] {
        let tmp = TempDir::new("notice-tall");
        let host = FakeHost::default();
        let mut p = open(&tmp, &host);
        p.model.act(reel_app::panel::Action::Press(Control::Mode(mode)));
        p.model.tape.live.state = reel_tape::live::PLAYING;
        p.model.tape.live.recording = recording;
        let l = layout(&p, size);
        assert!(!l.grid(), "the tall layout");
        let name = format!("tall-{mode:?}-{}", if recording.is_some() { "recording" } else { "playing" });
        shot(&mut p, size, vec![], png_dir("notice").as_deref(), &name);
        let at = placed(&texts_in(&shapes_of(&mut p, size)), words);
        assert!(at.bottom() <= l.picture().top(), "{name}: {at:?} is above the picture {:?}", l.picture());
    }
}

#[test]
fn opening_the_mixdown_list_ends_the_notice_of_the_last_tape_edit() {
    use reel_app::panel::{Control, Mode};
    for size in [[1280.0, 800.0], [800.0, 480.0]] {
        let mut g = glue::Glue::with("notice-dropped", FakeHost::with(lists()), size);
        g.press(Control::Mode(Mode::Tape));
        g.app.panel.model.tape.tape.record(
            0,
            0.0,
            &vec![[0.25f32, 0.25]; 44_100],
            |_| 1.0,
            reel_tape::WriteModel::Resampled,
        );
        g.press(Control::Lift);
        g.press(Control::Drop);
        assert!(g.shows("DROPPED"), "{}", g.status());
        g.press(Control::Output);
        assert!(g.view().list.is_some(), "{}", g.status());
        assert!(!g.shows("DROPPED"), "{size:?}: the notice is gone as the list opens");
        g.press(Control::Menu);
        g.press(Control::Rec);
        g.press(Control::Output);
        assert!(g.shows("ARMED"), "{size:?}: what the tape is doing still shows");
    }
}
