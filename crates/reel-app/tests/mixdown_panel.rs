//! The mixdown list's state against what the callback and the worker are doing.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::mixdown::{self, Item};
use reel_app::panel::{Action, Control, Source};
use reel_app::ui::Panel;

fn record_one(p: &mut reel_app::ui::Panel, host: &FakeHost, frames: usize) {
    mixdown::open(&mut p.model);
    mixdown::run(&mut p.model, Item::Record);
    if p.model.mixdown.asking {
        mixdown::run(&mut p.model, Item::Overwrite(true));
    }
    host.render(frames);
    mixdown::run(&mut p.model, Item::Stop);
    host.render(256);
    host.settle();
    p.model.act(Action::Tick(1.0));
    assert!(p.model.status.starts_with("Mixdown 1 stored"), "{}", p.model.status);
}

#[test]
fn recording_over_a_kept_mixdown_starts_on_no() {
    let tmp = TempDir::new("md-no");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    record_one(&mut p, &host, 4_800);
    mixdown::open(&mut p.model);
    mixdown::run(&mut p.model, Item::Record);
    let rows = mixdown::entries(&p.model);
    let Some(reel_app::panel::Overlay::Mixdown { sel }) = p.model.overlay else { panic!() };
    assert_eq!(rows[sel].0, Item::Overwrite(false), "a second tap on the same place keeps the mixdown");
    mixdown::open(&mut p.model);
    assert!(!p.model.mixdown.asking, "reopening the list forgets the question");
}

#[test]
fn a_playback_is_not_ended_by_the_panel_looking_before_the_callback_starts_it() {
    let tmp = TempDir::new("md-play");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    record_one(&mut p, &host, 48_000);
    mixdown::run(&mut p.model, Item::Play);
    p.model.act(Action::Tick(2.0));
    assert!(p.model.mixdown.playing, "{}", p.model.status);
    host.render(4_800);
    let md = reel_app::host::Host::mixdown(&host).unwrap();
    assert!(md.shared.played.load(std::sync::atomic::Ordering::Relaxed) > 0, "the callback plays it");
    p.model.act(Action::Tick(3.0));
    assert!(
        p.model.mixdown.playing,
        "{} played {} stored {:?}",
        p.model.status,
        md.shared.played.load(std::sync::atomic::Ordering::Relaxed),
        mixdown::stored(&p.model, 0)
    );
    mixdown::run(&mut p.model, Item::StopPlaying);
    assert!(!p.model.mixdown.playing);
}

#[test]
fn a_take_after_a_full_one_is_not_stopped_at_once() {
    let tmp = TempDir::new("md-full");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let md = reel_app::host::Host::mixdown(&host).unwrap();
    md.shared.full.store(true, std::sync::atomic::Ordering::Relaxed);
    mixdown::open(&mut p.model);
    mixdown::run(&mut p.model, Item::Record);
    p.model.act(Action::Tick(1.0));
    assert!(p.model.mixdown.recording, "{}", p.model.status);
}

#[test]
fn changing_the_output_while_recording_stores_the_mixdown_and_frees_the_list() {
    let tmp = TempDir::new("md-output");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    mixdown::open(&mut p.model);
    mixdown::run(&mut p.model, Item::Record);
    host.render(9_600);
    reel_app::panel::settings_page::apply_output(&mut p.model);
    assert!(!p.model.mixdown.recording && !p.model.mixdown.storing);
    assert!(p.model.audio.is_ok());
    let kept = mixdown::path(&p.model, 0).unwrap();
    assert!(kept.exists(), "the take so far is stored");
    let rows = mixdown::entries(&p.model);
    assert!(rows.iter().any(|(i, _)| *i == Item::Record), "Record is offered again");
}

/// T1 to T4 on the mixdowns work them as the guide's output screen does, and the other side is
/// never recorded over without a yes.
#[test]
fn t_keys_work_the_mixdowns_and_neither_side_is_recorded_over_unasked() {
    let tmp = TempDir::new("md-sides");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let file = |n: usize| tmp.dirs().mixdowns().join(format!("mixdown-{n}.wav"));
    let go = |p: &mut Panel, secs: f64| {
        for _ in 0..(secs * 50.0) as usize {
            host.render(960);
            host.settle();
            let now = p.model.now + 0.02;
            p.model.act(Action::Tick(now));
        }
    };
    let record = |p: &mut Panel| {
        press(&mut p.model, Control::Output);
        press(&mut p.model, Control::T(3));
        assert!(p.model.mixdown.recording, "T4 starts: {}", p.model.status);
        p.model.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
        go(p, 0.4);
        p.model.act(Action::KeyUp { source: Source::Mouse });
        press(&mut p.model, Control::Output);
        press(&mut p.model, Control::T(3));
        assert!(p.model.mixdown.recording && p.model.status.contains("T2"), "{}", p.model.status);
        press(&mut p.model, Control::T(1));
        go(p, 0.2);
        assert!(p.model.status.contains("stored"), "T2 completes: {}", p.model.status);
    };
    press(&mut p.model, Control::Output);
    press(&mut p.model, Control::T(0));
    assert!(p.model.status.contains("empty"), "{}", p.model.status);
    record(&mut p);
    let a = std::fs::read(file(1)).unwrap();
    press(&mut p.model, Control::T(2));
    assert_eq!(p.model.mixdown.slot, 1, "T3 turns to side B");
    record(&mut p);
    let b = std::fs::read(file(2)).unwrap();
    assert_eq!(std::fs::read(file(1)).unwrap(), a, "side A is as it was");
    for _ in 0..3 {
        press(&mut p.model, Control::T(3));
    }
    assert!(p.model.mixdown.asking && !p.model.mixdown.recording, "T4 again is not a yes: {}", p.model.status);
    press(&mut p.model, Control::Back);
    assert_eq!((std::fs::read(file(1)).unwrap(), std::fs::read(file(2)).unwrap()), (a, b));
    press(&mut p.model, Control::Output);
    press(&mut p.model, Control::T(0));
    assert!(p.model.mixdown.playing, "T1 plays: {}", p.model.status);
    press(&mut p.model, Control::T(1));
    assert!(!p.model.mixdown.playing, "T2 stops: {}", p.model.status);
    press(&mut p.model, Control::T(1));
    assert!(p.model.mixdown.playing, "and plays again");
}
