//! The README's pictures and films, made with no window and no sound device: the panel is
//! driven through the window's glue, each frame painted offscreen and the sound rendered by the
//! engine as the frames go. `just media <dir>` runs this and turns the frames into files.

mod common;
mod glue;

use glue::{Film, Glue};
use reel_app::panel::{Control, Mode};
use std::path::{Path, PathBuf};

fn out_dir() -> Option<PathBuf> {
    std::env::var("REELSYNTH_MEDIA_DIR").ok().filter(|s| !s.is_empty()).map(PathBuf::from)
}

fn glue(tag: &str, size: [f32; 2]) -> Glue {
    let mut g = Glue::with(tag, reel_app::host::FakeHost::with(common::lists()), size);
    g.ppp = 1.0;
    g
}

/// One picture of the panel as it is now.
fn still(g: &mut Glue, path: &Path) {
    let dir = path.with_extension("frames");
    g.film = Some(Film::new(&dir, 1));
    g.idle(1);
    g.film = None;
    std::fs::rename(dir.join("f00000.png"), path).unwrap();
    std::fs::remove_dir(&dir).unwrap();
}

fn write_wav(path: &Path, samples: &[f32]) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for s in samples {
        w.write_sample((s.clamp(-1.0, 1.0) * 32_000.0) as i16).unwrap();
    }
    w.finalize().unwrap();
}

/// Holds note key `k` on the panel's keyboard for `secs`.
fn play(g: &mut Glue, k: i32, secs: f64) {
    let at = g.key_at(k);
    g.mouse_down(at);
    g.seconds(secs);
    g.mouse_up(at);
}

fn tune(g: &mut Glue) {
    for k in [0, 4, 7, 12, 7, 4] {
        play(g, k, 0.22);
        g.seconds(0.04);
    }
}

fn record_track(g: &mut Glue, t: usize, sound: usize, keys: &[i32]) {
    g.press(Control::Mode(Mode::Synth));
    g.press(Control::Sound(sound));
    g.press(Control::Mode(Mode::Tape));
    g.press(Control::T(t));
    g.press(Control::Rec);
    g.press(Control::Play);
    g.seconds(2.1);
    for k in keys {
        play(g, *k, 0.3);
        g.seconds(0.05);
    }
    g.press(Control::Stop);
    g.seconds(0.3);
    g.press(Control::Stop);
    g.press(Control::OctaveDown);
    g.seconds(0.1);
}

#[test]
#[ignore = "makes the README's media: just media <dir>"]
fn media() {
    let Some(out) = out_dir() else { return };
    std::fs::create_dir_all(&out).unwrap();
    hero(&out.join("hero"));
    steps(&out.join("steps"));
    features(&out.join("features"));
    learn(&out.join("learn"));
    song(&out.join("song"));
}

/// Four tracks recorded and mixed, filmed with the sound heard.
fn song(dir: &Path) {
    let mut g = glue("media-song", [1280.0, 800.0]);
    g.film = Some(Film::new(dir, 2));
    let start = g.heard.len();
    record_track(&mut g, 0, 0, &[0, 4, 7, 12, 7, 4]);
    record_track(&mut g, 1, 3, &[7, 9, 7, 4]);
    record_track(&mut g, 2, 6, &[-5, -3, 0]);
    record_track(&mut g, 3, 1, &[12, 14, 16, 14]);
    g.press(Control::Mode(Mode::Mixer));
    g.press(Control::Play);
    g.seconds(4.0);
    g.press(Control::Stop);
    g.film = None;
    write_wav(&dir.join("sound.wav"), &g.heard[start..]);
}

/// The opening film: a tune on the keys with the encoders turning, then recorded and played on
/// the tape, reels turning.
fn hero(dir: &Path) {
    let mut g = glue("media-hero", [800.0, 480.0]);
    g.film = Some(Film::new(dir, 3));
    let start = g.heard.len();
    tune(&mut g);
    g.turn_drag(0, 10);
    tune(&mut g);
    g.turn_drag(3, -6);
    record_track(&mut g, 0, 0, &[0, 4, 7, 12, 7, 4]);
    g.press(Control::Play);
    g.seconds(2.0);
    g.press(Control::Stop);
    g.film = None;
    write_wav(&dir.join("sound.wav"), &g.heard[start..]);
}

/// Pictures of recording four tracks, step by step, and the film of it with its sound.
fn steps(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    let mut g = glue("media-steps", [1280.0, 800.0]);
    still(&mut g, &dir.join("1-synth.png"));
    g.press(Control::Mode(Mode::Tape));
    g.press(Control::T(0));
    still(&mut g, &dir.join("2-tape.png"));
    g.press(Control::Rec);
    still(&mut g, &dir.join("3-armed.png"));
    g.press(Control::Play);
    g.seconds(2.1);
    let at = g.key_at(0);
    g.mouse_down(at);
    g.seconds(0.4);
    still(&mut g, &dir.join("4-recording.png"));
    g.mouse_up(at);
    g.press(Control::Stop);
    g.seconds(0.3);
    record_track(&mut g, 1, 3, &[7, 9, 7, 4]);
    record_track(&mut g, 2, 6, &[-5, -3, 0]);
    record_track(&mut g, 3, 1, &[12, 14, 16, 14]);
    g.seconds(2.0);
    still(&mut g, &dir.join("5-four-tracks.png"));
    g.press(Control::Mode(Mode::Mixer));
    g.press(Control::Play);
    g.seconds(2.0);
    still(&mut g, &dir.join("6-mixer.png"));
    g.press(Control::Stop);
}

/// Small pictures of what is in the box.
fn features(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    let mut g = glue("media-features", [800.0, 480.0]);
    play(&mut g, 4, 0.3);
    still(&mut g, &dir.join("engine.png"));
    g.press(Control::T(1));
    still(&mut g, &dir.join("envelope.png"));
    g.press(Control::Shift);
    g.press(Control::T(2));
    g.row("Delay");
    g.row("Delay");
    still(&mut g, &dir.join("effect.png"));
    g.press(Control::Seq);
    g.row("Note loop");
    g.row("Note loop");
    g.press(Control::Shift);
    for k in [0, 4, 7, 12] {
        play(&mut g, k, 0.1);
    }
    g.press(Control::Shift);
    still(&mut g, &dir.join("sequencer.png"));
    g.press(Control::Mode(Mode::Mixer));
    still(&mut g, &dir.join("mixer.png"));
    g.press(Control::Help);
    still(&mut g, &dir.join("help.png"));
    g.press(Control::Help);
    g.press(Control::Shift);
    g.press(Control::Help);
    still(&mut g, &dir.join("menu.png"));
    g.press(Control::Menu);
    g.press(Control::Sample);
    still(&mut g, &dir.join("sampler.png"));
    g.press(Control::Sample);
    let mut s = glue("media-studio", [800.0, 480.0]);
    s.app.panel.model.settings.set("panel.skin", Some("studio"));
    s.idle(2);
    still(&mut s, &dir.join("studio.png"));
}

/// The lessons: the first launch's offer, the list, a step in each look, a press off the
/// step, and "What is this?".
fn learn(dir: &Path) {
    use reel_app::panel::learn::Nav;
    std::fs::create_dir_all(dir).unwrap();
    let mut g = glue("media-learn", [800.0, 480.0]);
    g.app.panel.model.learn.practice = Some(g.tmp.0.join("practice"));
    g.app.panel.model.learn.offer = true;
    g.idle(2);
    still(&mut g, &dir.join("offer.png"));
    let list = reel_app::ui::learn_button(&g.layout(), &g.view(), Nav::List).unwrap().center();
    g.click(list);
    still(&mut g, &dir.join("list.png"));
    g.row("3. Record");
    g.press(Control::Mode(Mode::Tape));
    g.seconds(1.8);
    g.press(Control::T(0));
    g.seconds(1.8);
    still(&mut g, &dir.join("step.png"));
    g.press(Control::Mode(Mode::Mixer));
    still(&mut g, &dir.join("wrong.png"));
    g.tap_key(egui::Key::F12);
    g.press(Control::Help);
    g.press(Control::Shift);
    g.press(Control::T(0));
    still(&mut g, &dir.join("what.png"));
    g.press(Control::Help);
    let mut s = glue("media-learn-studio", [800.0, 480.0]);
    s.app.panel.model.learn.practice = Some(s.tmp.0.join("practice"));
    s.app.panel.model.settings.set("panel.skin", Some("studio"));
    s.idle(2);
    s.press(Control::Menu);
    s.row("Lessons");
    s.row("1. Play");
    still(&mut s, &dir.join("studio-step.png"));
}
