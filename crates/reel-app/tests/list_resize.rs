//! A list after the window changes size: the highlighted row stays in view, and the rows fill the
//! sheet whatever its size was before.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, RowAction, Skin, View};
use reel_app::ui::{Panel, row_on_screen};

fn draw(p: &mut Panel, size: [f32; 2]) {
    reel_app::ui::render::render(size, 1.0, &[], |ui| p.show(ui));
}

/// The rows in view, and the highlighted one's height on screen over its full height.
fn view(p: &Panel) -> (usize, f32) {
    let list = View::of(&p.model).list.expect("a list");
    let l = p.layout.as_ref().unwrap();
    let scroll = p.input.list_scroll;
    let rows = (0..list.rows.len()).filter(|i| row_on_screen(l, &list, scroll, *i).is_some()).count();
    (rows, row_on_screen(l, &list, scroll, list.sel).map_or(0.0, |r| r.height() / l.row_height()))
}

#[test]
fn the_highlighted_row_stays_in_view_whatever_the_window_becomes() {
    for &skin in Skin::ALL {
        let tmp = TempDir::new("resize-sel");
        let host = FakeHost::with(lists());
        let mut p = open(&tmp, &host);
        p.model.settings.set("panel.skin", Some(skin.id()));
        press(&mut p.model, Control::Menu);
        let last = View::of(&p.model).list.unwrap().rows.len() as i32;
        for at in [last / 3, last / 3, last] {
            p.model.act(Action::Row(RowAction::Move(at)));
            for size in [[1280.0, 800.0], [800.0, 480.0], [400.0, 800.0], [1280.0, 520.0], [400.0, 800.0]] {
                draw(&mut p, size);
                let (_, shown) = view(&p);
                assert!(shown > 0.99, "{skin:?} {size:?}: {shown} of the highlighted row shows");
            }
        }
    }
}

#[test]
fn a_list_scrolled_by_hand_is_never_blank_after_the_window_grows() {
    for &skin in Skin::ALL {
        let tmp = TempDir::new("resize-grow");
        let host = FakeHost::with(lists());
        let mut p = open(&tmp, &host);
        p.model.settings.set("panel.skin", Some(skin.id()));
        press(&mut p.model, Control::Menu);
        draw(&mut p, [400.0, 500.0]);
        p.input.list_scroll = 1.0e6;
        draw(&mut p, [400.0, 500.0]);
        assert!(view(&p).0 > 2, "{skin:?}: scrolled past the end");
        let by_hand = p.input.list_scroll;
        draw(&mut p, [400.0, 500.0]);
        assert_eq!(p.input.list_scroll, by_hand, "a scroll by hand stays while the window does");
        draw(&mut p, [1280.0, 800.0]);
        assert!(view(&p).0 > 4, "{skin:?}: rows show after the window grew");
    }
}
