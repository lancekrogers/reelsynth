//! Mix four tracks as a first-time user: from a tape holding four tracks, set levels, pan, mute,
//! the EQ, the master drive and effect, and read the sound path; what is heard is measured.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Control, Mode, View};
use reel_dsp::analysis::{db, tone};

const RATE: usize = 48_000;
const HZ: [f64; 4] = [220.0, 330.0, 550.0, 770.0];
const NAMES: [&str; 4] = ["Warm Pad", "Round Bass", "Glass Bell", "Reed Lead"];

/// Puts eight seconds of a tone on each track, as if recorded with the named sounds.
fn four_tracks(w: &mut Walk) {
    let m = &mut w.p.model;
    reel_app::panel::tape::ensure_disk(m).unwrap();
    for (t, hz) in HZ.iter().enumerate() {
        let x: Vec<[f32; 2]> = (0..8 * 44_100)
            .map(|i| {
                let v = 0.15 * (std::f64::consts::TAU * hz * i as f64 / 44_100.0).sin() as f32;
                [v, v]
            })
            .collect();
        m.tape.tape.record(t, 0.0, &x, |_| 1.0, reel_tape::WriteModel::Resampled);
        reel_app::panel::mixer::recorded(m, t, NAMES[t]);
    }
    m.tape.tape.save().unwrap();
    reel_app::panel::tape::attach(m);
    w.host.settle();
}

/// Plays `secs` and returns each track's tone level on the left and right, in dB.
fn hear(w: &mut Walk, secs: f64) -> [[f64; 2]; 4] {
    let x = w.host.render((secs * RATE as f64) as usize);
    w.host.settle();
    w.p.model.act(reel_app::panel::Action::Tick(1.0));
    let side = |c: usize| x.chunks(2).map(|f| f[c]).collect::<Vec<f32>>();
    let (l, r) = (side(0), side(1));
    HZ.map(|hz| [db(tone(&l, hz, RATE as f64)), db(tone(&r, hz, RATE as f64))])
}

#[test]
fn mix_four_tracks() {
    let mut w = Walk::new("walk-mix", FakeHost::with(lists()));
    four_tracks(&mut w);
    w.step("mixer", "MIXER", Press::Control(Control::Mode(Mode::Mixer)));
    let names: Vec<String> = View::of(&w.p.model).mixer.unwrap().strips.iter().map(|s| s.name.clone()).collect();
    assert_eq!(names, NAMES, "the mixer names the sound on each track");
    assert!(w.shows("PLAY the tape"), "coach: {}", w.coach());
    w.step("play", "PLAY", Press::Control(Control::Play));
    let before = hear(&mut w, 1.0);
    w.step("levels-moving", "", Press::Events(vec![]));
    let v = View::of(&w.p.model).mixer.unwrap();
    assert!(v.strips.iter().all(|s| s.meter > 0.1), "every meter moves: {:?}", v.strips);
    assert!(v.out.iter().all(|o| *o > 0.1), "the out meters move: {:?}", v.out);

    w.step("track-1-down", "track 1", Press::Encoder(0, -20));
    assert!(w.p.model.status.starts_with("Track 1 level 60"), "{}", w.p.model.status);
    w.step("shift-for-pan", "SHIFT pans", Press::Control(Control::Shift));
    assert!(w.shows("pan 2"), "SHIFT shows the pans");
    w.step("pan-2-left", "pan 2", Press::Encoder(1, -20));
    assert!(w.p.model.status.contains("pan L 100"), "{}", w.p.model.status);
    w.step("shift-off", "SHIFT", Press::Control(Control::Shift));
    assert!(w.shows("track 1"), "the levels are back");
    w.step("shift-for-mute", "SHIFT + T1 to T4 mute", Press::Control(Control::Shift));
    w.step("mute-3", "T3", Press::Control(Control::T(2)));
    assert!(w.p.model.mixer.mix.tracks[2].mute, "{}", w.p.model.status);
    assert!(View::of(&w.p.model).mixer.unwrap().strips[2].mute, "the strip says muted");
    assert!(w.coach().contains("Track 3 is muted"), "{}", w.coach());
    let after = hear(&mut w, 1.0);
    w.step("heard", "", Press::Events(vec![]));
    let d1 = after[0][0] - before[0][0];
    assert!((d1 + 5.0).abs() < 0.3, "track 1 at 60 is 5 dB down: {d1:.2}");
    assert!(after[1][1] - before[1][1] < -60.0, "track 2 panned hard left leaves the right");
    assert!((after[1][0] - before[1][0] - 3.0).abs() < 0.3, "and is 3 dB up on the left");
    assert!(after[2][0] - before[2][0] < -60.0, "track 3 is muted");
    assert!((after[3][0] - before[3][0]).abs() < 0.2, "track 4 is untouched");

    w.step("eq", "T2 EQ", Press::Control(Control::T(1)));
    w.step("eq-high-up", "high", Press::Encoder(2, 8));
    assert!(w.p.model.status.contains("+4.0 dB"), "{}", w.p.model.status);
    w.step("master-out", "T4", Press::Control(Control::T(3)));
    w.step("drive", "drive", Press::Encoder(2, 25));
    assert!(w.p.model.status.contains("Drive 50 %"), "{}", w.p.model.status);
    hear(&mut w, 1.0);
    w.step("driven", "", Press::Events(vec![]));
    assert!(View::of(&w.p.model).mixer.unwrap().reduction > 1.0, "the drive's reduction shows");
    w.step("master-effect", "T3", Press::Control(Control::T(2)));
    w.step("effect-on", "Tap T3 again", Press::Control(Control::T(2)));
    assert!(w.p.model.mixer.mix.fx.on, "{}", w.p.model.status);
    w.step("shift-path", "SHIFT", Press::Control(Control::Shift));
    w.step("sound-path", "MIXER", Press::Control(Control::Mode(Mode::Mixer)));
    let path = View::of(&w.p.model).mixer.unwrap().path.unwrap();
    assert!(path.iter().any(|s| s.stops && s.name.contains("track 3")), "the sound path flags the muted track");
    assert!(w.coach().contains("track 3 is muted"), "{}", w.coach());
    w.step("close-path", "MIXER (or Esc) goes back", Press::Control(Control::Mode(Mode::Mixer)));
    assert!(!w.p.model.mixer.path, "{}", w.p.model.status);
    w.step("stop", "STOP", Press::Control(Control::Stop));
    w.p.model.save_now();
    let saved = reel_app::panel::mixer::from_settings(&w.p.model.settings);
    assert_eq!(saved, w.p.model.mixer.mix, "the mix is kept with the session");
    w.finish();
}
