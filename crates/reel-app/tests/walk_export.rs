//! Master and export as a first-time user: from a four-track tape, record a mixdown through
//! the master section, play it back, refuse to record over it, export it and the four tracks
//! into a folder chosen in the export dialog, rename an export, and mix the tape down in one
//! go. Every file is read back with an independent WAV reader.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::export::pretty;
use reel_app::panel::{Control, Mode};
use reel_dsp::analysis::error_db;

const RATE: usize = 48_000;
const HZ: [f64; 4] = [220.0, 330.0, 550.0, 770.0];
const SECS: usize = 3;

fn four_tracks(w: &mut Walk) {
    let m = &mut w.p.model;
    reel_app::panel::tape::ensure_disk(m).unwrap();
    for (t, hz) in HZ.iter().enumerate() {
        let x: Vec<[f32; 2]> = (0..SECS * 44_100)
            .map(|i| {
                let v = 0.2 * (std::f64::consts::TAU * hz * i as f64 / 44_100.0).sin() as f32;
                [v, v * (1.0 - 0.2 * t as f32)]
            })
            .collect();
        m.tape.tape.record(t, 0.0, &x, |_| 1.0, reel_tape::WriteModel::Resampled);
        reel_app::panel::mixer::recorded(m, t, &format!("sound {}", t + 1));
    }
    m.tape.tape.name = "first song".into();
    m.tape.tape.save().unwrap();
    reel_app::panel::tape::attach(m);
    w.host.settle();
}

fn pull(w: &mut Walk, secs: f64) {
    let mut left = (secs * RATE as f64) as usize;
    while left > 0 {
        let n = left.min(2048);
        w.host.render(n);
        w.host.settle();
        w.p.model.act(reel_app::panel::Action::Tick(1.0));
        left -= n;
    }
}

fn read(path: &std::path::Path) -> (hound::WavSpec, Vec<[f32; 2]>) {
    let mut r = hound::WavReader::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let spec = r.spec();
    let s: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().map(Result::unwrap).collect(),
        hound::SampleFormat::Int => {
            let full = (1i64 << (spec.bits_per_sample - 1)) as f32;
            r.samples::<i32>().map(|v| v.unwrap() as f32 / full).collect()
        }
    };
    (spec, s.as_chunks::<2>().0.to_vec())
}

fn left(x: &[[f32; 2]]) -> Vec<f32> {
    x.iter().map(|f| f[0]).collect()
}

fn menu_row(w: &mut Walk, name: &str, row: &'static str) {
    if w.p.model.overlay.is_some() {
        w.step(&format!("close-{name}"), "Close", Press::Control(Control::Menu));
    }
    w.step(&format!("menu-{name}"), "MENU", Press::Control(Control::Menu));
    let mut n = 0;
    while !w.shows(row) {
        n += 1;
        assert!(n < 12, "the MENU never shows {row:?}");
        let at = w.layout.sheet.center();
        w.step("scroll", "", Press::Events(drag(at, 160.0)));
    }
    w.step(name, row, Press::Row(row));
}

#[test]
fn master_and_export() {
    let mut w = Walk::new("walk-export", FakeHost::with(lists()));
    four_tracks(&mut w);
    let songs = w.tmp.0.join("exports").join("songs");
    std::fs::create_dir_all(&songs).unwrap();
    let before = w.tmp.files();

    w.step("mixer", "MIXER", Press::Control(Control::Mode(Mode::Mixer)));
    w.step("track-2-down", "track 2", Press::Encoder(1, -16));
    w.step("master-effect", "T3", Press::Control(Control::T(2)));
    w.step("effect-on", "Tap T3 again", Press::Control(Control::T(2)));
    w.step("master-out", "T4", Press::Control(Control::T(3)));
    w.step("drive", "drive", Press::Encoder(2, 20));

    menu_row(&mut w, "mixdowns", "Mixdowns: record what you hear");
    let kept = reel_app::panel::mixdown::path(&w.p.model, 0).unwrap();
    let dir = pretty(kept.parent().unwrap());
    assert!(w.shows(&format!("Kept in {dir}")), "where mixdowns live is on screen");
    assert!(w.shows("master effect and drive the tape never gets"), "what a mixdown holds is said");
    w.step("record", "Record mixdown 1", Press::Row("Record mixdown 1"));
    assert!(w.p.model.mixdown.recording, "{}", w.p.model.status);
    assert!(w.shows("MIXDOWN 1 REC"), "the readout says a mixdown is recording");
    pull(&mut w, 1.0);
    w.step("tape", "TAPE", Press::Control(Control::Mode(Mode::Tape)));
    w.step("play", "PLAY", Press::Control(Control::Play));
    pull(&mut w, SECS as f64 + 0.3);
    w.step("stop-tape", "STOP", Press::Control(Control::Stop));
    menu_row(&mut w, "mixdowns-again", "Mixdowns: record what you hear");
    w.step("stop-recording", "Stop recording mixdown 1", Press::Row("Stop recording mixdown 1"));
    pull(&mut w, 0.2);
    w.step("stored", "", Press::Events(vec![]));
    let status = w.p.model.status.clone();
    assert!(status.starts_with("Mixdown 1 stored"), "{status}");
    assert!(status.contains("mixdown-1.wav") && kept.exists(), "{status}");

    assert!(w.coach().contains("Play it back"), "{}", w.coach());
    w.step("play-back", "Play mixdown 1", Press::Row("Play mixdown 1"));
    let heard = w.host.render(RATE);
    assert!(heard.iter().any(|s| s.abs() > 0.05), "the mixdown plays back");
    pull(&mut w, SECS as f64 + 1.0);
    w.step("played", "", Press::Events(vec![]));
    assert!(!w.p.model.mixdown.playing, "{}", w.p.model.status);

    w.step("record-over", "Record mixdown 1", Press::Row("Record mixdown 1"));
    assert!(w.shows("record over mixdown 1"), "recording over a kept mixdown asks first");
    w.step("keep-it", "No: keep mixdown 1", Press::Row("No: keep mixdown 1"));
    assert!(!w.p.model.mixdown.recording);
    w.step("other", "Use mixdown 2 instead (empty)", Press::Row("Use mixdown 2 instead"));
    assert!(w.p.model.status.contains("Mixdown 2 is empty"), "{}", w.p.model.status);
    w.step("back-to-1", "Use mixdown 1 instead", Press::Row("Use mixdown 1 instead"));

    w.step("export", "Export mixdown 1 as a WAV file", Press::Row("Export mixdown 1 as a WAV file"));
    assert!(w.shows("Export here"), "the dialog is open");
    w.step("into-songs", "Open songs", Press::Row("Open songs"));
    w.step("export-here", "Export here", Press::Row("Export here"));
    let exported = songs.join("first song mixdown 1.wav");
    assert!(w.shows(&exported.display().to_string()), "the full path is on screen: {}", w.p.model.status);
    w.step("close-export", "Close", Press::Control(Control::Menu));
    let (spec, mixdown) = read(&exported);
    assert_eq!((spec.channels, spec.sample_rate, spec.bits_per_sample), (2, RATE as u32, 24));
    let offline =
        reel_core::bounce::mixdown(&w.p.model.tape.tape, &w.p.model.mixer.mix, w.p.model.tempo.bpm, RATE as u32);
    let onset = mixdown.iter().position(|f| f[0].abs() > 1e-6).unwrap();
    let first = offline.iter().position(|f| f[0].abs() > 1e-6).unwrap();
    let start = onset - first;
    let n = offline.len().min(mixdown.len() - start);
    let err = error_db(&left(&mixdown[start..start + n]), &left(&offline[..n]));
    assert!(err < -90.0, "the exported mixdown against the offline render: {err:.1} dB");

    menu_row(&mut w, "tracks", "Export the four tracks as WAV files");
    w.step("tracks-here", "Export here", Press::Row("Export here"));
    assert!(w.p.model.status.contains("Exported 4 files"), "{}", w.p.model.status);
    assert!(w.shows(&songs.join("first song track 4.wav").display().to_string()), "each path is on screen");
    w.step("close-tracks", "Close", Press::Control(Control::Menu));
    let end = reel_core::bounce::tape_end(&w.p.model.tape.tape);
    for t in 0..4 {
        let (spec, got) = read(&songs.join(format!("first song track {}.wav", t + 1)));
        assert_eq!(spec.sample_format, hound::SampleFormat::Float);
        let want = reel_core::bounce::track(&w.p.model.tape.tape, t, end).unwrap();
        assert_eq!(got, want, "track {} exports exactly as the tape holds it", t + 1);
    }

    menu_row(&mut w, "bounce", "Mix down the tape and export it");
    w.step("bounce-here", "Export here", Press::Row("Export here"));
    let bounced = songs.join("first song mix.wav");
    assert!(w.shows(&bounced.display().to_string()), "{}", w.p.model.status);
    let (_, b) = read(&bounced);
    let err = error_db(&left(&b), &left(&offline[..b.len().min(offline.len())]));
    assert!(err < -100.0, "the one-press export is the offline mixdown: {err:.1} dB");

    w.step("rename", "Rename it", Press::Row("Rename it"));
    let erase: Vec<egui::Event> = (0..20).flat_map(|_| key(egui::Key::Backspace, egui::Modifiers::NONE)).collect();
    w.step("erase-name", "Type the name", Press::Events(erase));
    let typed = vec![egui::Event::Text("Demo take".into())];
    w.step("type-name", "Type the name", Press::Events(typed));
    w.step("done", "", Press::Events(key(egui::Key::Enter, egui::Modifiers::NONE)));
    assert!(songs.join("Demo take.wav").exists(), "{}", w.p.model.status);
    assert!(!bounced.exists());
    assert!(w.shows(&pretty(&songs.join("Demo take.wav"))), "the new name is on screen");

    let after = w.tmp.files();
    let new: Vec<&String> = after.iter().filter(|f| !before.contains(f)).collect();
    for f in &new {
        let inside = f.starts_with("exports/songs/") || f.starts_with("data/") || f.starts_with("config/");
        assert!(inside, "{f} was written outside the chosen folder");
    }
    let exported: Vec<&&String> = new.iter().filter(|f| f.starts_with("exports/")).collect();
    assert_eq!(exported.len(), 6, "{exported:?}");
    w.finish();
}
