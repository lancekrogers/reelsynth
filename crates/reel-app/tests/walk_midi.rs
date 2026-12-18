//! A first-time user's walk: find the sound module, play it from this panel, set the channel,
//! watch what a MIDI keyboard sends, and play the sounds here again, led by what the screen says,
//! in both looks.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::com::{Page, controlling, shown};
use reel_app::panel::{Action, Control, Skin};
use reel_audio::MidiEvent;

fn pass(w: &mut Walk, frames: usize) -> f32 {
    let out = w.host.render(frames);
    w.host.settle();
    w.p.model.act(Action::Tick(1.0));
    out.iter().fold(0.0, |a, x| a.max(x.abs()))
}

#[test]
fn play_another_instrument_from_here_and_come_back() {
    for &skin in Skin::ALL {
        let third = if skin == Skin::Studio { "green" } else { "ochre" };
        let mut w = Walk::new(&format!("walk-midi-{third}"), FakeHost::with(lists()));
        w.p.model.settings.set("panel.skin", Some(skin.id()));
        w.step("look", "", Press::Events(vec![]));
        if skin == Skin::Studio {
            w.step("menu", "MENU", Press::Control(Control::Menu));
            for _ in 0..12 {
                if !w.shows("MIDI devices: which play here") {
                    let at = w.layout.sheet.center();
                    w.step("scroll-menu", "MENU", Press::Events(drag(at, 160.0)));
                }
            }
            w.step("devices", "MIDI devices: which play here", Press::Row("MIDI devices"));
        } else {
            w.step("shift", "SHIFT", Press::Control(Control::Shift));
            w.step("com", "OUT", Press::Control(Control::Output));
            w.step("devices", "T3 MIDI devices", Press::Control(Control::T(2)));
        }
        assert_eq!(shown(&w.p.model), Some(Page::Devices));
        w.step("find", "Blue picks a device", Press::Encoder(0, 1));
        assert!(w.shows("Sound module"));
        w.step("use-it", "orange changes it", Press::Encoder(3, 1));
        assert_eq!(w.host.0.borrow().midi_out_open.as_deref(), Some("fake-midi-out-1"), "{}", w.p.model.status);
        assert!(w.shows("What is played here goes to Sound module"), "{}", w.p.model.status);
        let hint = if skin == Skin::Studio { "T2 controller" } else { "T2 " };
        w.step("controller", hint, Press::Control(Control::T(1)));
        assert!(controlling(&w.p.model) && w.shows("KEYS PLAY NO SOUND HERE"));
        pass(&mut w, 96_000);
        w.host.0.borrow_mut().midi_sent.clear();
        w.step("key", "The keys play other instruments", Press::Key(0));
        assert!(w.shows("not heard here"), "{}", w.p.model.status);
        assert_eq!(pass(&mut w, 9_600), 0.0);
        let sent = std::mem::take(&mut w.host.0.borrow_mut().midi_sent);
        assert!(sent[0][..2] == [0x90, 60] && sent[1][..2] == [0x80, 60] && sent.len() == 2, "{sent:?}");
        w.step("shift-on", "SHIFT sets it up", Press::Control(Control::Shift));
        w.step("channel", "blue sets the channel", Press::Encoder(0, 9));
        assert!(w.shows("channel 10") && w.p.model.shift(), "SHIFT stays on for the whole turn: {}", w.p.model.status);
        if w.p.model.shift() {
            w.step("shift-off", "", Press::Control(Control::Shift));
        }
        let hint = if skin == Skin::Studio { "T1 system" } else { "T1 " };
        w.step("system", hint, Press::Control(Control::T(0)));
        w.step("monitor", "Blue picks a setting", Press::Encoder(0, 2));
        assert!(w.shows("nothing has arrived yet") && w.shows("no MIDI input: T3"));
        let hint = if skin == Skin::Studio { "T3 devices" } else { "T3 " };
        w.step("to-keyboard", hint, Press::Control(Control::T(2)));
        w.step("keyboard", "Blue picks a device", Press::Encoder(0, -9));
        w.step("keyboard-on", "orange changes it", Press::Encoder(3, 1));
        let hint = if skin == Skin::Studio { "T1 system" } else { "T1 " };
        w.step("watch", hint, Press::Control(Control::T(0)));
        w.host.midi_in(MidiEvent::NoteOn { channel: 2, note: 50, velocity: 83 });
        w.host.midi_in(MidiEvent::NoteOff { channel: 2, note: 50 });
        pass(&mut w, 512);
        w.step("arrived", "Play the MIDI keyboard", Press::Events(vec![]));
        assert!(w.shows("note on") && w.shows("D3 83") && w.shows("03"), "{:?}", w.texts);
        w.step("back", "T1 goes back", Press::Control(Control::T(0)));
        w.step("closed", "BACK closes", Press::Events(key(egui::Key::Escape, egui::Modifiers::NONE)));
        assert_eq!(shown(&w.p.model), None, "{}", w.p.model.status);
        pass(&mut w, 96_000);
        w.p.model.act(Action::KeyDown { key: 0, source: reel_app::panel::Source::Mouse, position: None });
        assert!(pass(&mut w, 4_800) > 0.02, "the keys play here again");
        w.finish();
    }
}
