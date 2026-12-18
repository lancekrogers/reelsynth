//! A first-time user plays the sound input through the input engines: the vocoder from the
//! engine list to a spoken chord, and the input processor with its tuner.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control};
use reel_dsp::analysis::{rms, tone as level_at};
use reel_dsp::{Frame, Kind};

fn tone(partials: &[f64]) -> Vec<Frame> {
    (0..48_000 * 20)
        .map(|i| {
            let t = i as f64 / 48_000.0;
            [partials.iter().map(|f| 0.2 * (std::f64::consts::TAU * f * t).sin()).sum::<f64>() as f32; 2]
        })
        .collect()
}

fn hearing(partials: &[f64]) -> FakeHost {
    let host = FakeHost::with(lists());
    host.0.borrow_mut().input_script = tone(partials);
    host
}

fn down(at: egui::Pos2) -> Vec<egui::Event> {
    click(at).into_iter().take(2).collect()
}

fn up(at: egui::Pos2) -> Vec<egui::Event> {
    click(at).into_iter().skip(2).collect()
}

fn run(w: &mut Walk, frames: usize) -> Vec<f32> {
    let mut out = Vec::new();
    for _ in 0..frames / 2_400 {
        out.extend(w.host.render(2_400).chunks(2).map(|f| f[0]));
        let now = w.p.model.now + 0.05;
        w.p.model.act(Action::Tick(now));
    }
    out
}

fn choose_engine(w: &mut Walk, label: &'static str, kind: Kind) {
    w.step("open-menu", "MENU", Press::Control(Control::Menu));
    let mut n = 0;
    while !w.shows("Change the engine") {
        n += 1;
        assert!(n < 10);
        let at = w.layout.sheet.center();
        w.step("scroll", "", Press::Events(drag(at, 160.0)));
    }
    w.step("engines", "Change the engine", Press::Row("Change the engine"));
    while !w.shows(label) {
        n += 1;
        assert!(n < 20);
        let at = w.layout.sheet.center();
        w.step("scroll", "", Press::Events(drag(at, 160.0)));
    }
    w.step("pick-engine", label, Press::Row(label));
    if w.p.model.overlay.is_some() {
        w.step("use-engine", label, Press::Row(label));
    }
    assert_eq!(w.p.model.sound().engine, kind, "{}", w.p.model.status);
}

fn hold(w: &mut Walk, name: &str, hint: &str, semis: i32, frames: usize) -> Vec<f32> {
    let at = w.layout.keys().into_iter().find(|k| k.0 == semis).unwrap().1.center();
    w.step(&format!("{name}-down"), hint, Press::Events(down(at)));
    let out = run(w, frames);
    w.step(&format!("{name}-up"), "", Press::Events(up(at)));
    out
}

#[test]
fn speak_through_the_vocoder() {
    let host = hearing(&[700.0, 1_100.0]);
    let mut w = Walk::new("walk-vocoder", host.clone());
    choose_engine(&mut w, "Channel vocoder", Kind::Vocoder);
    assert!(host.0.borrow().inputs_opened.is_empty());
    w.step("press-sample", "press SAMPLE", Press::Control(Control::Sample));
    w.step("second-input", "Turn the blue encoder", Press::Encoder(0, 1));
    assert!(host.0.borrow().inputs_opened.is_empty(), "nothing opens while choosing");
    w.step("confirm", "press SAMPLE", Press::Control(Control::Sample));
    assert_eq!(host.0.borrow().input_open.as_deref(), Some("fake:usb-in"));
    run(&mut w, 9_600);
    w.step("listening", "", Press::Events(vec![]));
    assert!(w.coach().contains("Hold a key and speak into USB audio interface"), "{}", w.coach());
    let x = hold(&mut w, "speak", "Hold a key", 0, 48_000);
    let x = &x[24_000..];
    assert!(rms(x) > 0.02, "it speaks: {}", rms(x));
    let near = level_at(x, 261.626 * 3.0, 48_000.0);
    let far = level_at(x, 261.626 * 11.0, 48_000.0);
    assert!(near > 4.0 * far, "the keys' wave takes the input's colour: {near} against {far}");
    run(&mut w, 24_000);
    w.step("turn-off", "SAMPLE", Press::Control(Control::Sample));
    assert!(host.0.borrow().input_open.is_none(), "SAMPLE turns it off");
    w.finish();
}

#[test]
fn tune_an_instrument_and_play_it_through_the_processor() {
    let host = hearing(&[110.5, 221.0, 331.5]);
    let mut w = Walk::new("walk-processor", host.clone());
    choose_engine(&mut w, "Input processor", Kind::InputProcessor);
    w.step("press-sample", "press SAMPLE", Press::Control(Control::Sample));
    w.step("confirm", "press SAMPLE", Press::Control(Control::Sample));
    run(&mut w, 9_600);
    w.step("listening", "", Press::Events(vec![]));
    let x = hold(&mut w, "hear", "Hold a key", 0, 24_000);
    assert!(rms(&x[12_000..]) > 0.05, "the instrument is heard");
    run(&mut w, 2_400);
    w.step("after", "", Press::Events(vec![]));
    w.step("tuner", "T2 is the tuner", Press::Control(Control::T(1)));
    run(&mut w, 24_000);
    w.step("tuned", "", Press::Events(vec![]));
    assert!(w.shows("A2 is 8 cents sharp: tune down"), "{}", w.coach());
    w.step("back-to-engine", "T1", Press::Control(Control::T(0)));
    for (i, value) in ["volume: +0.0 dB", "compressor: 30", "tone: flat", "overdrive: off"].into_iter().enumerate() {
        let at = w.layout.encoders[i].center();
        w.step(&format!("tap-{i}"), value.split(':').next().unwrap(), Press::Events(click(at)));
        assert!(w.p.model.status.starts_with(value), "a tap shows the value: {}", w.p.model.status);
    }
    let was = w.p.model.sound().params[3];
    w.step("more-drive", "overdrive", Press::Encoder(3, 30));
    assert!(w.p.model.sound().params[3] > was);
    w.finish();
}
