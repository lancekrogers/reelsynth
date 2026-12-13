//! Quit and come back: a plain quit reopens exactly where the session was left, a quit in the
//! middle of recording keeps what was recorded, and a killed app (a real process, killed)
//! loses nothing that was on its way to disk.

mod common;
use common::*;
use reel_app::dirs::Dirs;
use reel_app::host::FakeHost;
use reel_app::panel::mixdown::{self, Item};
use reel_app::panel::{Action, Control, Mode, Model, Source};
use std::path::Path;
use std::time::{Duration, Instant};

const SR: f64 = 44_100.0;
const CHILD: &str = "REELSYNTH_TEST_KILLED_DIR";

struct Session {
    m: Model,
    host: FakeHost,
    now: f64,
}

impl Session {
    fn open(dir: &Path, host: FakeHost) -> Session {
        host.0.borrow_mut().rate = SR as u32;
        let m = reel_app::session::open(Box::new(host.clone()), Some(Dirs::under(dir)), 0.0);
        Session { m, host, now: 0.0 }
    }

    fn count_in_off(&mut self) {
        self.press(Control::Mode(Mode::Tape));
        if self.m.tape.count_in {
            reel_app::panel::run_cmd(&mut self.m, reel_app::panel::Cmd::CountIn);
        }
    }

    fn pull(&mut self, secs: f64) {
        let mut left = (secs * SR) as usize;
        while left > 0 {
            let n = left.min(2048);
            self.host.render(n);
            left -= n;
            self.now += n as f64 / SR;
            self.m.act(Action::Tick(self.now));
        }
    }

    fn press(&mut self, c: Control) {
        press(&mut self.m, c);
    }

    fn note(&mut self, on: bool) {
        self.m.act(if on {
            Action::KeyDown { key: 4, source: Source::Mouse, position: None }
        } else {
            Action::KeyUp { source: Source::Mouse }
        });
    }

    fn settle(&mut self) {
        for _ in 0..20 {
            self.pull(0.05);
            self.host.settle();
        }
    }

    /// Starts recording `secs` of a held note on track `t`, and stops it if `stop`.
    fn record(&mut self, t: usize, secs: f64, stop: bool) {
        self.press(Control::T(t));
        self.press(Control::Rec);
        self.pull(0.02);
        self.press(Control::Play);
        self.note(true);
        self.pull(secs);
        if stop {
            self.note(false);
            self.press(Control::Stop);
            self.settle();
        }
    }

    fn mixdown(&mut self) {
        mixdown::open(&mut self.m);
        mixdown::run(&mut self.m, Item::Record);
        if self.m.mixdown.asking {
            mixdown::run(&mut self.m, Item::Overwrite(true));
        }
        assert!(self.m.mixdown.recording, "{}", self.m.status);
    }
}

fn wav_frames(p: &Path) -> usize {
    let r = hound::WavReader::open(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    r.duration() as usize
}

fn peak(x: &[[f32; 2]]) -> f32 {
    x.iter().fold(0.0, |a, f| a.max(f[0].abs()).max(f[1].abs()))
}

#[test]
fn quit_and_come_back() {
    let host = FakeHost::with(lists());
    host.0.borrow_mut().rate = SR as u32;
    let mut w = Walk::new("walk-return", host);
    let mut s = Session {
        m: std::mem::replace(&mut w.p.model, Model::new(Box::new(FakeHost::default()))),
        host: w.host.clone(),
        now: 0.0,
    };
    s.count_in_off();
    reel_app::panel::tape::ensure_disk(&mut s.m).unwrap();
    s.record(0, 1.0, true);
    s.record(1, 1.0, true);
    s.press(Control::ToStart);
    s.press(Control::Play);
    s.pull(0.6);
    s.press(Control::Stop);
    s.settle();
    w.p.model = s.m;

    w.step("mixer", "MIXER", Press::Control(Control::Mode(Mode::Mixer)));
    w.step("track-2-down", "track 2", Press::Encoder(1, -12));
    w.step("eq", "T2", Press::Control(Control::T(1)));
    w.step("eq-low-up", "low", Press::Encoder(0, 10));
    w.step("menu", "MENU", Press::Control(Control::Menu));
    w.step("mixdowns", "Mixdowns: record what you hear", Press::Row("Mixdowns: record what you hear"));
    w.step("record", "Record mixdown 1", Press::Row("Record mixdown 1"));
    for _ in 0..30 {
        w.host.render(1470);
        w.p.model.act(Action::Tick(w.p.model.now + 1.0 / 30.0));
    }
    let (before_mix, before_page) = (w.p.model.mixer.mix, w.p.model.page());
    let head = w.p.model.tape.live.head;
    let names: Vec<String> = (0..4).map(|t| reel_app::panel::mixer::track_label(&w.p.model, t)).collect();
    assert!(names[0] != "track 1" && names[1] != "track 2", "recorded tracks are named for their sound: {names:?}");

    w.reopen("reopened", FakeHost::with(lists()));
    let m = &w.p.model;
    assert!(w.shows("low") && w.shows("+5.0 dB"), "the EQ page is on screen as it was left");
    assert_eq!(m.mode, Mode::Mixer, "the mode comes back");
    assert_eq!(m.page(), before_page, "the mixer page comes back");
    assert_eq!(m.mixer.mix, before_mix, "every mixer setting comes back");
    assert!((m.tape.live.head - head).abs() < 1.0, "the tape is where it was: {} {head}", m.tape.live.head);
    assert_eq!(m.tape.tape.tracks[0].takes.len(), 1);
    assert_eq!(m.tape.tape.tracks[1].takes.len(), 1);
    for (t, name) in names.iter().enumerate() {
        assert_eq!(&reel_app::panel::mixer::track_label(m, t), name, "track names come back");
    }
    assert!(!m.status.contains("Recovered"), "a plain quit recovers nothing: {}", m.status);
    let kept = mixdown::path(m, 0).unwrap();
    assert!(wav_frames(&kept) > 40_000, "the mixdown recording at quit was stored whole");
    w.step("levels", "T1 mixer", Press::Control(Control::T(0)));
    let v = reel_app::panel::View::of(&w.p.model);
    let strips: Vec<String> = v.mixer.expect("the mixer picture").strips.iter().map(|s| s.name.clone()).collect();
    assert_eq!(strips, names, "the mixer shows the sound names again");
    let heard = w.host.render(4800);
    assert!(w.p.model.audio.is_ok(), "the output opens again");
    drop(heard);

    w.step("tape", "TAPE", Press::Control(Control::Mode(Mode::Tape)));
    w.step("play", "PLAY", Press::Control(Control::Play));
    let pcm = w.host.render(SR as usize / 2);
    assert!(pcm.iter().any(|v| v.abs() > 0.01), "the tape plays after coming back");
    w.step("stop", "STOP", Press::Control(Control::Stop));
    w.finish();
}

#[test]
fn quitting_while_recording_keeps_the_take() {
    let tmp = TempDir::new("quit-rec");
    let mut s = Session::open(&tmp.0, FakeHost::with(lists()));
    s.count_in_off();
    reel_app::panel::tape::ensure_disk(&mut s.m).unwrap();
    s.mixdown();
    s.record(2, 1.2, false);
    mixdown::quit(&mut s.m);
    let again = Session::open(&tmp.0, FakeHost::with(lists()));
    assert!(again.m.status.contains("of track 3, still recording when the app last stopped"), "{}", again.m.status);
    assert_eq!(again.m.tape.tape.tracks[2].takes.len(), 1);
    let end = reel_core::bounce::tape_end(&again.m.tape.tape);
    assert!(end as f64 > 1.0 * reel_tape::RATE as f64, "the take holds what was recorded: {end}");
    assert!(wav_frames(&mixdown::path(&again.m, 0).unwrap()) > 40_000);
}

/// Run only as the child of `a_killed_app_loses_nothing`: records, then waits to be killed.
#[test]
fn killed_child() {
    let Some(dir) = std::env::var_os(CHILD) else { return };
    let dir = std::path::PathBuf::from(dir);
    let mut s = Session::open(&dir, FakeHost::with(lists()));
    s.count_in_off();
    reel_app::panel::tape::ensure_disk(&mut s.m).unwrap();
    s.record(0, 1.0, true);
    s.press(Control::Mode(Mode::Mixer));
    s.m.act(Action::Turn { encoder: 0, steps: -15 });
    s.press(Control::Mode(Mode::Tape));
    s.press(Control::ToStart);
    s.mixdown();
    s.record(1, 1.5, false);
    s.pull(reel_app::panel::SAVE_DELAY + 0.2);
    s.host.settle();
    let level = s.m.mixer.mix.tracks[0].level;
    std::fs::write(dir.join("ready"), level.to_string()).unwrap();
    loop {
        s.pull(0.02);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_killed_app_loses_nothing() {
    let tmp = TempDir::new("killed");
    let exe = std::env::current_exe().unwrap();
    let mut child = std::process::Command::new(exe)
        .args(["killed_child", "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, &tmp.0)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let ready = tmp.0.join("ready");
    let start = Instant::now();
    while !ready.exists() {
        if start.elapsed() > Duration::from_secs(300) || child.try_wait().unwrap().is_some() {
            let _ = child.kill();
            panic!("the child never got ready");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(200));
    child.kill().unwrap();
    child.wait().unwrap();
    let level: f32 = std::fs::read_to_string(&ready).unwrap().parse().unwrap();
    std::fs::remove_file(&ready).unwrap();

    let host = FakeHost::with(lists());
    let mut s = Session::open(&tmp.0, host);
    let status = s.m.status.clone();
    assert!(status.contains("of track 2, still recording when the app last stopped"), "{status}");
    assert!(status.contains("Recovered mixdown 1"), "{status}");
    let m = &s.m;
    assert_eq!(m.mixer.mix.tracks[0].level, level, "the mix saved a moment before the kill comes back");
    assert_eq!(m.tape.tape.tracks[0].takes.len(), 1, "the finished take is kept");
    assert_eq!(m.tape.tape.tracks[1].takes.len(), 1, "the take being recorded is recovered");
    let end = reel_core::bounce::tape_end(&m.tape.tape);
    let first = reel_core::bounce::track(&m.tape.tape, 0, end).unwrap();
    let second = reel_core::bounce::track(&m.tape.tape, 1, end).unwrap();
    assert!(peak(&first) > 0.01 && peak(&second) > 0.01, "both takes hold sound");
    assert!(wav_frames(&mixdown::path(m, 0).unwrap()) > 30_000, "the mixdown up to the kill is kept");
    let leftovers: Vec<String> = tmp
        .files()
        .into_iter()
        .filter(|f| f.ends_with(".tmp") || f.ends_with(".pass") || f.ends_with(".new.wav"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    mixdown::quit(&mut s.m);
    let again = Session::open(&tmp.0, FakeHost::with(lists()));
    assert!(!again.m.status.contains("Recovered"), "recovery happens once: {}", again.m.status);
    assert_eq!(again.m.tape.tape.tracks[1].takes.len(), 1);
}
