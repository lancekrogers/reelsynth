//! On a tablet: sound rests out of sight unless something is at work, a recording goes on
//! without the window, files come and go through the system, and no words name a computer's keys.

mod common;
use common::*;
use reel_app::dirs::Dirs;
use reel_app::host::{FakeHost, Host};
use reel_app::panel::export::{self, Item, What};
use reel_app::panel::{Action, Control, Mode, RowAction, Source, View, menu_entries};
use reel_app::settings::Settings;
use reel_app::system::{Record, System};
use reel_app::tablet::TabletApp;
use reel_audio::DeviceEntry;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Default)]
struct Shell {
    record: Cell<Record>,
    asked: Cell<u32>,
    inputs: RefCell<Vec<DeviceEntry>>,
    picks: Cell<u32>,
    picked: RefCell<Vec<PathBuf>>,
    shared: RefCell<Vec<PathBuf>>,
}

impl System for Shell {
    fn may_record(&self, ask: bool) -> Record {
        self.asked.set(self.asked.get() + ask as u32);
        self.record.get()
    }
    fn where_to_allow(&self) -> &'static str {
        "Settings"
    }
    fn inputs(&self) -> Vec<DeviceEntry> {
        self.inputs.borrow().clone()
    }
    fn pick_audio(&self) -> Result<(), String> {
        self.picks.set(self.picks.get() + 1);
        Ok(())
    }
    fn picked(&self) -> Vec<PathBuf> {
        self.picked.take()
    }
    fn share(&self, files: &[PathBuf]) -> Result<(), String> {
        self.shared.replace(files.to_vec());
        Ok(())
    }
}

struct Tab {
    app: TabletApp,
    host: FakeHost,
    shell: Rc<Shell>,
    dirs: Dirs,
    now: f64,
}

impl Tab {
    fn open(tmp: &TempDir) -> Tab {
        Tab::at(Dirs::on_tablet(tmp.0.join("config"), tmp.0.join("data")), lists())
    }

    fn at(dirs: Dirs, lists: reel_app::host::DeviceLists) -> Tab {
        let shell = Rc::new(Shell::default());
        shell.inputs.replace(lists.inputs.clone());
        let host = FakeHost::with(lists);
        host.0.borrow_mut().rate = 44_100;
        host.0.borrow_mut().system = Some(shell.clone());
        let mut app = TabletApp::over(Box::new(host.clone()), dirs.clone());
        app.model().learn.offer = false;
        Tab { app, host, shell, dirs, now: 0.0 }
    }

    fn sounding(&self) -> bool {
        self.host.output_rate().is_some()
    }

    fn tick(&mut self, secs: f64) {
        self.now += secs;
        let now = self.now;
        self.app.model().act(Action::Tick(now));
    }

    fn pull(&mut self, secs: f64) {
        for _ in 0..(secs / 0.05) as usize {
            self.host.render(2205);
            self.tick(0.05);
        }
    }

    fn press(&mut self, c: Control) {
        press(self.app.model(), c);
    }

    fn row(&mut self, label: &str) {
        let list = self.view().list.expect("a list");
        let i = list.rows.iter().position(|r| r.label.contains(label));
        let i = i.unwrap_or_else(|| panic!("no row {label:?} in {:?}", list.rows));
        self.app.model().act(Action::Row(RowAction::Tap(i)));
    }

    fn view(&mut self) -> View {
        View::of(self.app.model())
    }

    fn status(&mut self) -> String {
        self.app.model().status.clone()
    }

    fn sample_a_file(&mut self) {
        reel_app::panel::run_cmd(self.app.model(), reel_app::panel::Cmd::Sample);
        self.app.model().act(Action::Turn { encoder: 0, steps: 1 });
        self.app.model().act(Action::Turn { encoder: 0, steps: 1 });
        assert!(self.view().list.is_some(), "{}", self.status());
    }

    fn record(&mut self) {
        self.press(Control::Mode(Mode::Tape));
        if self.app.model().tape.count_in {
            reel_app::panel::run_cmd(self.app.model(), reel_app::panel::Cmd::CountIn);
        }
        self.press(Control::Rec);
        self.pull(0.05);
        self.press(Control::Play);
        self.app.model().act(Action::KeyDown { key: 4, source: Source::Mouse, position: None });
        self.pull(0.5);
        assert!(self.app.model().tape.live.recording.is_some(), "{}", self.status());
    }
}

fn wav(path: &std::path::Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let frames: Vec<[f32; 2]> = (0..9600).map(|i| [(i as f32 * 0.05).sin() * 0.5; 2]).collect();
    reel_dsp::wav::write_export(path, &frames, 48_000).unwrap();
}

#[test]
fn out_of_sight_with_nothing_at_work_sound_and_microphone_rest_and_everything_is_kept() {
    let tmp = TempDir::new("tablet-rest");
    let mut t = Tab::open(&tmp);
    t.app.model().act(Action::KeyDown { key: 4, source: Source::Mouse, position: None });
    t.press(Control::OctaveUp);
    let octave = t.app.model().octave;
    t.app.background();
    assert!(!t.sounding());
    assert!(t.host.0.borrow().input_open.is_none());
    assert!(t.view().held.is_empty(), "a key held is let go");
    assert!(!t.app.watch(), "nothing left to look after");
    let (kept, _) = Settings::load(&t.dirs.settings_file());
    assert_eq!(kept.get("session.octave"), Some(octave.to_string().as_str()));
    t.app.foreground().unwrap();
    assert!(t.sounding());
}

#[test]
fn a_recording_goes_on_out_of_sight_and_the_sound_rests_once_it_ends() {
    let tmp = TempDir::new("tablet-record");
    let mut t = Tab::open(&tmp);
    t.record();
    t.app.background();
    assert!(t.sounding(), "the tape still turns");
    for _ in 0..20 * 60 {
        t.host.render(2205);
    }
    assert!(t.app.watch(), "still recording a minute later, with no window all that time");
    t.press(Control::Stop);
    for _ in 0..20 {
        t.host.render(2205);
        t.host.settle();
        t.app.watch();
    }
    assert!(!t.sounding());
    let taken = reel_core::bounce::tape_end(&t.app.model().tape.tape);
    assert!(taken > 60 * 44_100, "all of it is on the tape: {taken} frames");
}

#[test]
fn coming_back_while_the_tape_turns_leaves_the_sound_alone() {
    let tmp = TempDir::new("tablet-back");
    let mut t = Tab::open(&tmp);
    t.record();
    let opened = t.host.0.borrow().opened.len();
    t.app.background();
    t.app.foreground().unwrap();
    t.pull(0.2);
    assert!(t.app.model().tape.live.recording.is_some());
    assert_eq!(t.host.0.borrow().opened.len(), opened);
}

#[test]
fn an_output_the_system_took_away_is_opened_again() {
    let tmp = TempDir::new("tablet-lost");
    let mut t = Tab::open(&tmp);
    t.tick(0.1);
    let opened = t.host.0.borrow().opened.len();
    t.host.0.borrow_mut().lost = true;
    t.tick(0.1);
    t.tick(0.1);
    assert_eq!(t.host.0.borrow().opened.len(), opened + 1, "once, not on every pass");
    t.tick(1.1);
    assert_eq!(t.host.0.borrow().opened.len(), opened + 2, "and tried again a second later");
    t.host.0.borrow_mut().lost = false;
    t.tick(1.1);
    t.tick(1.1);
    assert_eq!(t.host.0.borrow().opened.len(), opened + 2);
}

#[test]
fn an_update_that_moves_the_apps_folder_does_not_lose_where_things_are() {
    let tmp = TempDir::new("tablet-moved");
    let (old, new) = (tmp.0.join("a"), tmp.0.join("b"));
    let mut t = Tab::at(Dirs::on_tablet(old.join("config"), old.join("data")), lists());
    let m = t.app.model();
    let elsewhere = tmp.0.join("ab/data");
    m.settings.set("samples.folder", Some(&old.join("data/imports").to_string_lossy()));
    m.settings.set("export.folder", Some(&old.join("data/exports/live").to_string_lossy()));
    m.settings.set("test.elsewhere", Some(&elsewhere.to_string_lossy()));
    t.app.hide();
    drop(t);
    std::fs::rename(&old, &new).unwrap();
    let mut t = Tab::at(Dirs::on_tablet(new.join("config"), new.join("data")), lists());
    let s = &t.app.model().settings;
    assert_eq!(s.get("samples.folder"), Some(&*new.join("data/imports").to_string_lossy()));
    assert_eq!(s.get("export.folder"), Some(&*new.join("data/exports/live").to_string_lossy()));
    assert_eq!(s.get("test.elsewhere"), Some(&*elsewhere.to_string_lossy()));
}

#[test]
fn the_first_input_is_used_unasked_once_the_person_allows_it() {
    let tmp = TempDir::new("tablet-mic");
    let mut t = Tab::open(&tmp);
    t.shell.record.set(Record::Asking);
    t.host.0.borrow_mut().input_trouble = None;
    reel_app::panel::run_cmd(t.app.model(), reel_app::panel::Cmd::Sample);
    assert_eq!(t.host.0.borrow().inputs_opened.last().map(String::as_str), Some("fake:mic"));
    let before = t.host.0.borrow().inputs_opened.len();
    t.tick(0.1);
    assert_eq!(t.host.0.borrow().inputs_opened.len(), before, "waits for the answer");
    t.shell.record.set(Record::Allowed);
    t.tick(0.1);
    t.tick(0.1);
    assert_eq!(t.host.0.borrow().inputs_opened.len(), before + 1, "then opens by itself, once");
    assert!(t.status().starts_with("Hold a key to record"), "{}", t.status());
}

#[test]
fn an_input_whose_number_changed_is_found_by_name() {
    let tmp = TempDir::new("tablet-ids");
    let mut t = Tab::open(&tmp);
    let m = t.app.model();
    m.settings.set("input.device", Some("gone:7"));
    m.settings.set("input.label", Some("USB audio interface"));
    reel_app::panel::run_cmd(m, reel_app::panel::Cmd::Sample);
    assert_eq!(t.host.0.borrow().inputs_opened.last().map(String::as_str), Some("fake:usb-in"));
}

#[test]
fn a_keyboard_plugged_in_plays_until_another_is_chosen() {
    let tmp = TempDir::new("tablet-midi");
    let mut found = lists();
    let keys = found.midi.clone();
    found.midi = vec![device("net", "Network Session 1", "", 0)];
    let mut t = Tab::at(Dirs::on_tablet(tmp.0.join("c"), tmp.0.join("d")), found);
    t.tick(1.1);
    assert_eq!(t.host.0.borrow().midi_open, None, "MIDI over the network is not a keyboard");
    t.host.0.borrow_mut().lists.midi.extend(keys);
    t.tick(1.1);
    assert_eq!(t.host.0.borrow().midi_open.as_deref(), Some("fake-midi-1"));
    t.host.0.borrow_mut().lists.midi = vec![device("two", "Other keys", "", 0)];
    t.tick(1.1);
    assert_eq!(t.host.0.borrow().midi_open.as_deref(), Some("two"));
    let m = t.app.model();
    m.settings.set("midi.input", Some("off"));
    m.settings.set("midi.auto", None);
    reel_app::panel::settings_page::apply_midi(m);
    t.tick(1.1);
    assert_eq!(t.host.0.borrow().midi_open, None, "off stays off");
}

#[test]
fn a_wav_from_another_app_is_copied_in_heard_and_loaded() {
    let tmp = TempDir::new("tablet-import");
    let mut t = Tab::open(&tmp);
    t.sample_a_file();
    t.row("Get a WAV file");
    assert_eq!(t.shell.picks.get(), 1);
    let from = tmp.0.join("inbox/kick.wav");
    for _ in 0..2 {
        wav(&from);
        t.shell.picked.borrow_mut().push(from.clone());
        t.tick(0.1);
        assert!(!from.exists(), "the system's copy is cleared away");
    }
    let imports = t.dirs.data.join("imports");
    assert!(imports.join("kick.wav").exists() && imports.join("kick (2).wav").exists(), "never over another");
    t.row("kick.wav");
    assert!(t.status().starts_with("Playing kick.wav"), "{}", t.status());
    t.row("kick.wav");
    assert!(t.status().starts_with("Loaded"), "{}", t.status());
}

#[test]
fn what_is_no_wav_is_refused_in_words() {
    let tmp = TempDir::new("tablet-mp3");
    let mut t = Tab::open(&tmp);
    let from = tmp.0.join("inbox/song.mp3");
    wav(&from);
    t.shell.picked.borrow_mut().push(from.clone());
    t.tick(0.1);
    assert!(t.status().contains("song.mp3 is not a WAV file"), "{}", t.status());
    assert!(!t.dirs.data.join("imports/song.mp3").exists());
}

#[test]
fn an_export_can_be_sent_and_stays_inside_the_apps_folder() {
    let tmp = TempDir::new("tablet-export");
    let mut t = Tab::open(&tmp);
    t.record();
    t.press(Control::Stop);
    for _ in 0..20 {
        t.pull(0.05);
        t.host.settle();
    }
    export::open(t.app.model(), What::Tracks);
    let rows = t.view().list.unwrap().rows;
    assert!(rows[0].label.ends_with("to reelsynth/exports"), "{}", rows[0].label);
    assert!(!rows.iter().any(|r| r.label.starts_with("Up to")), "nothing above it can be seen by a person");
    export::run(t.app.model(), Item::Here);
    t.row("Send them");
    let shared = t.shell.shared.borrow().clone();
    assert_eq!(shared.len(), 4, "{}", t.status());
    assert!(shared.iter().all(|p| p.starts_with(&t.dirs.exports) && p.exists()));
}

#[test]
fn no_row_or_line_names_a_computers_key() {
    let tmp = TempDir::new("tablet-words");
    let mut t = Tab::open(&tmp);
    let keyish = |s: &str| {
        ["Esc", "Ctrl", "Space", "Shift+", "Alt+", "F1", "F5", "F7", "F9", "A to K", "or R", "Enter", "computer's"]
            .iter()
            .any(|k| s.contains(k))
    };
    for mode in Mode::ALL {
        t.press(Control::Mode(mode));
        let v = t.view();
        assert!(!keyish(&v.coach) && !keyish(&v.status), "{} / {}", v.coach, v.status);
        for (_, r) in menu_entries(t.app.model()) {
            assert!(!keyish(&r.detail), "{}: {}", r.label, r.detail);
        }
        t.press(Control::Menu);
        let v = t.view();
        assert!(!keyish(&v.coach), "{}", v.coach);
        t.press(Control::Menu);
    }
}

#[test]
fn a_no_to_the_microphone_is_taken_for_an_answer() {
    let tmp = TempDir::new("tablet-refused");
    let mut t = Tab::open(&tmp);
    t.shell.record.set(Record::Asking);
    reel_app::panel::run_cmd(t.app.model(), reel_app::panel::Cmd::Sample);
    let asked = t.shell.asked.get();
    t.shell.record.set(Record::Refused);
    t.tick(0.1);
    assert!(t.status().contains("turn it on in Settings"), "{}", t.status());
    assert!(t.view().coach.contains("turn it on in Settings"), "{}", t.view().coach);
    t.app.background();
    t.app.foreground().unwrap();
    t.tick(1.1);
    assert_eq!(t.shell.asked.get(), asked, "only a press asks again");
    t.app.background();
    t.shell.record.set(Record::Allowed);
    let opened = t.host.0.borrow().inputs_opened.len();
    t.app.foreground().unwrap();
    assert!(t.host.0.borrow().inputs_opened.len() > opened, "allowed in Settings meanwhile");
}

#[test]
fn no_sound_input_stays_none_until_one_is_chosen() {
    let tmp = TempDir::new("tablet-none");
    let mut t = Tab::open(&tmp);
    let row = reel_app::panel::settings_page::rows(t.app.model())
        .iter()
        .position(|(_, r)| r.label == "None")
        .expect("a row for no input");
    reel_app::panel::settings_page::activate(t.app.model(), row);
    let rows = reel_app::panel::settings_page::rows(t.app.model());
    assert!(rows[row].1.mark && !rows.iter().any(|(_, r)| r.label.contains("off (not")), "{rows:?}");
    reel_app::panel::run_cmd(t.app.model(), reel_app::panel::Cmd::Sample);
    assert!(t.host.0.borrow().inputs_opened.is_empty());
    assert!(t.view().coach.contains("No sound input is chosen"), "{}", t.view().coach);
}

#[test]
fn a_chosen_output_is_known_by_name_and_the_tablets_own_plays_while_it_is_gone() {
    let tmp = TempDir::new("tablet-output");
    let mut t = Tab::open(&tmp);
    let last = |t: &Tab| t.host.0.borrow().opened.last().unwrap().device.clone();
    t.host.0.borrow_mut().lists.outputs = vec![device("new:9", "USB thing", "", 2)];
    t.app.model().settings.set("output.device", Some("old:3"));
    t.app.model().settings.set("output.label", Some("USB thing"));
    reel_app::panel::settings_page::apply_output(t.app.model());
    assert_eq!(last(&t).as_deref(), Some("new:9"));
    t.host.0.borrow_mut().lists.outputs.clear();
    reel_app::panel::settings_page::apply_output(t.app.model());
    assert_eq!(last(&t), None);
    assert_eq!(t.app.model().settings.get("output.label"), Some("USB thing"), "still the one chosen");
}

#[test]
fn lessons_practise_in_the_apps_own_folder_and_leave_nothing_there() {
    let tmp = TempDir::new("tablet-lesson");
    let mut t = Tab::open(&tmp);
    let practice = t.dirs.config.join("practice");
    assert_eq!(t.app.model().learn.practice.as_ref(), Some(&practice));
    std::fs::create_dir_all(practice.join("left-open")).unwrap();
    drop(t);
    Tab::open(&tmp);
    assert!(!practice.exists());
}
