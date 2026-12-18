use reel_app::listen::{Listen, RATE};
use reel_app::listen_drums;
use reel_dsp::analysis::rms;

fn level(files: &[Listen], name: &str, from: f32, to: f32) -> [f64; 2] {
    let f = &files.iter().find(|l| l.file == name).expect("the file").frames;
    let at = |t: f32| (t * RATE as f32) as usize;
    [0, 1].map(|c| rms(&f[at(from)..at(to)].iter().map(|f| f[c]).collect::<Vec<_>>()))
}

#[test]
fn the_drum_files_sound_stay_under_full_scale_and_render_the_same_twice() {
    let a = listen_drums::render();
    let b = listen_drums::render();
    assert_eq!(a.len(), 7);
    for (x, y) in a.iter().zip(&b) {
        let peak = x.frames.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
        assert!(peak > 0.05 && peak < 1.0, "{}: peak {peak}", x.file);
        assert!(x.frames == y.frames, "{} differs between two renders", x.file);
    }
}

#[test]
fn every_key_of_every_kit_is_heard_and_the_slices_do_what_their_names_say() {
    let files = listen_drums::render();
    for kit in ["tone_first_kit.wav", "tone_low_kit.wav", "tone_tin_kit.wav"] {
        for k in 0..24 {
            let at = 0.25 * k as f32;
            let [l, _] = level(&files, kit, at, at + 0.1);
            assert!(l > 0.002, "{kit}, key {k}: {l}");
        }
    }
    let pan = |i: usize| level(&files, "slice_pan_and_stack.wav", 0.5 * i as f32, 0.5 * i as f32 + 0.2);
    let [l, r] = pan(1);
    assert!((l / r - 1.0).abs() < 1e-3, "stacked: {l} {r}");
    assert!(pan(2)[1] < 1e-6 && pan(3)[0] < 1e-6, "{:?} {:?}", pan(2), pan(3));
    let name = "slice_fade_and_direction.wav";
    let start = |i: usize| level(&files, name, 0.5 * i as f32, 0.5 * i as f32 + 0.02)[0];
    assert!(start(2) < 0.3 * start(0), "faded in: {} {}", start(2), start(0));
}
