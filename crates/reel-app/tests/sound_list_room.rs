//! The list of sounds in a low window of the studio look: whole rows for the place and at least
//! four sounds, with every key and encoder the list needs still in reach.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Skin, View};
use reel_app::ui::row_on_screen;

#[test]
fn a_low_studio_window_lists_the_place_and_four_sounds_whole_and_covers_no_key_it_needs() {
    let tmp = TempDir::new("list-room");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    p.model.settings.set("panel.skin", Some(Skin::Studio.id()));
    press(&mut p.model, Control::Shift);
    press(&mut p.model, Control::Sound(0));
    let dir = png_dir("list-room");
    let sounds = View::of(&p.model).list.unwrap().rows.len() - 2;
    assert!(sounds >= 6, "{sounds} sounds");
    for at in [0, 3, sounds - 1] {
        p.model.act(Action::Turn { encoder: 1, steps: -50 });
        p.model.act(Action::Turn { encoder: 1, steps: at as i32 });
        let (texts, l) = shot(&mut p, [800.0, 480.0], vec![], dir.as_deref(), &format!("at-{at}"));
        assert_fits(&texts, "the list in a low window");
        let list = View::of(&p.model).list.unwrap();
        let seen = |i: usize| row_on_screen(&l, &list, p.input.list_scroll, i);
        assert!(seen(0).is_some_and(|r| r.height() >= 44.0), "the place: {:?}", seen(0));
        let whole =
            (2..list.rows.len()).filter(|i| seen(*i).is_some_and(|r| r.height() >= l.row_height() - 0.5)).count();
        assert!(whole >= 4, "{whole} sounds show at {at}");
        assert!(seen(list.sel).unwrap().height() >= l.row_height() - 0.5, "the one highlighted is whole");
        let keys = l.t_keys.iter().chain(&l.sounds).chain(&l.encoders).chain([&l.shift, &l.menu, &l.help]);
        for r in keys.chain(&l.transport).chain([&l.coach, &l.keyboard]) {
            assert!(!l.sheet.intersects(*r), "{r:?} is under the list {:?}", l.sheet);
        }
    }
    let before = View::of(&p.model).list.unwrap().rows[0].detail.clone();
    let (_, l) = shot(&mut p, [800.0, 480.0], vec![], None, "");
    let list = View::of(&p.model).list.unwrap();
    let at = row_on_screen(&l, &list, p.input.list_scroll, 0).unwrap().center();
    shot(&mut p, [800.0, 480.0], click(at), None, "");
    let after = View::of(&p.model).list.unwrap().rows[0].detail.clone();
    assert_ne!(before, after, "a tap on the place goes to the next one");
}
