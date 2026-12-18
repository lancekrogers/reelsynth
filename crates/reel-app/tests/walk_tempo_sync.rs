//! A first-time user's walk through beat match, click sync at both pulses, a nudge and back to
//! a whole output, led by what the screen says, in both looks.

#![cfg(not(feature = "release"))]

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Mode, Skin, Sync};
use reel_core::click_sync::PULSE_LEVEL;

fn pull(w: &mut Walk, now: &mut f64, secs: f64) -> usize {
    let mut left = (secs * 48_000.0) as usize;
    let (mut n, mut was) = (0, 0.0);
    while left > 0 {
        let k = left.min(1024);
        for f in w.host.render(k).as_chunks::<2>().0 {
            n += usize::from(f[0] == PULSE_LEVEL && was != PULSE_LEVEL);
            was = f[0];
        }
        left -= k;
        *now += k as f64 / 48_000.0;
        w.host.settle();
        w.p.model.act(Action::Tick(*now));
    }
    w.step("time-passes", "", Press::Events(vec![]));
    n
}

fn tap(w: &Walk, i: usize) -> Press {
    Press::Events(click(w.layout.encoders[i].center()))
}

#[test]
fn split_the_output_for_another_machine_and_make_it_whole_again() {
    for (skin, green) in [(Skin::Device, "ochre"), (Skin::Studio, "green")] {
        let mut w = Walk::new(&format!("walk-tempo-sync-{green}"), FakeHost::with(lists()));
        w.p.model.settings.set("panel.skin", Some(skin.id()));
        w.step("look", "", Press::Events(vec![]));
        let mut t = 0.0;
        w.step("tape-mode", "TAPE", Press::Control(Control::Mode(Mode::Tape)));
        w.step("tempo", "TEMPO", Press::Control(Control::Tempo));
        w.step("beat-match", "picks the sync", Press::Encoder(1, 1));
        assert!(w.p.model.tempo.sync == Sync::Beat && w.shows("beat match"), "{}", w.p.model.status);
        w.step("further", "picks the sync", Press::Encoder(1, 3));
        assert!(w.shows("Headphones off?") && !w.p.model.tempo.click());
        let press = tap(&w, 1);
        w.step("start", &format!("Tap the {green} encoder to split"), press);
        assert!(w.p.model.tempo.click(), "{}", w.p.model.status);
        assert!(w.shows("CLICK SYNC"));
        w.step("play", "PLAY", Press::Control(Control::Play));
        assert_eq!(pull(&mut w, &mut t, 1.0), 4);
        w.step("later", if skin == Skin::Device { "NUDGE" } else { "BEAT <" }, Press::Control(Control::OctaveDown));
        assert!(w.shows("21 ms back"), "{}", w.p.model.status);
        w.step("shift", "SHIFT", Press::Control(Control::Shift));
        w.step("sixteenths", "1/16", Press::Encoder(1, 1));
        if w.p.model.shift() {
            w.step("shift-off", "", Press::Control(Control::Shift));
        }
        assert!(w.p.model.tempo.sixteenths && w.shows("1/16"), "{}", w.p.model.status);
        assert!((7..=9).contains(&pull(&mut w, &mut t, 1.0)));
        w.step("elsewhere", "SYNTH", Press::Control(Control::Mode(Mode::Synth)));
        assert!(w.shows("CLICK SYNC"), "every screen says so");
        w.step("back-to-it", "TEMPO", Press::Control(Control::Tempo));
        let press = tap(&w, 1);
        w.step("leave", &format!("tap the {green} encoder"), press);
        assert!(!w.p.model.tempo.click() && w.p.model.status.contains("both sides"), "{}", w.p.model.status);
        assert_eq!(pull(&mut w, &mut t, 1.0), 0);
        w.finish();
    }
}
