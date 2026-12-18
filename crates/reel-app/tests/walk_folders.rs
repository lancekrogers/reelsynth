//! A first-time user's walk: make a folder, copy a starting sound into it, load it, rename it,
//! and delete the sound and the folder, pressing only what the screen names, in both looks; then
//! the same jobs by tapping alone in a tall window, where the list covers the keys.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Skin, View};

fn retype(w: &mut Walk, name: &str, new: &str) {
    while !w.p.model.naming.as_ref().expect("a name is asked for").buf.is_empty() {
        w.p.model.act(Action::Type('\u{8}'));
    }
    let typed = new.chars().map(|c| egui::Event::Text(c.into())).collect();
    w.step(name, "Type the name", Press::Events(typed));
    w.step(&format!("{name}-done"), "Done", Press::Events(key(egui::Key::Enter, egui::Modifiers::NONE)));
}

fn turn_until(w: &mut Walk, encoder: usize, by: i32, hint: &str, shown: impl Fn(&Walk) -> bool) {
    for _ in 0..12 {
        if shown(w) {
            return;
        }
        w.step(&format!("turn-{encoder}"), hint, Press::Encoder(encoder, by));
    }
    panic!("never there: {:?}", View::of(&w.p.model).list);
}

fn place(w: &Walk) -> String {
    View::of(&w.p.model).list.expect("the list").rows[0].detail.clone()
}

#[test]
fn make_a_folder_fill_it_and_empty_it_again() {
    for &skin in Skin::ALL {
        let mut w = Walk::new(&format!("walk-folders-{}", skin.id()), FakeHost::with(lists()));
        w.p.model.settings.set("panel.skin", Some(skin.id()));
        w.step("look", "", Press::Events(vec![]));
        w.step("shift", "SHIFT", Press::Control(Control::Shift));
        assert!(w.coach().contains("1-8"), "{}", w.coach());
        w.step("open-list", "1 ", Press::Control(Control::Sound(0)));
        w.step("pick", "the sound", Press::Encoder(1, 1));
        let picked = View::of(&w.p.model).list.map(|l| l.rows[l.sel].label.clone()).unwrap();
        w.step("lift", "LIFT copies it", Press::Control(Control::Lift));
        w.step("shift-in-list", "SHIFT then T1 makes one", Press::Control(Control::Shift));
        w.step("new-folder", "T1 makes a new folder", Press::Control(Control::T(0)));
        retype(&mut w, "name-it", "Bells");
        assert!(place(&w).starts_with("Bells"), "{}", w.p.model.status);
        w.step("drop", "DROP puts", Press::Control(Control::Drop));
        assert!(w.tmp.files().iter().any(|f| f.contains("sounds/Bells/")), "{:?}", w.tmp.files());
        w.step("load", "key 1 loads", Press::Control(Control::Sound(0)));
        assert_eq!((w.p.model.sound().name.as_str(), w.p.model.overlay), (picked.as_str(), None));
        w.step("play", "", Press::Key(0));
        assert!(w.p.model.played);

        w.step("shift-again", "SHIFT", Press::Control(Control::Shift));
        w.step("open-again", "1 ", Press::Control(Control::Sound(0)));
        assert!(place(&w).starts_with("Bells"), "it opens where the sound came from");
        w.step("rename", "T3 names it", Press::Control(Control::T(2)));
        retype(&mut w, "new-name", "Small bell");
        assert_eq!(w.p.model.sound().name, "Small bell", "the key follows");
        w.step(
            "delete",
            if skin == Skin::Studio { "T4 delete sound" } else { "T4 deletes it" },
            Press::Control(Control::T(3)),
        );
        w.step("delete-again", "T4 again deletes it", Press::Control(Control::T(3)));
        assert!(!w.tmp.files().iter().any(|f| f.contains("sounds/Bells/")), "{}", w.p.model.status);
        w.step(
            "delete-folder",
            if skin == Skin::Studio { "T2 delete folder" } else { "delete folder" },
            Press::Control(Control::T(1)),
        );
        w.step("delete-folder-again", "T2 again deletes it", Press::Control(Control::T(1)));
        assert!(!w.tmp.dirs().sounds().join("Bells").exists(), "{}", w.p.model.status);
        assert!(place(&w).starts_with("Saved sounds"));
        turn_until(&mut w, 0, 1, "", |w| place(w).starts_with("FM"));
        assert!(View::of(&w.p.model).list.unwrap().rows.iter().any(|r| r.label == picked), "the starting one is there");
        w.step("close", "Close", Press::Control(Control::Menu));
        assert!(w.p.model.overlay.is_none());
        w.finish();
    }
}

#[test]
fn the_same_by_tapping_where_the_list_covers_the_keys() {
    let size = SIZES[2].1;
    for &skin in Skin::ALL {
        let tmp = TempDir::new("walk-folders-tap");
        let host = FakeHost::with(lists());
        let mut p = open(&tmp, &host);
        p.model.settings.set("panel.skin", Some(skin.id()));
        press(&mut p.model, Control::Shift);
        press(&mut p.model, Control::Sound(0));
        let dir = png_dir(&format!("walk-folders-{}", skin.id()));
        let mut n = 0;
        let mut tap = |p: &mut reel_app::ui::Panel, label: &str| {
            let (texts, l) = shot(p, size, vec![], None, "");
            assert!(texts.iter().any(|t| t.text == label), "{label} is on screen");
            let i = View::of(&p.model).list_keys.iter().position(|k| k.label == label).unwrap();
            let at = l.list_key_rects()[i];
            assert!(at.width() >= 44.0 && at.height() >= 44.0, "{label}: {at:?}");
            shot(p, size, click(at.center()), None, "");
            let (texts, _) = shot(p, size, vec![], dir.as_deref(), &format!("tap-{n:02}-{}", label.replace(' ', "-")));
            assert_fits(&texts, label);
            n += 1;
        };
        let typed = |p: &mut reel_app::ui::Panel, name: &str| {
            assert!(p.model.naming.is_some(), "{}", p.model.status);
            let old = p.model.naming.as_ref().unwrap().buf.chars().count();
            (0..old).for_each(|_| p.model.act(Action::Type('\u{8}')));
            name.chars().chain(['\n']).for_each(|c| p.model.act(Action::Type(c)));
        };
        tap(&mut p, "Copy");
        tap(&mut p, "New folder");
        typed(&mut p, "Bells");
        tap(&mut p, "Paste here");
        let held = || tmp.files().iter().filter(|f| f.contains("sounds/Bells/")).count();
        assert_eq!(held(), 1, "{}", p.model.status);
        tap(&mut p, "Name sound");
        typed(&mut p, "Small bell");
        tap(&mut p, "Delete sound");
        assert_eq!(held(), 1, "asked first");
        tap(&mut p, "Tap again to delete");
        assert_eq!(held(), 0, "{}", p.model.status);
        press(&mut p.model, Control::Shift);
        tap(&mut p, "Name folder");
        typed(&mut p, "Chimes");
        assert!(tmp.dirs().sounds().join("Chimes").is_dir());
        tap(&mut p, "Delete folder");
        tap(&mut p, "Tap again to delete");
        assert!(!tmp.dirs().sounds().join("Chimes").exists(), "{}", p.model.status);
        tap(&mut p, "Place >");
        tap(&mut p, "Load");
        assert!(p.model.overlay.is_none(), "{}", p.model.status);
    }
}
