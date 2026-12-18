//! A first-time user's walk through the chop, a memory, the beat markers, a merged drop, a
//! resample, a sound on tape and the two mixdown sides, led by what the screen says.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Mode};

const RATE: usize = 48_000;

fn pull(w: &mut Walk, now: &mut f64, secs: f64) {
    let mut left = (secs * RATE as f64) as usize;
    while left > 0 {
        let n = left.min(1024);
        w.host.render(n);
        left -= n;
        *now += n as f64 / RATE as f64;
        w.host.settle();
        w.p.model.act(Action::Tick(*now));
    }
    w.step("time-passes", "", Press::Events(vec![]));
}

fn scroll_to(w: &mut Walk, text: &'static str) {
    let mut n = 0;
    while !w.shows(text) {
        n += 1;
        assert!(n < 14, "scrolling never shows {text:?}");
        let at = w.layout.sheet.center();
        w.step("scroll", "", Press::Events(drag(at, 160.0)));
    }
}

fn menu(w: &mut Walk, row: &'static str) {
    w.step("menu", "", Press::Control(Control::Menu));
    scroll_to(w, row);
    w.step("menu-row", row, Press::Row(row));
}

/// Opens the mixdowns with the output key, or from MENU in the look that has no such key.
fn mixdowns(w: &mut Walk) {
    if w.on_panel(Control::Output) {
        w.step("mixdowns", "", Press::Control(Control::Output));
    } else {
        menu(w, "Mixdowns: record");
    }
}

/// A T key on the open list, or the list's row where the list lies over the T keys.
fn side(w: &mut Walk, name: &str, hint: &str, t: usize, row: &'static str) {
    let key = w.on_panel(Control::Output);
    w.step(name, hint, if key { Press::Control(Control::T(t)) } else { Press::Row(row) });
}

#[test]
fn chop_remember_merge_resample_and_keep_a_sound_on_tape() {
    let mut w = Walk::new("walk-tape-tricks", FakeHost::with(lists()));
    let mut t = 0.0;
    w.step("tape-mode", "TAPE", Press::Control(Control::Mode(Mode::Tape)));
    menu(&mut w, "Count-in before recording (on)");
    pull(&mut w, &mut t, 0.1);
    for (k, key) in [(0, 0), (1, 7)] {
        w.step("pick", "", Press::Control(Control::T(k)));
        w.step("arm", "REC", Press::Control(Control::Rec));
        w.step("play", "press PLAY", Press::Control(Control::Play));
        for _ in 0..3 {
            let at = w.layout.keys().into_iter().find(|x| x.0 == key).unwrap().1.center();
            let e = click(at);
            w.step("key-down", "play the keys", Press::Events(e[..2].to_vec()));
            pull(&mut w, &mut t, 0.5);
            w.step("key-up", "", Press::Events(e[2..].to_vec()));
            pull(&mut w, &mut t, 0.2);
        }
        w.step("stop", "STOP or REC ends it", Press::Control(Control::Stop));
        pull(&mut w, &mut t, 0.3);
        w.step("to-start", "<< goes to the start", Press::Control(Control::OctaveDown));
        pull(&mut w, &mut t, 0.1);
    }

    w.step("listen", "PLAY", Press::Control(Control::Play));
    pull(&mut w, &mut t, 0.3);
    w.step("chop", "6 chops", Press::Control(Control::Sound(5)));
    pull(&mut w, &mut t, 0.4);
    assert!(w.p.model.tape.live.chop && w.p.model.status.contains("tap key 6 again"), "{}", w.p.model.status);
    w.step("chop-off", "tap key 6 again", Press::Control(Control::Sound(5)));
    w.step("memory", "7 and 8 are memories", Press::Control(Control::Sound(6)));
    w.step("slower", "turn encoders", Press::Encoder(2, -12));
    pull(&mut w, &mut t, 0.2);
    assert!(w.shows("MEMORY 1: speed 84%"), "what it holds is on screen");
    w.step("memory-off", "tap its key again", Press::Control(Control::Sound(6)));
    assert_eq!(w.p.model.tape.speed, 1.0);
    w.step("stop-tape", "", Press::Control(Control::Stop));

    menu(&mut w, "Beat markers: 1 bar apart; finer");
    menu(&mut w, "Beat markers: 1/2 apart; finer");
    menu(&mut w, "On to the next beat marker");
    pull(&mut w, &mut t, 0.1);
    assert!(w.p.model.tape.live.head % 22_050.0 == 0.0, "{}", w.p.model.status);
    w.step("stop-again", "", Press::Control(Control::Stop));
    w.step("start-again", "<< goes to the start", Press::Control(Control::OctaveDown));
    pull(&mut w, &mut t, 0.1);

    menu(&mut w, "Lift the takes under the head on all tracks");
    menu(&mut w, "Drop all that is lifted merged onto track 2");
    assert!(w.p.model.status.starts_with("Merged 2"), "{}", w.p.model.status);
    w.step("stop-merged", "", Press::Control(Control::Stop));
    w.step("start-merged", "<< goes to the start", Press::Control(Control::OctaveDown));
    pull(&mut w, &mut t, 0.1);

    w.step("track-4", "T1-T4 pick a track", Press::Control(Control::T(3)));
    menu(&mut w, "Resample everything heard onto track 4");
    w.step("resample", "press PLAY", Press::Control(Control::Play));
    pull(&mut w, &mut t, 1.0);
    w.step("resampled", "STOP ends it", Press::Control(Control::Stop));
    pull(&mut w, &mut t, 0.3);
    assert_eq!(w.p.model.tape.tape.tracks[3].takes.len(), 1, "{}", w.p.model.status);

    w.step("synth", "SYNTH", Press::Control(Control::Mode(Mode::Synth)));
    w.step("lift-sound", "", Press::Control(Control::Lift));
    assert!(w.p.model.status.contains("DROP in TAPE mode"), "{}", w.p.model.status);
    w.step("tape-for-sound", "TAPE", Press::Control(Control::Mode(Mode::Tape)));
    w.step("drop-sound", "", Press::Control(Control::Drop));
    assert!(w.p.model.status.starts_with("Dropped the sound"), "{}", w.p.model.status);

    mixdowns(&mut w);
    side(&mut w, "side-b", "side A", 2, "Use mixdown 2 instead");
    side(&mut w, "record-b", "side B", 3, "Record mixdown 2");
    pull(&mut w, &mut t, 0.5);
    mixdowns(&mut w);
    side(&mut w, "complete", "T2", 1, "Stop recording mixdown 2");
    pull(&mut w, &mut t, 0.3);
    side(&mut w, "play-b", "T1", 0, "Play mixdown 2");
    assert!(w.p.model.mixdown.playing, "{}", w.p.model.status);
    w.finish();
}
