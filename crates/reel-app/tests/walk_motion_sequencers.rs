//! A first-time user finds the paired loops, the drawn line and the bouncing notes from what
//! the screen says: two loops at once and a note put into one, a line drawn, started, taken
//! back and wiped, then notes dropped into the container and let out again.

mod common;
use common::*;
use egui::{Event, Key, Modifiers};
use reel_app::host::FakeHost;
use reel_app::panel::sequencer::{phrase, view};
use reel_app::panel::{Action, Control, Mode};
use reel_core::seq::{PairMode, REST, SeqKind};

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

/// The blue of the look shown.
fn blue(l: &reel_app::ui::Layout) -> egui::Color32 {
    if l.skin == reel_app::panel::Skin::Studio { egui::Color32::from_rgb(64, 132, 236) } else { HUES[0] }
}

fn notes_sent(w: &Walk) -> Vec<u8> {
    let sent = std::mem::take(&mut w.host.0.borrow_mut().midi_sent);
    sent.into_iter().filter(|m| m[0] == 0x90).map(|m| m[1]).collect()
}

fn scroll_until(w: &mut Walk, text: &str) {
    let mut n = 0;
    while !w.shows(text) {
        n += 1;
        assert!(n < 14, "scrolling never shows {text:?}");
        let at = w.layout.sheet.center();
        w.step("scroll", "", Press::Events(drag(at, 120.0)));
    }
}

fn start(tag: &str) -> Walk {
    let mut w = Walk::new(tag, FakeHost::with(lists()));
    w.p.model.settings.set("midi.output", Some("fake-midi-out-1"));
    reel_app::panel::settings_page::apply_midi_out(&mut w.p.model);
    w.step("synth", "SYNTH", Press::Control(Control::Mode(Mode::Synth)));
    w
}

/// The first press of SEQ lists the sequencers; the row is highlighted, then chosen.
fn choose(w: &mut Walk, row: &'static str, kind: SeqKind) {
    w.step("press-seq", "SEQ", Press::Control(Control::Seq));
    scroll_until(w, row);
    w.step("highlight", row, Press::Row(row));
    w.step("choose", row, Press::Row(row));
    assert_eq!(phrase(&w.p.model).kind, kind);
}

#[test]
fn play_two_loops_at_once_and_put_a_note_in_one() {
    let mut w = start("walk-pairs");
    choose(&mut w, "Paired loops", SeqKind::Pairs);
    assert!(w.coach().contains("Hold a white key"), "{}", w.coach());
    notes_sent(&w);
    w.step("hold-c4", "Hold a white key", Press::Events(keys(&[Key::A], true)));
    pull(&mut w, 0.9);
    w.step("one-loop", "", Press::Events(vec![]));
    assert!(w.shows("another white key joins in"), "{}", w.coach());
    let alone = notes_sent(&w);
    assert!(alone.len() >= 3, "it plays with nothing entered first: {alone:?}");
    w.step("add-e4", "another white key", Press::Events(keys(&[Key::D], true)));
    pull(&mut w, 1.9);
    w.step("two-loops", "", Press::Events(vec![]));
    assert!(w.shows("C4 and E4"), "{}", w.coach());
    assert!(notes_sent(&w).contains(&55), "E4's lower loop is in it");
    w.step("hold-on", "hold", Press::Encoder(3, 1));
    w.step("let-go", "adds its loop or takes it away", Press::Events(keys(&[Key::A, Key::D], false)));
    notes_sent(&w);
    pull(&mut w, 1.0);
    assert!(!notes_sent(&w).is_empty(), "with hold they play on");
    w.step("take-c4-away", "takes it away", Press::Events(keys(&[Key::A], true)));
    w.step("c4-up", "", Press::Events(keys(&[Key::A], false)));
    pull(&mut w, 0.1);
    assert_eq!(view(&w.p.model).unwrap().keys, [64], "C4's loop is gone, E4's goes on");
    w.step("c4-gone", "", Press::Events(vec![]));
    let cursor = drawn_in(&mut w.p, SIZES[0].1, blue(&w.layout));
    assert_eq!(cursor.len(), 2, "C4's loop stays in the picture, as keys would change it: {cursor:?}");

    w.step("shift", "SHIFT", Press::Control(Control::Shift));
    assert!(w.shows("play mode") && w.shows("erase"), "{}", w.coach());
    w.step("mode", "play mode", Press::Encoder(3, 2));
    assert_eq!(phrase(&w.p.model).pairs.mode, PairMode::FillIn);
    w.step("mode-back", "play mode", Press::Encoder(3, -2));
    w.step("shift-back", "SHIFT", Press::Control(Control::Shift));
    w.step("shift-again", "SHIFT", Press::Control(Control::Shift));
    let was = phrase(&w.p.model).pairs.loops[0].steps;
    w.step("enter-d4", "play keys to set steps", Press::Events(keys(&[Key::S], true)));
    w.step("enter-d4-up", "", Press::Events(keys(&[Key::S], false)));
    let now = phrase(&w.p.model).pairs.loops[0].steps;
    assert_eq!((was[0][1], now[0][1]), (REST, 62), "the note goes into the loop shown, C4's, at the cursor");
    assert!(w.shows("C4 loop"), "and the screen says which: {}", w.coach());
    w.step("done", "SHIFT", Press::Control(Control::Shift));
    assert!(!w.p.model.seq.entering, "{}", w.p.model.status);
    w.step("seq-off", "SEQ", Press::Control(Control::Seq));
    pull(&mut w, 0.2);
    notes_sent(&w);
    pull(&mut w, 0.5);
    assert!(notes_sent(&w).is_empty(), "SEQ stops it");
    w.finish();
}

#[test]
fn draw_a_line_play_it_take_some_back_and_wipe_it() {
    let mut w = start("walk-line");
    choose(&mut w, "Drawn line", SeqKind::Line);
    assert!(w.coach().contains("Turn the blue encoder to draw"), "{}", w.coach());
    w.step("along", "blue encoder", Press::Encoder(0, 6));
    w.step("up", "draw y", Press::Encoder(1, 7));
    w.step("along-again", "draw x", Press::Encoder(0, 6));
    w.step("down", "draw y", Press::Encoder(1, -3));
    w.step("last", "draw x", Press::Encoder(0, 4));
    assert!(w.coach().contains("Hold a key to play"), "{}", w.coach());
    notes_sent(&w);
    w.step("hold-c4", "Hold a key to play", Press::Events(keys(&[Key::A], true)));
    pull(&mut w, 1.2);
    w.step("playing", "", Press::Events(vec![]));
    assert_eq!(notes_sent(&w), [60, 67, 64], "as drawn: along at C4, up to G4, down to E4");
    w.step("let-go", "", Press::Events(keys(&[Key::A], false)));
    w.step("shift", "SHIFT", Press::Control(Control::Shift));
    assert!(w.shows("divider") && w.shows("grid"), "{}", w.coach());
    w.step("grid", "grid", Press::Encoder(2, 1));
    w.step("start", "orange right to play", Press::Encoder(3, 1));
    pull(&mut w, 0.3);
    assert!(!notes_sent(&w).is_empty(), "SHIFT and orange start it with no key held");
    w.step("faster", "divider", Press::Encoder(1, 1));
    assert!(w.shows("divider x2"), "{}", w.p.model.status);
    w.step("take-back", "turn blue left to erase", Press::Encoder(0, -4));
    assert_eq!(w.p.model.seq.drawings[0].x, 12, "the last stretch is gone");
    w.step("stop", "hold", Press::Encoder(3, -1));
    pull(&mut w, 0.1);
    assert!(view(&w.p.model).unwrap().at.is_none(), "orange to the left stops it");
    w.step("shift-off", "SHIFT", Press::Control(Control::Shift));
    let blue = w.layout.encoders[0].center();
    w.step("wipe", "draw x", Press::Events(click(blue)));
    assert!(w.coach().contains("bring the line back"), "{}", w.coach());
    let blue = w.layout.encoders[0].center();
    w.step("bring-back", "bring the line back", Press::Events(click(blue)));
    assert!(phrase(&w.p.model).has_notes(), "the line is there again");
    w.finish();
}

#[test]
fn drop_notes_in_the_container_and_let_them_out() {
    let mut w = start("walk-bounce");
    choose(&mut w, "Bouncing notes", SeqKind::Bounce);
    assert!(w.coach().contains("Press keys to drop notes in"), "{}", w.coach());
    notes_sent(&w);
    w.step("drop-c4", "Press keys", Press::Events(keys(&[Key::A], true)));
    w.step("c4-up", "", Press::Events(keys(&[Key::A], false)));
    pull(&mut w, 0.7);
    w.step("falling", "", Press::Events(vec![]));
    w.step("drop-g4", "press keys for more", Press::Events(keys(&[Key::G], true)));
    w.step("g4-up", "", Press::Events(keys(&[Key::G], false)));
    pull(&mut w, 3.0);
    w.step("two", "", Press::Events(vec![]));
    assert!(w.shows("2 notes bouncing"), "{}", w.coach());
    let heard = notes_sent(&w);
    assert!(heard.len() > 5 && heard.contains(&60) && heard.contains(&67), "both keep playing: {heard:?}");
    w.step("faster", "rotation", Press::Encoder(0, 6));
    w.step("heavier", "heaviness", Press::Encoder(1, 4));
    w.step("shift", "SHIFT", Press::Control(Control::Shift));
    w.step("by-hand", "by hand", Press::Encoder(0, 1));
    w.step("shift-off", "tap SHIFT, then turn blue", Press::Control(Control::Shift));
    let turned = view(&w.p.model).unwrap().turned;
    w.step("crank", "turn blue to turn the container", Press::Encoder(0, 4));
    pull(&mut w, 1.0);
    assert!((view(&w.p.model).unwrap().turned - turned).abs() > 0.5, "the blue encoder turns it");
    let blue = w.layout.encoders[0].center();
    w.step("tempo-again", "rotation", Press::Events(click(blue)));
    w.step("open", "shape to the end", Press::Encoder(2, 3));
    pull(&mut w, 8.0);
    w.step("empty", "", Press::Events(vec![]));
    assert!(view(&w.p.model).unwrap().balls.is_empty(), "they all fell out");
    assert!(w.shows("Press keys to drop notes in"), "{}", w.coach());
    w.finish();
}
