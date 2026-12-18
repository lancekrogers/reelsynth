mod common;
use common::*;
use egui::{Event, Key, Modifiers};
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Mode};
use reel_core::seq::SeqKind;

const RATE: usize = 48_000;

fn scroll_until(w: &mut Walk, text: &str) {
    let mut n = 0;
    while !w.shows(text) {
        n += 1;
        assert!(n < 10, "scrolling never shows {text:?}");
        let at = w.layout.sheet.center();
        w.step("scroll", "", Press::Events(drag(at, 160.0)));
    }
}

/// Plays `secs` of the output, ticking the panel as the window would.
fn pull(w: &mut Walk, secs: f64) {
    let mut left = (secs * RATE as f64) as usize;
    while left > 0 {
        let n = left.min(1024);
        w.host.render(n);
        left -= n;
        w.host.settle();
        let now = w.p.model.now + n as f64 / RATE as f64;
        w.p.model.act(Action::Tick(now));
    }
}

fn key_at(w: &Walk, semis: i32) -> egui::Pos2 {
    w.layout.keys().into_iter().find(|k| k.0 == semis).unwrap().1.center()
}

fn notes_sent(w: &Walk) -> Vec<u8> {
    let sent = std::mem::take(&mut w.host.0.borrow_mut().midi_sent);
    sent.into_iter().filter(|m| m[0] == 0x90).map(|m| m[1]).collect()
}

fn computer_key(k: Key, pressed: bool) -> Event {
    Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }
}

#[test]
fn run_a_sequencer_and_record_it_to_tape() {
    let host = FakeHost::with(lists());
    let mut w = Walk::new("walk-sequencer", host.clone());

    w.step("menu", "MENU", Press::Control(Control::Menu));
    scroll_until(&mut w, "Settings: sound output, MIDI");
    w.step("settings", "Settings", Press::Row("Settings: sound output, MIDI"));
    scroll_until(&mut w, "Sound module");
    w.step("highlight-module", "Sound module", Press::Row("Sound module"));
    w.step("choose-module", "Sound module", Press::Row("Sound module"));
    assert!(w.p.model.status.contains("go to Sound module too"), "{}", w.p.model.status);
    w.step("close-settings", "Close", Press::Control(Control::Menu));
    w.step("synth", "SYNTH", Press::Control(Control::Mode(Mode::Synth)));
    w.step("pick-sound", "keys 1-8 pick a sound", Press::Control(Control::Sound(1)));

    w.step("press-seq", "SEQ", Press::Control(Control::Seq));
    assert!(
        w.shows("Note loop: up to 128 notes"),
        "the first SEQ shows the kinds: {} / {:?}",
        w.p.model.status,
        w.p.model.overlay
    );
    w.step("highlight-loop", "Note loop", Press::Row("Note loop"));
    w.step("choose-loop", "Note loop", Press::Row("Note loop"));
    assert!(w.coach().contains("Hold SHIFT (or tap it) and play keys"), "{}", w.coach());

    w.step("tap-shift", "tap it", Press::Control(Control::Shift));
    let phrase: [Option<i32>; 8] = [Some(0), Some(2), Some(4), Some(7), None, Some(9), Some(7), Some(4)];
    for (i, n) in phrase.iter().enumerate() {
        match n {
            Some(k) => w.step(&format!("enter-{i}"), "keys to enter notes", Press::Events(click(key_at(&w, *k)))),
            None => w.step(&format!("rest-{i}"), "OCT + adds a rest", Press::Control(Control::OctaveUp)),
        }
    }
    assert!(w.shows("REST"), "OCT + is labelled for what it does now");
    assert!(w.shows("entering notes"), "the title says notes are being entered");
    w.step("end-entry", "SHIFT", Press::Control(Control::Shift));
    let p = reel_app::panel::sequencer::phrase(&w.p.model).to_owned();
    assert_eq!(&p.notes[..p.count as usize], &[60, 62, 64, 67, 255, 69, 67, 64]);
    assert!(w.coach().contains("Press a key to play it"), "{}", w.coach());

    notes_sent(&w);
    w.step("hold-c4", "Press a key", Press::Events(vec![computer_key(Key::A, true)]));
    pull(&mut w, 1.15);
    w.step("playing", "", Press::Events(vec![]));
    let first = notes_sent(&w);
    assert_eq!(first[..7], [60, 62, 64, 67, 69, 67, 64], "C4 plays it as entered: {first:?}");
    w.step("add-e4", "keys move it", Press::Events(click(key_at(&w, 4)).into_iter().take(2).collect()));
    let moved = notes_sent(&w);
    pull(&mut w, 1.15);
    let moved: Vec<u8> = moved.into_iter().chain(notes_sent(&w)).collect();
    assert!(moved.len() >= 6, "{moved:?}");
    assert!(moved.iter().all(|n| [64, 66, 68, 71, 73].contains(n)), "E4 moves it up a third: {moved:?}");
    let mut release = vec![computer_key(Key::A, false)];
    release.extend(click(key_at(&w, 4)).into_iter().skip(2));
    w.step("let-go", "", Press::Events(release));
    pull(&mut w, 0.2);
    assert!(notes_sent(&w).is_empty(), "let go without hold, it stops");

    let seq = |w: &Walk| *reel_app::panel::sequencer::phrase(&w.p.model);
    w.step("stopped", "", Press::Events(vec![]));
    let blue = w.layout.encoders[0].center();
    w.step("by-hand", "the blue encoder to step by hand", Press::Events(click(blue)));
    assert!(seq(&w).manual && w.coach().contains("each key plays the next note"), "{}", w.coach());
    for i in 0..3 {
        w.step(&format!("by-hand-{i}"), "each key plays the next note", Press::Events(click(key_at(&w, 0))));
        pull(&mut w, 0.3);
    }
    assert_eq!(notes_sent(&w), [60, 62, 64], "a note a key, however long between them");
    w.step("tempo-again", "press the blue encoder for the tempo", Press::Events(click(blue)));
    assert!(!seq(&w).manual);
    pull(&mut w, 0.1);
    w.step("ready-again", "", Press::Events(vec![]));
    w.step("loop-shift", "SHIFT: rotate, direction", Press::Control(Control::Shift));
    w.step("rotate", "rotate", Press::Encoder(2, 3));
    w.step("direction", "direction", Press::Encoder(3, 1));
    w.step("loop-shift-back", "SHIFT again goes back", Press::Control(Control::Shift));
    w.step("play-turned", "Press a key", Press::Events(vec![computer_key(Key::A, true)]));
    pull(&mut w, 0.55);
    w.step("let-go-turned", "", Press::Events(vec![computer_key(Key::A, false)]));
    let turned = notes_sent(&w);
    assert_eq!(turned[..4], [67, 64, 62, 60], "backwards from three before the end: {turned:?}");
    pull(&mut w, 0.2);
    w.step("stopped-again", "", Press::Events(vec![]));
    w.step("loop-shift-2", "SHIFT: rotate, direction", Press::Control(Control::Shift));
    w.step("unrotate", "rotate", Press::Encoder(2, -3));
    w.step("forward", "direction", Press::Encoder(3, -1));
    w.step("loop-shift-back-2", "SHIFT again goes back", Press::Control(Control::Shift));
    notes_sent(&w);

    w.step("tempo", "TEMPO", Press::Control(Control::Tempo));
    w.step("tempo-down", "turn the blue encoder", Press::Encoder(0, -20));
    assert_eq!(w.p.model.tempo.bpm, 100.0);
    let start = w.p.model.now + 3.0;
    for (i, gap) in [0.0, 0.603, 0.598, 0.601].into_iter().enumerate() {
        let now = if i == 0 { start } else { w.p.model.now + gap };
        w.p.model.act(Action::Tick(now));
        w.step(&format!("tap-{i}"), "Tap TEMPO in time", Press::Control(Control::Tempo));
    }
    let bpm = w.p.model.tempo.bpm;
    assert!((bpm - 100.0).abs() < 0.5, "four taps 0.6 s apart: {bpm}");
    let tenths = ((100.0 - bpm) * 10.0).round() as i32;
    if tenths != 0 {
        w.step("fine", "SHIFT first: finely", Press::Control(Control::Shift));
        w.step("tempo-exact", "SHIFT", Press::Encoder(0, tenths));
    }
    assert!((w.p.model.tempo.bpm - 100.0).abs() < 1e-9, "{}", w.p.model.status);

    w.step("show-seq", "SEQ", Press::Control(Control::Seq));
    w.step("swing", "swing", Press::Encoder(1, 5));
    assert!((reel_app::panel::sequencer::phrase(&w.p.model).swing - 0.2).abs() < 1e-6);
    w.step("hold-on", "hold", Press::Encoder(3, 1));
    assert!(reel_app::panel::sequencer::phrase(&w.p.model).hold);

    w.step("menu-for-grid", "MENU", Press::Control(Control::Menu));
    scroll_until(&mut w, "Sequencer: note loop, grid, arpeggiator and others");
    w.step("grid-chooser", "Sequencer", Press::Row("Sequencer: note loop, grid, arpeggiator and others"));
    w.step("highlight-grid", "Step grid", Press::Row("Step grid"));
    w.step("choose-grid", "Step grid", Press::Row("Step grid"));
    assert_eq!(reel_app::panel::sequencer::phrase(&w.p.model).kind, SeqKind::Steps);
    assert!(w.coach().contains("Tap the grid"), "{}", w.coach());
    for s in [0, 4, 8, 12] {
        let at = reel_app::ui::grid_step(&w.layout, s).expect("the grid is drawn").center();
        w.step(&format!("step-{}", s + 1), "Tap", Press::Events(click(at)));
    }
    let steps = reel_app::panel::sequencer::phrase(&w.p.model).steps;
    assert!([0, 4, 8, 12].iter().all(|s| steps[*s][0] == 64), "{steps:?}");
    let set = |w: &Walk| (0..16).filter(|s| seq(w).steps[*s][0] != 255).collect::<Vec<usize>>();
    w.step("grid-shift", "SHIFT erases and moves them", Press::Control(Control::Shift));
    w.step("later", "move notes", Press::Encoder(1, 1));
    assert_eq!(set(&w), [1, 5, 9, 13], "every note a step later");
    w.step("earlier", "move notes", Press::Encoder(1, -1));
    w.step("play-mode", "play mode", Press::Encoder(3, 1));
    assert!(w.shows("reverse"), "{}", w.p.model.status);
    w.step("play-mode-back", "play mode", Press::Encoder(3, -1));
    w.step("erase", "erase", Press::Encoder(0, 1));
    assert_eq!(set(&w), [0, 4, 8], "the step at the cursor is empty");
    w.step("section", "section", Press::Encoder(2, 4));
    assert!(w.shows("section step 5"), "{}", w.p.model.status);
    w.step("section-back", "section", Press::Encoder(2, -4));
    w.step("grid-shift-back", "SHIFT again goes back", Press::Control(Control::Shift));
    let at = reel_app::ui::grid_step(&w.layout, 12).expect("the grid is drawn").center();
    w.step("step-13-again", "Tap", Press::Events(click(at)));
    w.step("grid-hold", "hold", Press::Encoder(3, 1));
    w.step("play-grid", "press a key", Press::Events(click(key_at(&w, 0))));
    pull(&mut w, 0.3);
    w.step("grid-playing", "", Press::Events(vec![]));
    assert!(w.shows("Playing: tap steps"), "{}", w.coach());

    w.step("tape-mode", "TAPE", Press::Control(Control::Mode(Mode::Tape)));
    w.step("arm", "REC", Press::Control(Control::Rec));
    w.step("play", "PLAY", Press::Control(Control::Play));
    assert!(w.coach().starts_with("Count-in"), "{}", w.coach());
    pull(&mut w, 2.5);
    w.step("recording", "", Press::Events(vec![]));
    pull(&mut w, 4.9);
    w.step("stop", "STOP", Press::Control(Control::Stop));
    pull(&mut w, 0.3);
    w.step("stored", "", Press::Events(vec![]));
    w.finish();

    let tape = &w.p.model.tape.tape;
    let take = *tape.tracks[0].takes.first().expect("track 1 holds the take");
    let frames: Vec<reel_dsp::Frame> = (take.start..take.end()).map(|p| tape.frame_at(0, p)).collect();
    let tape_rate = reel_tape::RATE as f64;
    let hits: Vec<usize> =
        reel_dsp::sample::hits(&frames, tape_rate as f32, 32).into_iter().map(|h| h.0).filter(|h| *h > 0).collect();
    let beat = 60.0 / 100.0 * tape_rate;
    assert!(hits.len() >= 7, "two bars of quarter notes: {hits:?}");
    for pair in hits.windows(2) {
        let gap = (pair[1] - pair[0]) as f64;
        let off = gap - (gap / beat).round() * beat;
        assert!(off.abs() <= 256.0 * tape_rate / RATE as f64, "on the ticks at 100 BPM within a block: {hits:?}");
    }
}
