//! The sampler's screen: the recording as one filled shape in the hardware layout (the studio
//! look keeps its peak bars), and in both looks a cursor where the newest note is playing, with
//! the same place along a bar at the top.

mod common;
use common::*;
use egui::Shape;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, RowAction, Source, View};
use reel_dsp::Frame;

const SIZE: [f32; 2] = [800.0, 480.0];

fn pcm16(frames: &[Frame], rate: u32) -> Vec<u8> {
    let data: Vec<u8> = frames.iter().flat_map(|f| f.map(|x| ((x * 32767.0) as i16).to_le_bytes())).flatten().collect();
    let mut b = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + data.len() as u32).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * 4).to_le_bytes());
    b.extend(4u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend((data.len() as u32).to_le_bytes());
    b.extend(data);
    b
}

/// A panel whose sound is a sampler holding a one-second swell, loaded from a WAV file the way
/// a user loads one: SHIFT then SAMPLE, then the file tapped twice.
fn with_recording(tmp: &TempDir, host: &FakeHost) -> reel_app::ui::Panel {
    let folder = tmp.0.join("my sounds");
    std::fs::create_dir_all(&folder).unwrap();
    let swell: Vec<Frame> = (0..48_000)
        .map(|i| {
            let x = 0.8 * (i as f32 / 48_000.0) * (i as f32 * 0.03).sin();
            [x, x]
        })
        .collect();
    std::fs::write(folder.join("swell.wav"), pcm16(&swell, 48_000)).unwrap();
    let mut p = open(tmp, host);
    let m = &mut p.model;
    m.settings.set("samples.folder", Some(folder.to_str().unwrap()));
    press(m, Control::Shift);
    press(m, Control::Sample);
    m.act(Action::Row(RowAction::Tap(2)));
    m.act(Action::Row(RowAction::Tap(2)));
    assert!(m.status.contains("Loaded"), "{}", m.status);
    assert!(View::of(m).wave.is_some_and(|w| !w.peaks.is_empty()), "the sampler screen shows the recording");
    p
}

/// Filled meshes and how many triangles each has.
#[cfg(not(feature = "release"))]
fn meshes(shapes: &[Shape]) -> Vec<usize> {
    shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Mesh(m) if !m.indices.is_empty() => Some(m.indices.len() / 3),
            _ => None,
        })
        .collect()
}

#[cfg(not(feature = "release"))]
#[test]
fn the_recording_is_drawn_as_one_filled_shape() {
    let tmp = TempDir::new("sampler-outline");
    let host = FakeHost::with(lists());
    let mut p = with_recording(&tmp, &host);
    let shapes = shapes_of(&mut p, SIZE);
    let columns = View::of(&p.model).wave.unwrap().peaks.len();
    assert!(
        meshes(&shapes).iter().any(|t| *t == 2 * (columns - 1)),
        "one filled shape across all {columns} columns: {:?}",
        meshes(&shapes)
    );
}

#[test]
fn a_cursor_follows_the_note_playing_through_the_recording() {
    let tmp = TempDir::new("sampler-head");
    let host = FakeHost::with(lists());
    let mut p = with_recording(&tmp, &host);
    assert_eq!(View::of(&p.model).wave.unwrap().head, None, "no note, no cursor");
    // The cursor: a narrow bar inside the picture, as tall as the recording.
    let cursors = |p: &mut reel_app::ui::Panel| -> Vec<f32> {
        let shapes = shapes_of(p, SIZE);
        let picture = p.layout.as_ref().unwrap().picture();
        shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Rect(r)
                    if r.fill.a() > 0
                        && r.rect.width() <= 6.0
                        && r.rect.height() > picture.height() * 0.5
                        && picture.contains(r.rect.center()) =>
                {
                    Some(r.rect.center().x)
                }
                _ => None,
            })
            .collect()
    };
    assert!(cursors(&mut p).is_empty(), "no cursor while nothing plays");

    p.model.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
    host.render(12_000);
    p.model.act(Action::Tick(p.model.now + 0.05));
    let first = View::of(&p.model).wave.unwrap().head.expect("a note plays: the cursor shows");
    assert!(first > 0.1 && first < 0.4, "a quarter second into a one-second recording: {first}");
    let at = cursors(&mut p);
    assert_eq!(at.len(), 1, "a cursor is drawn across the recording: {at:?}");
    if let Some(d) = png_dir("sampler") {
        let c = reel_app::ui::render::render([1280.0, 800.0], 1.0, &[], |ui| p.show(ui));
        c.write_png(&d.join("playing.png")).unwrap();
    }

    host.render(12_000);
    p.model.act(Action::Tick(p.model.now + 0.05));
    let later = View::of(&p.model).wave.unwrap().head.expect("still playing");
    assert!(later > first + 0.15, "the cursor moves on with the note: {first} then {later}");
    let moved = cursors(&mut p);
    assert!(moved.len() == 1 && moved[0] > at[0] + 10.0, "and is drawn further right: {at:?} then {moved:?}");

    p.model.act(Action::KeyUp { source: Source::Mouse });
    host.render(48_000);
    p.model.act(Action::Tick(p.model.now + 0.05));
    assert_eq!(View::of(&p.model).wave.unwrap().head, None, "the note has ended: the cursor goes");
}

#[cfg(not(feature = "release"))]
#[test]
fn the_studio_look_keeps_its_peak_bars() {
    let tmp = TempDir::new("sampler-studio");
    let host = FakeHost::with(lists());
    let mut p = with_recording(&tmp, &host);
    p.model.settings.set("panel.skin", Some("studio"));
    assert!(meshes(&shapes_of(&mut p, SIZE)).iter().all(|t| *t < 100), "no filled outline in the studio look");
}
