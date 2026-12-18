//! How many channels go out, chosen on the panel: what it says and does on outputs with enough
//! channels and without, beside click sync, over a restart, and on the screens.

mod bench;
mod common;
use bench::*;
use common::*;
use reel_app::host::{DeviceLists, FakeHost};
use reel_app::panel::com::Page;
use reel_app::panel::{
    Action, Cmd, Control, Item, Mode, Overlay, Skin, Source, Sync, View, coach_line, outs, run_cmd,
    settings_page as page,
};
use reel_app::ui::Panel;
use reel_core::Command;
use reel_core::outs::{Layout, Outs};
use reel_tape::TapeCmd;

const TEN: &str = "fake:desk";
const EIGHT: &str = "fake:eight";
const FOUR: &str = "fake:usb-out";
/// Opens with two channels by itself and offers ten.
const STAGE: &str = "fake:stage";

fn wide() -> DeviceLists {
    let mut l = lists();
    l.outputs.push(device(TEN, "Ten-out interface", "48000 Hz, 10 ch", 10));
    l.outputs.push(device(EIGHT, "Eight-out interface", "48000 Hz, 8 ch", 8));
    l.outputs.push(device(STAGE, "Stage box", "48000 Hz, 2 ch", 2));
    l
}

fn desk(tag: &str) -> Bench {
    let mut b = tape_bench(tag);
    let mut f = b.host.0.borrow_mut();
    f.lists = wide();
    f.widest.insert(STAGE.into(), 10);
    drop(f);
    b.pull(0.02);
    b
}

/// Chooses an output in the settings list, as a person does.
fn choose(b: &mut Bench, id: &str) {
    run_cmd(&mut b.m, Cmd::Settings);
    let rows = page::rows(&b.m);
    let at = rows.iter().position(|(r, _)| *r == page::Row::Output(Some(id.into()))).unwrap();
    page::activate(&mut b.m, at);
    b.press(Control::Menu);
    b.pull(0.02);
}

/// Opens the system screen's last page and turns the orange encoder.
fn turn(b: &mut Bench, steps: i32) {
    run_cmd(&mut b.m, Cmd::Com(Page::System));
    b.m.act(Action::Turn { encoder: 0, steps: 9 });
    b.m.act(Action::Turn { encoder: 3, steps });
    b.press(Control::Back);
    b.press(Control::Back);
}

fn sent(b: &Bench) -> Vec<Outs> {
    let all = &b.host.0.borrow().sent;
    all.iter().filter_map(|c| if let Command::Outs(o) = c { Some(*o) } else { None }).collect()
}

fn detail(b: &Bench) -> String {
    page::rows(&b.m).into_iter().find(|(r, _)| *r == page::Row::Item(Item::Channels)).unwrap().1.detail
}

/// The channels, counted from 1, that carry anything while the tape plays from its start.
fn carrying(b: &mut Bench) -> Vec<usize> {
    b.press(Control::Mode(Mode::Tape));
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Play);
    let channels = b.host.channels();
    let out = b.host.render_all(8_000);
    b.press(Control::Play);
    b.pull(0.3);
    (0..channels).filter(|c| out.iter().skip(*c).step_by(channels).any(|x| *x != 0.0)).map(|c| c + 1).collect()
}

#[test]
fn two_channels_is_how_it_starts_and_looking_round_neither_sends_nor_keeps_anything() {
    let mut b = desk("outs-start");
    for id in [TEN, FOUR, "fake:speakers"] {
        choose(&mut b, id);
        turn(&mut b, -1);
        b.press(Control::T(2));
        assert_eq!((outs::chosen(&b.m), detail(&b).as_str()), (Layout::Main, "2: the main out"));
    }
    assert!(sent(&b).is_empty());
    b.m.save_now();
    let kept = std::fs::read_to_string(b.tmp.dirs().settings_file()).unwrap();
    assert!(!kept.contains("output.channels"), "{kept}");
    assert!(b.host.0.borrow().opened.iter().all(|o| o.channels.is_none()));
}

#[test]
fn eight_and_ten_channels_put_each_track_on_its_pair_and_say_which() {
    let mut b = desk("outs-route");
    choose(&mut b, TEN);
    for t in [0, 2] {
        b.press(Control::ToStart);
        b.pull(0.05);
        b.record(t, 0.4);
    }
    assert_eq!(carrying(&mut b), (1..=10).collect::<Vec<_>>(), "the main out is on every pair");
    turn(&mut b, 1);
    assert!(b.m.status.contains("COM") || b.m.status.contains("Closed"), "{}", b.m.status);
    assert_eq!(detail(&b), "8: tracks 1 to 4 on 1-2, 3-4, 5-6, 7-8");
    assert_eq!(carrying(&mut b), [1, 2, 5, 6], "tracks 1 and 3");
    turn(&mut b, 1);
    assert_eq!(detail(&b), "10: main on 1-2, tracks on 3-4, 5-6, 7-8, 9-10");
    assert_eq!(carrying(&mut b), [1, 2, 3, 4, 7, 8], "the main out, then tracks 1 and 3");
    turn(&mut b, -2);
    assert_eq!(carrying(&mut b), (1..=10).collect::<Vec<_>>());
    assert_eq!(sent(&b).last(), Some(&Outs::default()));
}

#[test]
fn the_keys_go_with_the_chosen_track_and_with_the_one_being_recorded() {
    let mut b = desk("outs-keys");
    choose(&mut b, EIGHT);
    turn(&mut b, 1);
    let heard = |b: &mut Bench| {
        let out = b.host.render_all(6_000);
        let loud = |c: usize| out[3_000 * 8..].iter().skip(c).step_by(8).any(|x| x.abs() > 1e-4);
        (0..8).filter(|c| loud(*c)).map(|c| c + 1).collect::<Vec<_>>()
    };
    b.note(true);
    for t in [3, 0, 2] {
        b.press(Control::T(t));
        assert_eq!(heard(&mut b), [2 * t + 1, 2 * t + 2], "track {}", t + 1);
    }
    b.note(false);
    b.pull(4.0);
    b.press(Control::Rec);
    b.press(Control::Play);
    b.note(true);
    b.pull(0.1);
    b.press(Control::T(1));
    assert_eq!(heard(&mut b), [5, 6], "what is being recorded stays with its track: {}", b.m.status);
}

#[test]
fn an_output_with_too_few_channels_says_so_and_plays_in_stereo() {
    let mut b = desk("outs-short");
    choose(&mut b, FOUR);
    b.record(1, 0.4);
    for (steps, n) in [(1, 8), (1, 10)] {
        run_cmd(&mut b.m, Cmd::Com(Page::System));
        b.m.act(Action::Turn { encoder: 0, steps: 9 });
        b.m.act(Action::Turn { encoder: 3, steps });
        let says = format!("USB audio interface has 4 channels, not {n}, so it plays the main out in stereo");
        assert_eq!(b.m.status, says);
        assert_eq!(detail(&b), format!("{n} set, the output has 4: stereo"));
        assert_eq!(outs::laid(&b.m), Layout::Main);
        b.press(Control::Back);
        b.press(Control::Back);
        assert_eq!(carrying(&mut b), [1, 2, 3, 4]);
    }
    assert!(sent(&b).is_empty(), "the instrument was told nothing");
    assert_eq!(b.host.0.borrow().opened.len(), 2, "and the output was not opened again for nothing");
}

#[test]
fn the_systems_default_and_a_missing_output_are_refused_in_plain_words() {
    let mut b = desk("outs-default");
    b.host.0.borrow_mut().lists.outputs.swap(0, 2);
    page::apply_output(&mut b.m);
    assert_eq!(b.m.audio.as_ref().unwrap().channels, 10, "the default has room");
    run_cmd(&mut b.m, Cmd::Com(Page::System));
    b.m.act(Action::Turn { encoder: 0, steps: 9 });
    b.m.act(Action::Turn { encoder: 3, steps: 1 });
    assert!(b.m.status.contains("Choose the output by name in Settings first"), "{}", b.m.status);
    assert_eq!(outs::chosen(&b.m), Layout::Main);
    b.m.audio = Err("unplugged".into());
    b.m.act(Action::Turn { encoder: 3, steps: 1 });
    assert!(b.m.status.contains("No sound output is open"), "{}", b.m.status);
}

#[test]
fn it_is_kept_for_the_output_it_was_chosen_on_and_no_other() {
    let mut b = desk("outs-kept");
    choose(&mut b, TEN);
    turn(&mut b, 2);
    b.record(0, 0.4);
    b.press(Control::ToStart);
    b.press(Control::Play);
    choose(&mut b, "fake:speakers");
    assert_eq!((outs::chosen(&b.m), outs::laid(&b.m)), (Layout::Main, Layout::Main));
    assert_eq!(carrying(&mut b), [1, 2]);
    choose(&mut b, EIGHT);
    assert_eq!(outs::chosen(&b.m), Layout::Main, "nor on another with enough channels");
    run_cmd(&mut b.m, Cmd::Settings);
    let rows = page::rows(&b.m);
    let at = rows.iter().position(|(r, _)| *r == page::Row::Output(Some(TEN.into()))).unwrap();
    page::activate(&mut b.m, at);
    assert!(b.m.status.contains("Main on 1-2") && b.m.status.contains("4 on 9-10"), "{}", b.m.status);
    assert_eq!(outs::laid(&b.m), Layout::MainAndTracks);
    let at = rows.iter().position(|(r, _)| *r == page::Row::Output(Some("fake:speakers".into()))).unwrap();
    page::activate(&mut b.m, at);
    assert!(b.m.status.contains("the tracks no longer go out apart"), "{}", b.m.status);
    choose(&mut b, TEN);
    reel_app::panel::mixdown::quit(&mut b.m);

    let again = open(&b.tmp, &b.host).model;
    assert_eq!(outs::laid(&again), Layout::MainAndTracks);
    assert!(again.status.contains("Main on 1-2"), "a launch says so: {}", again.status);
    drop(again);
    b.host.0.borrow_mut().lists.outputs.retain(|d| d.id != TEN);
    let again = open(&b.tmp, &b.host).model;
    assert!(again.audio.is_err() && again.status.contains("not connected"), "{}", again.status);
    assert_eq!(outs::laid(&again), Layout::Main);
    drop(again);
    b.host.0.borrow_mut().lists.outputs.push(device(TEN, "Ten-out interface", "", 2));
    let again = open(&b.tmp, &b.host).model;
    assert_eq!(outs::laid(&again), Layout::Main, "the same output come back with fewer channels");
    assert!(again.status.contains("has 2 channels, not 10"), "{}", again.status);
}

#[test]
fn an_output_that_offers_more_is_opened_again_for_them_and_back_but_not_under_a_playing_tape() {
    let mut b = desk("outs-wider");
    choose(&mut b, STAGE);
    b.record(3, 0.4);
    b.press(Control::ToStart);
    b.press(Control::Play);
    b.pull(0.05);
    let opened = |b: &Bench| b.host.0.borrow().opened.iter().map(|o| o.channels).collect::<Vec<_>>();
    let before = opened(&b).len();
    turn(&mut b, 1);
    assert_eq!((opened(&b).len(), outs::chosen(&b.m)), (before, Layout::Main), "not while the tape plays");
    b.press(Control::Stop);
    b.pull(0.05);
    turn(&mut b, 1);
    assert_eq!((outs::laid(&b.m), b.host.channels()), (Layout::Tracks, 10));
    assert_eq!(carrying(&mut b), [7, 8]);
    turn(&mut b, 1);
    assert_eq!(opened(&b)[before..], [Some(8)], "ten are open already");
    assert_eq!(carrying(&mut b), [1, 2, 9, 10]);
    turn(&mut b, -9);
    assert_eq!((opened(&b)[before..].to_vec(), b.host.channels()), (vec![Some(8), None], 2));
}

#[test]
fn a_launch_opens_the_output_wide_again_and_the_tracks_are_on_their_pairs() {
    let mut b = desk("outs-wide-launch");
    choose(&mut b, STAGE);
    b.record(2, 0.4);
    turn(&mut b, 1);
    reel_app::panel::mixdown::quit(&mut b.m);
    b.m = open(&b.tmp, &b.host).model;
    assert_eq!(b.host.0.borrow().opened.last().unwrap().channels, Some(8));
    assert_eq!((outs::laid(&b.m), b.host.channels()), (Layout::Tracks, 10));
    assert!(b.m.status.contains("3 on 5-6"), "{}", b.m.status);
    b.pull(0.3);
    assert_eq!(carrying(&mut b), [5, 6]);
}

/// Click sync needs a main out: the one turned on first stays, the other says why it is not.
#[test]
fn click_sync_and_eight_channels_refuse_each_other_in_both_orders_and_ten_takes_both() {
    let split = |b: &mut Bench| {
        b.press(Control::Tempo);
        b.m.act(Action::Turn { encoder: 1, steps: 3 });
        b.press(Control::Encoder(1));
        let said = b.m.status.clone();
        b.press(Control::Back);
        said
    };
    let mut b = desk("outs-click");
    choose(&mut b, TEN);
    turn(&mut b, 1);
    let said = split(&mut b);
    assert!(!b.m.tempo.click() && said.contains("click sync") | said.contains("Turn the"), "{said}");
    b.press(Control::Tempo);
    b.m.act(Action::Turn { encoder: 1, steps: 3 });
    assert!(b.m.status.contains("Click sync needs the main out"), "{}", b.m.status);
    b.press(Control::Back);
    turn(&mut b, 1);
    split(&mut b);
    assert!(b.m.tempo.click() && outs::laid(&b.m) == Layout::MainAndTracks);

    for (steps, want) in [(-1, Layout::Main), (1, Layout::MainAndTracks)] {
        run_cmd(&mut b.m, Cmd::Com(Page::System));
        b.m.act(Action::Turn { encoder: 0, steps: 9 });
        b.m.act(Action::Turn { encoder: 3, steps });
        assert!(b.m.status.starts_with("Not 8 with click sync on"), "{}", b.m.status);
        assert_eq!(outs::laid(&b.m), want);
        assert!(b.m.tempo.click(), "click sync stays on");
    }

    b.m.settings.set("output.channels", Some("8"));
    page::apply_output(&mut b.m);
    assert!(!b.m.tempo.click() && b.m.tempo.sync == Sync::Beat, "a layout without a main out ends click sync");
    assert!(b.m.status.contains("click sync was turned off"), "{}", b.m.status);
}

#[test]
fn the_volume_the_mixer_and_the_sound_path_say_what_they_reach() {
    let mut b = desk("outs-words");
    choose(&mut b, TEN);
    let volume = |b: &mut Bench| {
        b.m.act(Action::Turn { encoder: reel_app::panel::VOLUME, steps: -90 });
        let said = b.m.status.clone();
        b.m.act(Action::Turn { encoder: reel_app::panel::VOLUME, steps: 80 });
        said
    };
    assert!(volume(&mut b).contains("mixdowns are not changed"));
    b.press(Control::Mode(Mode::Mixer));
    assert!(!coach_line(&b.m).contains("8 channels"));
    turn(&mut b, 1);
    assert!(volume(&mut b).contains("unused"), "{}", b.m.status);
    assert!(coach_line(&b.m).contains("before the mixer"), "{}", coach_line(&b.m));
    b.m.mixer.mix.tracks[0].mute = true;
    b.m.mixer.mix.volume = 0.0;
    assert!(reel_app::panel::mixer::problems(&b.m).is_empty(), "neither keeps the tracks from going out");
    b.m.mixer.mix.volume = 80.0;
    turn(&mut b, 1);
    assert!(volume(&mut b).contains("main out on 1-2 only"), "{}", b.m.status);
    assert!(reel_app::panel::mixer::problems(&b.m).iter().any(|p| p.contains("track 1 is muted")));
}

fn text(p: &mut Panel, size: [f32; 2], dir: Option<&std::path::Path>, name: &str) -> Vec<String> {
    let (texts, _) = shot(p, size, vec![], dir, name);
    assert_fits(&texts, name);
    texts.into_iter().map(|t| t.text).collect()
}

#[test]
fn the_screens_show_what_every_pair_carries_at_every_size_in_both_looks() {
    for &skin in Skin::ALL {
        let dir = png_dir(&format!("outs-{}", skin.id()));
        let (tmp, host) = (TempDir::new(&format!("outs-shots-{}", skin.id())), FakeHost::with(wide()));
        let mut p = open(&tmp, &host);
        p.model.settings.set("panel.skin", Some(skin.id()));
        p.model.settings.set("output.device", Some(TEN));
        page::apply_output(&mut p.model);
        p.model.pages[Mode::Tape.index()] = 2;
        run_cmd(&mut p.model, Cmd::Com(Page::System));
        p.model.act(Action::Turn { encoder: 0, steps: 9 });
        let pairs: [&[(&str, &str)]; 3] = [
            &[("all", "main")],
            &[("1-2", "T1"), ("3-4", "T2"), ("5-6", "T3"), ("7-8", "T4")],
            &[("1-2", "main"), ("3-4", "T1"), ("5-6", "T2"), ("7-8", "T3"), ("9-10", "T4")],
        ];
        for (k, pairs) in pairs.iter().enumerate() {
            for (size_name, size) in SIZES {
                let what = format!("{}-{}-{size_name}", k + 1, [2, 8, 10][k]);
                let texts = text(&mut p, size, dir.as_deref(), &what);
                for (channels, carries) in *pairs {
                    let at = texts.iter().position(|t| t == channels);
                    let at = at.unwrap_or_else(|| panic!("{} {what} shows {channels}: {texts:?}", skin.id()));
                    assert_eq!(texts[at + 1], *carries, "{} {what}", skin.id());
                }
            }
            let v = View::of(&p.model);
            assert!(!v.encoders[3].dead && v.encoders[3].value == ["2", "8", "10"][k], "orange is lit");
            p.model.act(Action::Turn { encoder: 3, steps: 1 });
        }
        for (size_name, size) in SIZES {
            run_cmd(&mut p.model, Cmd::Settings);
            let at = page::rows(&p.model).iter().position(|(r, _)| *r == page::Row::Item(Item::Channels)).unwrap();
            p.model.overlay = Some(Overlay::Settings { sel: at });
            text(&mut p, size, dir.as_deref(), &format!("4-settings-{size_name}"));
            p.model.overlay = None;
        }
        p.model.act(Action::Turn { encoder: 3, steps: -1 });
        press(&mut p.model, Control::Mode(Mode::Mixer));
        for (size_name, size) in SIZES {
            text(&mut p, size, dir.as_deref(), &format!("5-mixer-8-{size_name}"));
        }
        p.model.act(Action::Press(Control::Shift));
        press(&mut p.model, Control::Mode(Mode::Mixer));
        p.model.act(Action::Release(Control::Shift));
        for (size_name, size) in SIZES {
            text(&mut p, size, dir.as_deref(), &format!("6-path-8-{size_name}"));
        }
        for (k, (id, n)) in [(FOUR, "8"), ("fake:speakers", "10")].into_iter().enumerate() {
            for (key, v) in [("output.device", id), ("output.channels_on", id), ("output.channels", n)] {
                p.model.settings.set(key, Some(v));
            }
            page::apply_output(&mut p.model);
            run_cmd(&mut p.model, Cmd::Com(Page::System));
            for (size_name, size) in SIZES {
                let texts = text(&mut p, size, dir.as_deref(), &format!("{}-short-{n}-{size_name}", 7 + k));
                assert!(texts.iter().any(|t| t.contains(&format!("{n} set")) && t.contains("stereo")), "{texts:?}");
            }
        }
        p.model.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
        p.model.act(Action::KeyUp { source: Source::Mouse });
        host.0.borrow_mut().sent.retain(|c| matches!(c, Command::Tape(TapeCmd::Play { .. })));
    }
}
