//! A first-time user finds the three modulators that are driven from outside or by chance, and
//! gets each to move the sound, pressing only what the screen names.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control};
use reel_audio::MidiEvent;
use reel_core::ModKind;
use reel_core::modulation::{Target, destination, follows_input, randomised};
use reel_dsp::analysis::{peak_freq, rms};

fn run(w: &mut Walk, frames: usize) -> Vec<f32> {
    let mut out = Vec::new();
    for _ in 0..frames / 2_400 {
        out.extend(w.host.render(2_400).chunks(2).map(|f| f[0]));
        let now = w.p.model.now + 0.05;
        w.p.model.act(Action::Tick(now));
    }
    out
}

fn hold(w: &mut Walk, name: &str, semis: i32, frames: usize) -> Vec<f32> {
    let at = w.layout.keys().into_iter().find(|k| k.0 == semis).unwrap().1.center();
    let events = click(at);
    w.step(&format!("{name}-down"), "", Press::Events(events[..2].to_vec()));
    let out = run(w, frames);
    w.step(&format!("{name}-held"), "", Press::Events(vec![]));
    w.step(&format!("{name}-up"), "", Press::Events(events[2..].to_vec()));
    out
}

fn scroll_to(w: &mut Walk, hint: &str, by: f32) {
    let mut n = 0;
    while !w.shows(hint) {
        n += 1;
        assert!(n < 12, "scrolling never reaches {hint}");
        let at = w.layout.sheet.center();
        w.step("scroll", "", Press::Events(drag(at, by)));
    }
}

fn choose(w: &mut Walk, label: &'static str, kind: ModKind) {
    w.step("open-menu", "MENU", Press::Control(Control::Menu));
    scroll_to(w, "Choose the modulator", 160.0);
    w.step("modulators", "Choose the modulator", Press::Row("Choose the modulator"));
    scroll_to(w, label, 60.0);
    w.step("pick", label, Press::Row(label));
    if w.p.model.overlay.is_some() {
        w.step("use", "Tap a row twice", Press::Row(label));
    }
    assert_eq!(w.p.model.sound().modulator.kind, kind);
}

/// Loudness of each tenth of a second.
fn levels(x: &[f32]) -> Vec<f64> {
    x.chunks(4_800).map(rms).collect()
}

fn swing(x: &[f32]) -> f64 {
    let l = levels(x);
    l.iter().cloned().fold(f64::MAX, f64::min) / l.iter().cloned().fold(0.0, f64::max)
}

#[test]
fn clap_into_the_microphone_to_duck_a_chord() {
    let host = FakeHost::with(lists());
    host.0.borrow_mut().input_script = (0..48_000 * 60)
        .map(|i| {
            let loud = (i / 24_000) % 2 == 0;
            [if loud { 0.7 * (0.05 * i as f32).sin() } else { 0.0 }; 2]
        })
        .collect();
    let mut w = Walk::new("walk-follower", host.clone());
    choose(&mut w, "Follower", ModKind::Follower);
    let still = swing(&hold(&mut w, "envelope", 0, 96_000)[9_600..]);
    w.step("main-out", "target", Press::Encoder(2, 3));
    assert_eq!(destination(&w.p.model.sound().modulator), (Target::Main, 0), "{}", w.p.model.status);
    w.step("downwards", "amount", Press::Encoder(1, -100));
    w.step("input", "source", Press::Encoder(0, -1));
    assert!(follows_input(&w.p.model.sound().modulator));
    assert!(host.0.borrow().inputs_opened.is_empty());
    w.step("sample", "press SAMPLE", Press::Control(Control::Sample));
    assert!(host.0.borrow().inputs_opened.is_empty(), "nothing listens yet");
    w.step("confirm", "SAMPLE", Press::Control(Control::Sample));
    assert!(host.0.borrow().input_open.is_some(), "{}", w.p.model.status);
    run(&mut w, 9_600);
    w.step("listening", "", Press::Events(vec![]));
    let ducked = swing(&hold(&mut w, "claps", 0, 96_000)[9_600..]);
    assert!(still > 0.3 && ducked < 0.25, "the claps push it down: {still:.2} before, {ducked:.2} after");
    assert!(w.shows("SAMPLE turns the input off") || w.coach().contains("SAMPLE"), "{}", w.coach());
    w.step("off", "SAMPLE", Press::Control(Control::Sample));
    assert!(host.0.borrow().input_open.is_none());
    w.finish();
}

#[test]
fn let_chance_move_one_value_then_another() {
    let mut w = Walk::new("walk-randomiser", FakeHost::with(lists()));
    choose(&mut w, "Randomiser", ModKind::Randomiser);
    hold(&mut w, "first", 0, 24_000);
    w.step("faster", "speed", Press::Encoder(0, 5));
    w.step("main-out", "target", Press::Encoder(2, 3));
    for want in [Some(0), Some(1), Some(2)] {
        let at = w.layout.encoders[3].center();
        w.step("tap-orange", "tap orange", Press::Events(click(at)));
        assert_eq!(randomised(&w.p.model.sound().modulator), (Target::Main, want), "{}", w.p.model.status);
    }
    assert!(w.p.model.status.contains("pitch"), "{}", w.p.model.status);
    let x = hold(&mut w, "chance", 9, 96_000);
    let mut pitches: Vec<f64> =
        x[4_800..].as_chunks::<9_600>().0.iter().map(|x| peak_freq(x, 150.0, 1_000.0, 48_000.0)).collect();
    pitches.sort_by(f64::total_cmp);
    assert!(pitches.last().unwrap() / pitches[0] > 1.1, "the pitch jumps about: {pitches:?}");
    w.step("glide", "envelope", Press::Encoder(3, -100));
    assert!(w.p.model.status.contains("attack"), "{}", w.p.model.status);
    w.finish();
}

#[test]
fn sweep_the_sound_with_the_mod_wheel() {
    let host = FakeHost::with(lists());
    let mut w = Walk::new("walk-controllers", host.clone());
    choose(&mut w, "MIDI controllers", ModKind::MidiControllers);
    assert!(w.coach().contains("MENU, then Settings"), "{}", w.coach());
    w.p.model.settings.set("midi.input", Some("fake-midi-1"));
    reel_app::panel::settings_page::apply_midi(&mut w.p.model);
    w.step("keyboard", "", Press::Events(vec![]));
    hold(&mut w, "first", 0, 24_000);
    w.step("turn", "Turn the blue encoder", Press::Encoder(0, 1));
    w.step("turn-back", "", Press::Encoder(0, -1));
    assert!(w.coach().contains("mod wheel"), "{}", w.coach());
    w.step("shift", "SHIFT", Press::Control(Control::Shift));
    w.step("cc1-to-main", "CC 1 to", Press::Encoder(0, 3));
    w.step("shift-off", "SHIFT", Press::Control(Control::Shift));
    assert!(w.shows("volume"), "CC 1 is on the main volume");
    let full = rms(&hold(&mut w, "full", 0, 24_000)[12_000..]);
    run(&mut w, 48_000);
    host.midi_in(MidiEvent::ControlChange { channel: 0, controller: 1, value: 32 });
    run(&mut w, 4_800);
    w.step("wheel", "", Press::Events(vec![]));
    assert!(w.p.model.status.contains("CC 1 at 25 %"), "{}", w.p.model.status);
    let quiet = rms(&hold(&mut w, "quiet", 0, 24_000)[12_000..]);
    assert!((quiet / full - 0.25).abs() < 0.03, "a quarter of the way is a quarter as loud: {}", quiet / full);
    w.finish();
}
