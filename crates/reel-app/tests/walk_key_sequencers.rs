//! A first-time user finds the arpeggiator and the note latch from what the screen says: the
//! chooser, a chord held, the SHIFT row, hold, then the latch's split and clearing it.

mod common;
use common::*;
use egui::{Event, Key, Modifiers};
use reel_app::host::FakeHost;
use reel_app::panel::sequencer::{phrase, view};
use reel_app::panel::{Action, Control, Mode};
use reel_core::seq::{ArpOrder, SeqKind};

const RATE: usize = 48_000;

fn pull(w: &mut Walk, secs: f64) {
    let mut left = (secs * RATE as f64) as usize;
    while left > 0 {
        let n = left.min(512);
        w.host.render(n);
        left -= n;
        w.host.settle();
        let now = w.p.model.now + n as f64 / RATE as f64;
        w.p.model.act(Action::Tick(now));
    }
}

fn keys(ks: &[Key], pressed: bool) -> Vec<Event> {
    let one = |k: &Key| Event::Key { key: *k, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    ks.iter().map(one).collect()
}

fn notes_sent(w: &Walk) -> Vec<u8> {
    let sent = std::mem::take(&mut w.host.0.borrow_mut().midi_sent);
    sent.into_iter().filter(|m| m[0] == 0x90).map(|m| m[1]).collect()
}

fn scroll_until(w: &mut Walk, text: &str) {
    let mut n = 0;
    while !w.shows(text) {
        n += 1;
        assert!(n < 10, "scrolling never shows {text:?}");
        let at = w.layout.sheet.center();
        w.step("scroll", "", Press::Events(drag(at, 160.0)));
    }
}

/// C4, E4 and G4 on the computer keyboard.
const CHORD: [Key; 3] = [Key::A, Key::D, Key::G];

#[test]
fn hold_a_chord_on_the_arpeggiator_then_latch_a_drone_under_it() {
    let host = FakeHost::with(lists());
    let mut w = Walk::new("walk-key-sequencers", host.clone());
    w.p.model.settings.set("midi.output", Some("fake-midi-out-1"));
    reel_app::panel::settings_page::apply_midi_out(&mut w.p.model);
    w.step("synth", "SYNTH", Press::Control(Control::Mode(Mode::Synth)));

    w.step("press-seq", "SEQ", Press::Control(Control::Seq));
    scroll_until(&mut w, "Arpeggiator: the keys held, one after another");
    w.step("highlight-arp", "Arpeggiator", Press::Row("Arpeggiator"));
    w.step("choose-arp", "Arpeggiator", Press::Row("Arpeggiator"));
    assert_eq!(phrase(&w.p.model).kind, SeqKind::Arp);
    assert!(w.coach().contains("hold a chord"), "{}", w.coach());
    assert!(w.shows("note value") && w.shows("pattern"), "the encoders say what they do");

    notes_sent(&w);
    w.step("hold-chord", "hold a chord", Press::Events(keys(&CHORD, true)));
    pull(&mut w, 1.1);
    w.step("playing", "", Press::Events(vec![]));
    assert!(w.shows("Playing C4 E4 G4"), "{}", w.coach());
    let played = notes_sent(&w);
    assert_eq!(played[..6], [60, 64, 67, 60, 64, 67], "up from the lowest, one after another: {played:?}");
    assert!((8..=10).contains(&played.len()), "sixteenths at 120 BPM for 1.1 s: {}", played.len());

    w.step("pattern", "pattern", Press::Encoder(2, 1));
    assert_eq!(phrase(&w.p.model).arp.order, ArpOrder::Down);
    w.step("shift", "SHIFT", Press::Control(Control::Shift));
    assert!(w.shows("octaves") && w.shows("gaps"), "SHIFT shows the other row: {}", w.coach());
    w.step("octaves", "octaves", Press::Encoder(1, 1));
    assert_eq!(phrase(&w.p.model).arp.octaves, 2);
    w.step("shift-back", "SHIFT again goes back", Press::Control(Control::Shift));
    notes_sent(&w);
    pull(&mut w, 0.8);
    let two = notes_sent(&w);
    assert!(two.windows(3).any(|x| x == [79, 76, 72]), "down from the octave above: {two:?}");
    w.step("hold-on", "hold", Press::Encoder(3, 1));
    w.step("let-go", "Playing", Press::Events(keys(&CHORD, false)));
    notes_sent(&w);
    pull(&mut w, 0.5);
    assert!(!notes_sent(&w).is_empty(), "with hold it plays on after the keys are let go");
    w.step("seq-off", "SEQ", Press::Control(Control::Seq));
    pull(&mut w, 0.2);
    assert!(notes_sent(&w).is_empty(), "SEQ stops it");

    w.step("menu", "MENU", Press::Control(Control::Menu));
    scroll_until(&mut w, "Sequencer: note loop, grid, arpeggiator and others");
    w.step("seq-row", "Sequencer", Press::Row("Sequencer: note loop, grid"));
    scroll_until(&mut w, "Note latch: keys stay on until pressed again");
    w.step("highlight-latch", "Note latch", Press::Row("Note latch"));
    w.step("choose-latch", "Note latch", Press::Row("Note latch"));
    assert!(w.coach().contains("a key stays on until pressed again"), "{}", w.coach());
    w.step("split", "split", Press::Encoder(0, 60));
    assert!(w.shows("from C4"), "the split says where it is: {}", w.p.model.status);
    w.step("press-c4", "stays on", Press::Events(keys(&[Key::A], true)));
    w.step("release-c4", "", Press::Events(keys(&[Key::A], false)));
    pull(&mut w, 0.1);
    w.step("latched", "", Press::Events(vec![]));
    assert!(w.shows("1 latched"), "{}", w.coach());
    assert_eq!(view(&w.p.model).unwrap().keys, vec![60], "C4 stays on after it is let go");
    notes_sent(&w);
    w.step("octave-down", "OCT -", Press::Control(Control::OctaveDown));
    w.step("bass", "from C4", Press::Events(keys(&[Key::G], true)));
    w.step("bass-up", "", Press::Events(keys(&[Key::G], false)));
    pull(&mut w, 0.1);
    let sent = std::mem::take(&mut w.host.0.borrow_mut().midi_sent);
    assert_eq!(sent.iter().map(|m| (m[0], m[1])).collect::<Vec<_>>(), vec![(0x90, 55), (0x80, 55)], "G3 just plays");
    assert_eq!(view(&w.p.model).unwrap().keys, vec![60], "and does not latch");
    let orange = w.layout.encoders[3].center();
    w.step("clear", "orange encoder for all", Press::Events(click(orange)));
    pull(&mut w, 0.1);
    assert!(view(&w.p.model).unwrap().keys.is_empty(), "pressing orange lets go of it");
    w.finish();
}
