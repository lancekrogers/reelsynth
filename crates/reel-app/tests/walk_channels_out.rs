//! A first-time user's walk: an interface with ten outputs is plugged in; find the output, give
//! each track a pair of its own, see which pair is track 3, and go back, led by what the screen
//! says, in both looks.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::com::{Page, shown};
use reel_app::panel::{Control, Mode, Skin, outs, run_cmd};
use reel_core::outs::Layout;

#[test]
fn give_each_track_a_pair_of_its_own_and_come_back() {
    for &skin in Skin::ALL {
        let studio = skin == Skin::Studio;
        let mut l = lists();
        l.outputs.push(device("fake:desk", "Ten-out interface", "48000 Hz, 10 ch", 10));
        let mut w = Walk::new(&format!("walk-outs-{}", skin.id()), FakeHost::with(l));
        w.p.model.settings.set("panel.skin", Some(skin.id()));
        w.step("look", "", Press::Events(vec![]));
        if studio {
            w.step("menu", "MENU", Press::Control(Control::Menu));
            for _ in 0..12 {
                if !w.shows("System: keyboard") {
                    let at = w.layout.sheet.center();
                    w.step("scroll-menu", "MENU", Press::Events(drag(at, 160.0)));
                }
            }
            w.step("system", "System: keyboard", Press::Row("System: keyboard"));
        } else {
            w.step("shift", "SHIFT", Press::Control(Control::Shift));
            w.step("com", "OUT", Press::Control(Control::Output));
            w.step("system", "T1 system settings", Press::Control(Control::T(0)));
        }
        assert_eq!(shown(&w.p.model), Some(Page::System));
        w.step("find", "Blue picks a setting", Press::Encoder(0, 9));
        w.step("too-soon", "2, 8 or 10 channels", Press::Encoder(3, 1));
        assert!(w.shows("Choose the output by name"), "{}", w.p.model.status);
        let orange = click(w.layout.encoders[3].center());
        w.step("list", "a press lists all settings", Press::Events(orange));
        w.step("interface", "Ten-out interface", Press::Row("Ten-out interface"));
        w.step("use-it", "Tap Ten-out interface again", Press::Row("Ten-out interface"));
        w.step("close", "Close shuts settings", Press::Control(Control::Menu));
        assert_eq!(shown(&w.p.model), Some(Page::System), "back where the list was opened");
        w.step("eight", "2, 8 or 10 channels", Press::Encoder(3, 1));
        assert!(w.shows("5-6") && w.shows("T3"), "{:?}", w.texts);
        w.step("ten", "2, 8 or 10 channels", Press::Encoder(3, 1));
        assert!(w.shows("7-8") && w.shows("T3") && w.shows("main"), "{:?}", w.texts);
        assert_eq!(outs::laid(&w.p.model), Layout::MainAndTracks);
        w.step("two", "2, 8 or 10 channels", Press::Encoder(3, -2));
        assert_eq!(outs::laid(&w.p.model), Layout::Main);
        w.step("back", "T1 goes back", Press::Control(Control::T(0)));
        w.step("closed", "BACK closes", Press::Events(key(egui::Key::Escape, egui::Modifiers::NONE)));
        assert_eq!(shown(&w.p.model), None, "{}", w.p.model.status);
        run_cmd(&mut w.p.model, reel_app::panel::Cmd::Mode(Mode::Tape));
        w.finish();
    }
}
