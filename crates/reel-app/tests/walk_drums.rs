//! A first-time user finds a drum kit to play, changes one key's sound, and shapes a hit of a
//! recorded kit, pressing only what the screen names.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Mode, View};
use reel_dsp::Kind;
use reel_dsp::analysis::rms;
use reel_dsp::sampler::FadeEnd;

fn down_up(w: &Walk, key: i32) -> [Vec<egui::Event>; 2] {
    let at = w.layout.keys().into_iter().find(|k| k.0 == key).unwrap().1.center();
    let e = click(at);
    [e[..2].to_vec(), e[2..].to_vec()]
}

/// Holds a key for half a second and returns what is heard, left and right.
fn hold(w: &mut Walk, name: &str, hint: &str, key: i32) -> [Vec<f32>; 2] {
    let [down, up] = down_up(w, key);
    w.step(&format!("{name}-down"), hint, Press::Events(down));
    let x = w.host.render(24_000);
    let now = w.p.model.now + 0.5;
    w.p.model.act(Action::Tick(now));
    w.step(&format!("{name}-up"), "", Press::Events(up));
    w.host.render(48_000);
    [0, 1].map(|c| x.chunks(2).map(|f| f[c]).collect())
}

fn until(w: &mut Walk, encoder: usize, by: i32, hint: &str, text: &str) {
    for _ in 0..20 {
        if w.shows(text) {
            return;
        }
        w.step(&format!("turn-{encoder}"), hint, Press::Encoder(encoder, by));
    }
    panic!("turning encoder {encoder} never shows {text}: {:?}", View::of(&w.p.model).list);
}

#[test]
fn find_a_kit_and_change_one_key_s_sound() {
    let mut w = Walk::new("walk-kit-browser", FakeHost::with(lists()));
    w.step("drum-mode", "DRUM", Press::Control(Control::Mode(Mode::Drum)));
    w.step("shift", "SHIFT", Press::Control(Control::Shift));
    w.step("open-kits", "2 ", Press::Control(Control::Sound(1)));
    assert!(w.coach().contains("picks the engine") && w.coach().contains("the kit"), "{}", w.coach());
    until(&mut w, 0, -1, "picks the engine", "Two-tone drums");
    until(&mut w, 1, 1, "the kit", "Low kit");
    let sel = |w: &Walk| {
        let l = View::of(&w.p.model).list.unwrap();
        l.rows[l.sel].label.clone()
    };
    while sel(&w) != "Low kit" {
        w.step("next-kit", "the kit", Press::Encoder(1, 1));
    }
    w.step("load-it", "key 2", Press::Control(Control::Sound(1)));
    assert_eq!(w.p.model.sound().name, "Low kit", "{}", w.p.model.status);
    assert!(w.p.model.status.contains("Loaded Low kit into key 2"), "{}", w.p.model.status);

    let a = hold(&mut w, "first-key", "", 0);
    let b = hold(&mut w, "third-key", "", 2);
    assert!(rms(&a[0]) > 0.01 && rms(&b[0]) > 0.01);
    assert!(a[0] != b[0], "two keys, two sounds");
    assert!(w.coach().contains("Editing D4") && w.coach().contains("SHIFT"), "{}", w.coach());
    let was = w.p.model.sound().tones;
    w.step("pitch", "pitch", Press::Encoder(0, 7));
    w.step("shift-held", "SHIFT", Press::Control(Control::Shift));
    assert!(w.shows("cutoff"));
    w.step("cutoff", "cutoff", Press::Encoder(3, -20));
    let now = w.p.model.sound().tones;
    assert!((0..24).all(|k| (was[k] != now[k]) == (k == 2)), "only D4 changed");
    let c = hold(&mut w, "third-key-again", "", 2);
    assert!(c[0] != b[0], "and it is heard");
    w.step("lift", "LIFT", Press::Control(Control::Lift));
    let [down, up] = down_up(&w, 9);
    w.step("another-key-down", "tap another key", Press::Events(down));
    w.step("another-key-up", "", Press::Events(up));
    w.step("drop", "DROP", Press::Control(Control::Drop));
    let t = w.p.model.sound().tones;
    assert_eq!(t[9], t[2], "{}", w.p.model.status);

    w.step("shift-again", "SHIFT", Press::Control(Control::Shift));
    w.step("open-kits-again", "2 ", Press::Control(Control::Sound(1)));
    w.step("another", "the kit", Press::Encoder(1, 1));
    w.step("asks", "key 2", Press::Control(Control::Sound(1)));
    assert!(w.coach().contains("again to load over"), "{}", w.coach());
    w.step("keep-them", "Close", Press::Control(Control::Menu));
    assert_eq!(w.p.model.sound().tones, t, "nothing was lost");
    w.finish();
}

#[test]
fn pan_fade_stack_and_tune_one_hit_of_a_recorded_kit() {
    let host = FakeHost::with(lists());
    let hit = |i: usize| {
        let n = (i % 12_000) as f32;
        let x = 0.8 * (-n / 3_000.0).exp() * (n * (0.05 + 0.04 * (i / 12_000) as f32)).sin();
        [x, 0.5 * x]
    };
    host.0.borrow_mut().input_script = (0..48_000).map(hit).collect();
    let mut w = Walk::new("walk-slice-mix", host.clone());
    w.p.model.settings.set("input.device", Some("fake:mic"));
    w.step("drum-mode", "DRUM", Press::Control(Control::Mode(Mode::Drum)));
    w.step("press-sample", "SAMPLE", Press::Control(Control::Sample));
    let [down, up] = down_up(&w, 0);
    w.step("hold-to-record", "Hold a key", Press::Events(down));
    host.render(48_000);
    w.step("let-go", "let go", Press::Events(up));
    assert_eq!(w.p.model.sound().engine, Kind::Drums, "{}", w.p.model.status);

    let plain = hold(&mut w, "second-hit", "tap them to hear", 1);
    let balance = |x: &[Vec<f32>; 2]| rms(&x[0]) / rms(&x[1]).max(1e-9);
    assert!((balance(&plain) - 2.0).abs() < 0.05, "{}", balance(&plain));
    let encoder = |w: &Walk, i: usize| click(w.layout.encoders[i].center());

    w.step("shift", "SHIFT", Press::Control(Control::Shift));
    let at = encoder(&w, 1);
    assert!(w.coach().contains("1-8 list kits"), "{}", w.coach());
    w.step("stack", "pan", Press::Events(at));
    assert!(w.p.model.sound().slices[1].stacked, "{}", w.p.model.status);
    let x = hold(&mut w, "stacked", "", 1);
    assert!((balance(&x) - 1.0).abs() < 1e-3, "both sides alike: {}", balance(&x));
    w.step("pan", "pan", Press::Encoder(1, 30));
    w.step("fade", "fade", Press::Encoder(2, 60));
    let at = encoder(&w, 2);
    w.step("fade-in", "fade", Press::Events(at));
    assert_eq!(w.p.model.sound().slices[1].fade_end, FadeEnd::Attack);
    let x = hold(&mut w, "panned-and-faded", "", 1);
    assert!(balance(&x) < 0.5, "to the right: {}", balance(&x));
    assert!(rms(&x[1][..500]) < 0.2 * rms(&plain[1][..500]), "it comes in slowly");
    w.step("shift-off", "SHIFT", Press::Control(Control::Shift));

    let at = encoder(&w, 1);
    w.step("zoom-in", "in", Press::Events(at.clone()));
    assert!(w.coach().contains("zoomed in"), "{}", w.coach());
    w.step("nudge", "turns move the point finely", Press::Encoder(1, 5));
    w.step("zoom-out", "tap the encoder again", Press::Events(at));
    assert_eq!(w.p.model.zoom, None);
    let at = encoder(&w, 0);
    w.step("cents", "pitch", Press::Events(at.clone()));
    w.step("tune", "cents", Press::Encoder(0, 12));
    assert!((w.p.model.sound().slices[1].semis - 0.12).abs() < 0.02, "{}", w.p.model.status);
    w.step("semitones", "again for semitones", Press::Events(at));
    assert_eq!(w.p.model.zoom, None);
    let others = w.p.model.sound().slices;
    assert!([0, 2, 3].iter().all(|k| others[*k].pan == 0.0 && others[*k].fade == 0.0 && !others[*k].stacked));
    w.finish();
}
