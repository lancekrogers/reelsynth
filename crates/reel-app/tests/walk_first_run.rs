mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control};
use reel_audio::MidiEvent;

fn scroll_until(w: &mut Walk, text: &str) {
    let mut n = 0;
    while !w.shows(text) {
        n += 1;
        assert!(n < 8, "scrolling never shows {text:?}");
        let at = w.layout.sheet.center();
        w.step("scroll", "", Press::Events(drag(at, 160.0)));
    }
}

#[test]
fn first_run_finds_an_output_plays_and_chooses_a_midi_keyboard() {
    let host = FakeHost::with(lists());
    host.0.borrow_mut().broken.push("fake:speakers".into());
    let mut w = Walk::new("walk-first-run", host.clone());
    assert!(w.p.model.audio.is_err(), "the system default (the speakers) does not start");
    assert!(w.tmp.files().is_empty(), "a fresh start writes nothing before a change");

    w.step("open-menu", "tap MENU, then Settings", Press::Control(Control::Menu));
    w.step("open-settings", "Settings", Press::Row("Settings"));
    let v = reel_app::panel::View::of(&w.p.model);
    let failing = v.list.unwrap().rows.into_iter().find(|r| r.label == "System default").unwrap();
    assert!(
        failing.dim && failing.detail.contains("not playing"),
        "the failing choice is not shown as working: {failing:?}"
    );
    w.step("highlight-usb", "Tap an output", Press::Row("USB audio interface"));
    w.step("choose-usb", "again to play through it", Press::Row("USB audio interface"));
    assert_eq!(w.p.model.audio.as_ref().unwrap().id, "fake:usb-out");

    w.step("close-settings", "Close shuts settings", Press::Control(Control::Menu));
    assert!(w.p.model.overlay.is_none());
    let key = w.layout.keys().into_iter().find(|k| k.0 == 7).unwrap().1.center();
    w.step("play", "keyboard strip", Press::Events(click(key).into_iter().take(2).collect()));
    let peak = host.render(4800).iter().fold(0.0f32, |a, s| a.max(s.abs()));
    assert!(peak > 0.01, "the note sounds through the chosen output: {peak}");
    w.step("let-go", "", Press::Events(click(key).into_iter().skip(2).collect()));
    assert!(w.p.model.held_notes().is_empty());

    w.step("menu-again", "MENU", Press::Control(Control::Menu));
    scroll_until(&mut w, "Settings: sound output, MIDI");
    w.step("settings-again", "Settings: sound output, MIDI", Press::Row("Settings"));
    scroll_until(&mut w, "Keys 25");
    w.step("highlight-midi", "MIDI keyboard", Press::Row("Keys 25"));
    w.step("choose-midi", "again to choose it", Press::Row("Keys 25"));
    assert_eq!(host.0.borrow().midi_open.as_deref(), Some("fake-midi-1"));
    w.step("close", "MENU", Press::Control(Control::Menu));

    host.render(48_000);
    host.midi_in(MidiEvent::NoteOn { channel: 0, note: 69, velocity: 100 });
    let peak = host.render(4800).iter().fold(0.0f32, |a, s| a.max(s.abs()));
    assert!(peak > 0.01, "the MIDI keyboard plays: {peak}");
    let now = w.p.model.now + 0.1;
    w.p.model.act(Action::Tick(now));
    w.step("midi-played", "", Press::Events(vec![]));
    assert!(w.p.model.status.contains("A4"), "{}", w.p.model.status);

    w.p.model.save_now();
    let again = open(&w.tmp, &host).model;
    assert_eq!(again.audio.as_ref().unwrap().id, "fake:usb-out", "the next launch reopens the chosen output");
    assert_eq!(again.midi.as_ref().and_then(|r| r.as_ref().ok()).map(String::as_str), Some("Keys 25"));
    w.finish();
}
