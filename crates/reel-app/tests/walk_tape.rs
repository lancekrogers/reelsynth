mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Mode, coach_line};

const RATE: usize = 48_000;

/// Plays `secs` through the fake output, letting the writer and the panel keep up.
fn pull(w: &mut Walk, secs: f64) -> f32 {
    let mut peak = 0.0f32;
    let mut left = (secs * RATE as f64) as usize;
    while left > 0 {
        let n = left.min(1024);
        peak = w.host.render(n).iter().fold(peak, |a, s| a.max(s.abs()));
        left -= n;
        w.host.settle();
        w.p.model.act(Action::Tick(1.0));
    }
    peak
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

fn note_down(w: &Walk, k: i32) -> Vec<egui::Event> {
    let at = w.layout.keys().into_iter().find(|x| x.0 == k).unwrap().1.center();
    click(at).into_iter().take(2).collect()
}

fn note_up(w: &Walk, k: i32) -> Vec<egui::Event> {
    let at = w.layout.keys().into_iter().find(|x| x.0 == k).unwrap().1.center();
    click(at).into_iter().skip(2).collect()
}

/// One track as the coach leads it: arm, count in, play a note, stop, back to the start.
fn record_track(w: &mut Walk, t: usize, key: i32, hint: &str) {
    let n = t + 1;
    w.step(&format!("arm-{n}"), hint, Press::Control(Control::Rec));
    assert!(w.shows(&format!("Track {n} armed")), "armed in words: {}", coach_line(&w.p.model));
    w.step(&format!("play-{n}"), "PLAY (or Space) starts recording", Press::Control(Control::Play));
    assert!(coach_line(&w.p.model).starts_with("Count-in"), "{}", coach_line(&w.p.model));
    pull(w, 2.1);
    w.step(&format!("counted-in-{n}"), "", Press::Events(vec![]));
    w.step(&format!("recording-{n}"), "play the keys", Press::Events(note_down(w, key)));
    pull(w, 1.0);
    w.step(&format!("let-go-{n}"), "", Press::Events(note_up(w, key)));
    w.step(&format!("stop-{n}"), "STOP or REC ends it", Press::Control(Control::Stop));
    pull(w, 0.2);
    w.step(&format!("stored-{n}"), "", Press::Events(vec![]));
    assert!(w.p.model.status.starts_with(&format!("Track {n} recorded")), "{}", w.p.model.status);
    w.step(&format!("to-start-{n}"), "<< goes to the start", Press::Control(Control::OctaveDown));
    pull(w, 0.05);
    w.step(&format!("at-start-{n}"), "", Press::Events(vec![]));
    assert!(w.p.model.tape.live.head < 1.0, "back at the start: {}", w.p.model.tape.live.head);
}

#[test]
fn record_four_tracks_fix_one_change_speed_and_loop() {
    let host = FakeHost::with(lists());
    let mut w = Walk::new("walk-tape", host);
    w.step("tape-mode", "TAPE", Press::Control(Control::Mode(Mode::Tape)));
    record_track(&mut w, 0, 0, "REC (or R) arms track 1");
    w.step("listen", "PLAY plays the tape", Press::Control(Control::Play));
    assert!(pull(&mut w, 1.5) > 0.01, "track 1 plays back");
    w.step("stop-listening", "STOP", Press::Control(Control::Stop));
    w.step("back", "<< goes to the start", Press::Control(Control::OctaveDown));
    pull(&mut w, 0.05);
    w.step("at-start", "", Press::Events(vec![]));

    for (t, key) in [(1, 4), (2, 7), (3, 12)] {
        w.step(&format!("pick-track-{}", t + 1), "T1-T4 pick a track", Press::Control(Control::T(t)));
        w.step(
            &format!("synth-{}", t + 1),
            "press SYNTH or DRUM, then a key 1-8",
            Press::Control(Control::Mode(Mode::Synth)),
        );
        w.step(&format!("sound-{}", t + 1), "keys 1-8 pick a sound", Press::Control(Control::Sound(t)));
        w.step(&format!("tape-again-{}", t + 1), "TAPE", Press::Control(Control::Mode(Mode::Tape)));
        record_track(&mut w, t, key, &format!("REC records on track {}", t + 1));
    }
    let tape = &w.p.model.tape.tape;
    for k in 0..4 {
        let takes = &tape.tracks[k].takes;
        assert_eq!(takes.len(), 1, "track {} holds one take", k + 1);
        let peak = (takes[0].start..takes[0].end())
            .step_by(7)
            .map(|p| tape.frame_at(k, p))
            .fold(0.0f32, |a, f| a.max(f[0].abs()).max(f[1].abs()));
        assert!(peak > 0.01, "track {} is not silent: {peak}", k + 1);
    }

    w.step("slower", "speed", Press::Encoder(2, -12));
    let speed = w.p.model.tape.speed;
    assert!(speed < 0.9 && speed > 0.8, "{speed}");
    assert!(w.shows(&format!("{:.0}%", speed * 100.0)), "the speed is on screen");

    w.step("menu", "MENU", Press::Control(Control::Menu));
    scroll_until(&mut w, "Lift the take under the head");
    w.step("lift", "Lift the take under the head", Press::Row("Lift the take under the head"));
    assert!(w.p.model.tape.tape.tracks[3].takes.is_empty(), "{}", w.p.model.status);
    assert!(w.shows("lifted: from track 4"), "the lift buffer is named on screen");
    w.step("drop-back", "DROP", Press::Control(Control::Drop));
    assert_eq!(w.p.model.tape.tape.tracks[3].takes.len(), 1, "{}", w.p.model.status);
    assert!(w.p.model.status.starts_with("Dropped"), "{}", w.p.model.status);
    w.step("menu-undo", "MENU", Press::Control(Control::Menu));
    scroll_until(&mut w, "Undo 6/6: drop on track 4");
    w.step("undo", "Undo 6/6: drop on track 4", Press::Row("Undo 6/6"));
    assert!(w.p.model.tape.tape.tracks[3].takes.is_empty());
    w.step("menu-redo", "MENU", Press::Control(Control::Menu));
    scroll_until(&mut w, "Redo 6/6");
    w.step("redo", "Redo 6/6", Press::Row("Redo 6/6"));
    assert!(w.p.model.overlay.is_none(), "a MENU row acts and closes the list");
    w.step("stop-for-start", "STOP then << goes to the start", Press::Control(Control::Stop));
    w.step("start", "<< goes to the start", Press::Control(Control::OctaveDown));
    pull(&mut w, 0.05);
    w.step("at-start", "", Press::Events(vec![]));

    w.step("play-for-loop", "PLAY plays the tape", Press::Control(Control::Play));
    pull(&mut w, 0.3);
    w.step("rolling", "", Press::Events(vec![]));
    w.step("loop-in", "Keys 1 and 2 set loop in and out", Press::Control(Control::Sound(0)));
    pull(&mut w, 0.5);
    w.step("loop-out", "Keys 1 and 2 set loop in and out", Press::Control(Control::Sound(1)));
    w.step("loop-on", "3 loops", Press::Control(Control::Sound(2)));
    let l = w.p.model.tape.live;
    let (a, b) = (l.loop_in.unwrap() as f64, l.loop_out.unwrap() as f64);
    for _ in 0..12 {
        pull(&mut w, 0.1);
        let h = w.p.model.tape.live.head;
        assert!(h >= a - 2.0 && h <= b + 2.0, "the head stays in the loop: {h} not in {a}..{b}");
    }
    w.step("stop", "STOP", Press::Control(Control::Stop));
    w.finish();
}
