//! The sound path on every size of display in both looks: what is at zero is named in the warning
//! colour in words large enough to read, and when nothing is, a short summary is.

mod common;
use common::*;
use egui::{Color32, Shape};
use reel_app::host::FakeHost;
use reel_app::panel::{Control, Mode, Skin, View};
use reel_app::ui::Panel;

const WARN: Color32 = Color32::from_rgb(236, 98, 84);

fn path(tmp: &TempDir, host: &FakeHost, skin: Skin, change: impl Fn(&mut reel_app::panel::Model)) -> Panel {
    let mut p = open(tmp, host);
    p.model.settings.set("panel.skin", Some(skin.id()));
    change(&mut p.model);
    press(&mut p.model, Control::Shift);
    press(&mut p.model, Control::Mode(Mode::Mixer));
    assert!(View::of(&p.model).mixer.unwrap().path.is_some(), "{}", p.model.status);
    p
}

/// The words in the display's picture, and whether each is in the warning colour.
fn words(p: &mut Panel, size: [f32; 2]) -> Vec<(String, bool)> {
    let shapes = shapes_of(p, size);
    let display = p.layout.as_ref().unwrap().display;
    let mut out = Vec::new();
    for s in shapes {
        let Shape::Text(t) = s else { continue };
        if display.contains_rect(t.visual_bounding_rect()) {
            let warned = t.galley.job.sections.iter().all(|s| s.format.color == WARN);
            out.push((t.galley.text().to_string(), warned));
        }
    }
    out
}

fn each(name: &str, host: &FakeHost, change: impl Fn(&mut reel_app::panel::Model), check: impl Fn(&[(String, bool)])) {
    for &skin in Skin::ALL {
        let dir = png_dir(&format!("path-{}", skin.id()));
        let tmp = TempDir::new("path");
        let mut p = path(&tmp, host, skin, &change);
        for (size_name, size) in SIZES {
            let (texts, _) = shot(&mut p, size, vec![], dir.as_deref(), &format!("{name}-{size_name}"));
            assert_fits(&texts, &format!("{name} {size_name} {}", skin.id()));
            check(&words(&mut p, size));
        }
    }
}

#[test]
fn a_clear_path_is_a_short_summary() {
    each(
        "clear",
        &FakeHost::with(lists()),
        |_| {},
        |said| {
            for part in ["every level lets sound through", "tracks 80 80 80 80", "volume 80"] {
                assert!(said.iter().any(|(t, _)| t.contains(part)), "{part}: {said:?}");
            }
            assert!(!said.iter().any(|(_, warned)| *warned), "{said:?}");
        },
    );
}

#[test]
fn a_level_at_zero_is_named_in_the_warning_colour_and_nothing_else_is() {
    let change = |m: &mut reel_app::panel::Model| {
        m.mixer.mix.tracks[0].mute = true;
        m.mixer.mix.tracks[2].mute = true;
        m.mixer.mix.tracks[3].level = 0.0;
    };
    each("tracks", &FakeHost::with(lists()), change, |said| {
        let warned: Vec<&str> = said.iter().filter(|w| w.1).map(|w| w.0.as_str()).collect();
        assert_eq!(warned, ["tracks 1 3 muted", "track 4 at 0"]);
    });
}

#[test]
fn with_everything_at_zero_every_level_is_still_named_whole() {
    let change = |m: &mut reel_app::panel::Model| {
        m.sounds.synth.edit(|s| s.play.volume = 0.0);
        m.tape.level = 0.0;
        let mix = &mut m.mixer.mix;
        (mix.out.left, mix.out.right, mix.volume) = (0.0, 0.0, 0.0);
        for (t, track) in mix.tracks.iter_mut().enumerate() {
            (track.mute, track.level) = (t % 2 == 0, 0.0);
        }
    };
    each("all", &FakeHost::with(Default::default()), change, |said| {
        let warned: Vec<&str> = said.iter().filter(|w| w.1 && w.0 != "no output").map(|w| w.0.as_str()).collect();
        let all = [
            "keys at 0",
            "record level at 0",
            "tracks 1 3 muted",
            "tracks 2 4 at 0",
            "master out at 0",
            "volume at 0",
            "no sound output",
        ];
        assert_eq!(warned, all);
    });
}
