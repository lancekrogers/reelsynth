mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::settings_page::{self, Row};
use reel_app::panel::{Action, Control, Mode, Model, Overlay, SAVE_DELAY};
use reel_app::settings::{Loaded, Settings};

#[test]
fn settings_round_trip_and_keep_unknown_keys() {
    let tmp = TempDir::new("set");
    let file = tmp.dirs().settings_file();
    let mut s = Settings::default();
    s.set("output.device", Some("fake:usb-out"));
    s.set("output.label", Some("USB = audio # interface"));
    s.save(&file).unwrap();
    let (back, how) = Settings::load(&file);
    assert!(matches!(how, Loaded::Read));
    assert_eq!(back, s);
    let text = std::fs::read_to_string(&file).unwrap() + "future.thing = 7\n";
    std::fs::write(&file, text).unwrap();
    let (mut back, _) = Settings::load(&file);
    back.set("keys.velocity", Some("80"));
    back.save(&file).unwrap();
    let (again, _) = Settings::load(&file);
    assert_eq!(again.get("future.thing"), Some("7"), "a key this version does not know is kept");
    assert_eq!(again.get("keys.velocity"), Some("80"));
}

#[test]
fn an_unreadable_settings_file_is_moved_aside_and_defaults_used() {
    let tmp = TempDir::new("bad");
    let d = tmp.dirs();
    std::fs::create_dir_all(&d.config).unwrap();
    std::fs::write(d.settings_file(), b"\xff\xfe not settings at all\n").unwrap();
    let m = open(&tmp, &FakeHost::with(lists())).model;
    assert!(m.status.contains("unreadable"), "{}", m.status);
    assert!(d.config.join("settings.bad").exists());
    assert!(!d.settings_file().exists() || Settings::load(&d.settings_file()).1 == Loaded::Read);
    assert_eq!(m.mode, Mode::Synth, "defaults are used");
    std::fs::write(d.settings_file(), "garbage\n").unwrap();
    let (_, how) = Settings::load(&d.settings_file());
    assert!(matches!(how, Loaded::Quarantined { .. }));
    assert!(d.config.join("settings.bad.1").exists(), "a second bad file does not overwrite the first");
}

#[test]
fn changes_are_saved_a_moment_later_and_a_plain_launch_reopens_them() {
    let tmp = TempDir::new("reopen");
    let host = FakeHost::with(lists());
    let mut m = open(&tmp, &host).model;
    press(&mut m, Control::Mode(Mode::Drum));
    press(&mut m, Control::Sound(2));
    press(&mut m, Control::OctaveUp);
    press(&mut m, Control::T(1));
    m.act(Action::Turn { encoder: 2, steps: -7 });
    let sound = m.sound().clone();
    let t = m.now;
    m.act(Action::Tick(t + SAVE_DELAY * 0.5));
    assert!(!tmp.dirs().settings_file().exists(), "not written on every change");
    m.act(Action::Tick(t + SAVE_DELAY + 0.1));
    assert!(tmp.dirs().settings_file().exists(), "written a moment after the change");
    let again = open(&tmp, &host).model;
    assert_eq!((again.mode, again.sound_mode, again.octave, again.page()), (Mode::Drum, Mode::Drum, 1, 1));
    assert_eq!(again.bank().selected(), 2);
    assert_eq!(again.sound(), &sound, "the edited sound comes back as it was left");
}

#[test]
fn nothing_is_written_outside_the_given_folders() {
    let tmp = TempDir::new("where");
    let host = FakeHost::with(lists());
    let mut m: Model = open(&tmp, &host).model;
    settings_page::open(&mut m);
    let usb = settings_page::rows(&m).iter().position(|(r, _)| *r == Row::Output(Some("fake:usb-out".into()))).unwrap();
    settings_page::activate(&mut m, usb);
    reel_app::panel::run_cmd(&mut m, reel_app::panel::Cmd::Save);
    m.save_now();
    let files = tmp.files();
    assert!(files.iter().all(|f| f.starts_with("config/") || f.starts_with("data/")), "{files:?}");
    assert!(files.contains(&"config/settings".to_string()), "{files:?}");
    assert!(files.iter().any(|f| f.starts_with("data/slots/")));
    assert!(files.iter().any(|f| f.starts_with("data/sounds/")));
    let env = |k: &str| match k {
        "REELSYNTH_CONFIG_DIR" => Some(tmp.0.join("c").display().to_string()),
        "REELSYNTH_DATA_DIR" => Some(tmp.0.join("d").display().to_string()),
        "HOME" => Some("/nonexistent-home".into()),
        _ => None,
    };
    let d = reel_app::dirs::resolve(reel_app::dirs::Platform::current(), &env).unwrap();
    assert_eq!((d.config.clone(), d.data.clone()), (tmp.0.join("c"), tmp.0.join("d")));
    assert!(reel_app::dirs::is_scratch(&d, &env));
}

#[test]
fn a_chosen_output_persists_and_a_missing_one_is_shown_never_replaced() {
    let tmp = TempDir::new("devices");
    let host = FakeHost::with(lists());
    let mut m = open(&tmp, &host).model;
    settings_page::open(&mut m);
    let usb = settings_page::rows(&m).iter().position(|(r, _)| *r == Row::Output(Some("fake:usb-out".into()))).unwrap();
    m.act(Action::Row(reel_app::panel::RowAction::Tap(usb)));
    assert_eq!(m.audio.as_ref().unwrap().id, "fake:speakers", "the first tap only highlights");
    m.act(Action::Row(reel_app::panel::RowAction::Tap(usb)));
    assert_eq!(m.audio.as_ref().unwrap().id, "fake:usb-out", "the second tap chooses it");
    let (row, list_row) = settings_page::rows(&m)[usb].clone();
    assert!(list_row.mark && matches!(row, Row::Output(_)), "the choice is marked inline");
    m.save_now();

    let reopened = open(&tmp, &host).model;
    assert_eq!(reopened.audio.as_ref().unwrap().id, "fake:usb-out");

    let mut gone = lists();
    gone.outputs.retain(|d| d.id != "fake:usb-out");
    let host2 = FakeHost::with(gone);
    let mut m = open(&tmp, &host2).model;
    assert!(m.audio.is_err(), "a missing chosen output is not replaced by the default");
    assert!(host2.0.borrow().opened.iter().all(|o| o.device.as_deref() == Some("fake:usb-out")));
    settings_page::open(&mut m);
    let rows = settings_page::rows(&m);
    let missing = rows.iter().find(|(_, r)| r.label.contains("not connected")).expect("missing device listed");
    assert!(missing.1.mark && missing.1.dim && missing.1.label.starts_with("USB audio interface"));
    assert!(matches!(m.overlay, Some(Overlay::Settings { .. })));
    let dir = png_dir("settings");
    let mut p = reel_app::ui::Panel::new(m);
    p.clock = false;
    for (name, size) in SIZES {
        let (texts, _) = shot(&mut p, size, vec![], dir.as_deref(), &format!("missing-output-{name}"));
        assert_fits(&texts, name);
    }
}

#[test]
fn settings_rows_change_with_left_and_right() {
    let tmp = TempDir::new("change");
    let mut m = open(&tmp, &FakeHost::with(lists())).model;
    settings_page::open(&mut m);
    let find = |m: &Model, r: Row| settings_page::rows(m).iter().position(|(x, _)| *x == r).unwrap();
    let b = find(&m, Row::Buffer);
    settings_page::change(&mut m, b, 2);
    assert_eq!(m.settings.get("output.buffer"), Some("128"));
    assert_eq!(m.audio.as_ref().unwrap().buffer_frames, Some(128), "the granted buffer is shown");
    let kv = find(&m, Row::KeyVelocity);
    settings_page::change(&mut m, kv, -3);
    assert_eq!(m.key_velocity(), 0.7);
    for _ in 0..20 {
        settings_page::change(&mut m, kv, -1);
    }
    assert_eq!(m.key_velocity(), 0.1, "computer keys never go silent");
    let usb_in = find(&m, Row::Input(Some("fake:usb-in".into())));
    settings_page::activate(&mut m, usb_in);
    let ch = find(&m, Row::InputChannels);
    settings_page::change(&mut m, ch, 1);
    assert!(settings_page::rows(&m)[ch].1.detail == "3-4", "{:?}", settings_page::rows(&m)[ch].1);
    settings_page::change(&mut m, ch, 1);
    assert_eq!(settings_page::rows(&m)[ch].1.detail, "3-4", "a four-channel input has two pairs");
}

#[test]
fn a_save_that_fails_says_so() {
    let tmp = TempDir::new("nosave");
    std::fs::write(tmp.0.join("config"), "a file where the folder should be").unwrap();
    let mut m = open(&tmp, &FakeHost::with(lists())).model;
    press(&mut m, Control::OctaveUp);
    let t = m.now;
    m.act(Action::Tick(t + SAVE_DELAY + 0.1));
    assert!(m.save_error.is_some());
    assert!(m.status.starts_with("Not saved:"), "{}", m.status);
}

#[test]
fn one_port_chosen_for_midi_in_and_out_is_warned_about() {
    let tmp = TempDir::new("same-port");
    let mut l = lists();
    l.midi_outputs.push(device("fake-midi-out-keys", "Keys 25", "", 0));
    let host = FakeHost::with(l);
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    settings_page::open(m);
    let pick = |m: &mut Model, row: fn(&Row) -> bool, label: &str| {
        let i = settings_page::rows(m).iter().position(|(r, l)| row(r) && l.label == label).expect(label);
        settings_page::activate(m, i);
    };
    let warned = |m: &Model| settings_page::rows(m).iter().any(|(_, l)| l.label == "Warning");
    pick(m, |r| matches!(r, Row::Midi(Some(_))), "Keys 25");
    pick(m, |r| matches!(r, Row::MidiOut(Some(_))), "Sound module");
    assert!(!warned(m), "different ports: no warning");
    pick(m, |r| matches!(r, Row::MidiOut(Some(_))), "Keys 25");
    assert!(settings_page::same_midi_port(m));
    let w = settings_page::rows(m).into_iter().find(|(_, l)| l.label == "Warning").expect("a warning row");
    assert!(w.1.detail.contains("come back in"), "{}", w.1.detail);
    pick(m, |r| matches!(r, Row::MidiOut(None)), "Off");
    assert!(!warned(m), "the warning goes once the output is off");
}

#[test]
fn settings_show_how_the_output_keeps_time() {
    let tmp = TempDir::new("timing");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    settings_page::open(&mut p.model);
    let before = settings_page::rows(&p.model).into_iter().find(|(_, l)| l.label == "Timing").expect("a timing row");
    assert!(before.1.detail.ends_with("nothing played yet"), "{}", before.1.detail);
    host.render(4096);
    let m = &mut p.model;
    let row = settings_page::rows(m).into_iter().find(|(_, l)| l.label == "Timing").expect("a timing row");
    let d = row.1.detail;
    assert!(d.contains("ms a buffer") && d.contains("longest callback") && d.contains("late of"), "{d}");
    assert!(d.contains("priority not started"), "the null backend never asks for a priority: {d}");
    reel_app::host::Host::close_output(&mut host.clone());
    m.audio = Err("closed".into());
    assert!(!settings_page::rows(m).iter().any(|(_, l)| l.label == "Timing"), "no timing without an output");
}

#[test]
fn an_output_given_at_launch_is_used_and_kept() {
    let tmp = TempDir::new("launch-output");
    let host = FakeHost::with(lists());
    let set = vec![("output.device".to_string(), "fake:usb-out".to_string()), ("output.buffer".into(), "128".into())];
    let mut m = reel_app::session::open_with(Box::new(host.clone()), Some(tmp.dirs()), 0.0, &set);
    let info = m.audio.as_ref().unwrap();
    assert_eq!((info.id.as_str(), info.buffer_frames), ("fake:usb-out", Some(128)));
    assert_eq!(host.0.borrow().opened.len(), 1, "the output opens once, already the chosen one");
    m.save_now();
    let again = reel_app::session::open(Box::new(FakeHost::with(lists())), Some(tmp.dirs()), 0.0);
    assert_eq!(again.audio.as_ref().unwrap().id, "fake:usb-out", "and it is kept");
}

#[test]
fn a_missing_output_given_at_launch_is_shown_by_its_own_id_not_the_old_name() {
    let tmp = TempDir::new("launch-missing");
    let host = FakeHost::with(lists());
    let mut m = reel_app::session::open(Box::new(host.clone()), Some(tmp.dirs()), 0.0);
    settings_page::open(&mut m);
    m.settings.set("output.device", Some("fake:usb-out"));
    m.settings.set("output.label", Some("USB audio interface"));
    m.save_now();
    let set = vec![("output.device".to_string(), "fake:typo".to_string())];
    let mut m = reel_app::session::open_with(Box::new(FakeHost::with(lists())), Some(tmp.dirs()), 0.0, &set);
    settings_page::open(&mut m);
    let rows = settings_page::rows(&m);
    let missing = rows.iter().find(|(_, l)| l.label.contains("not connected")).expect("the missing output is listed");
    assert_eq!(missing.1.label, "fake:typo (not connected)");
}
