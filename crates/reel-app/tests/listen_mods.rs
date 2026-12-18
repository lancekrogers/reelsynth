use reel_app::listen::{Listen, RATE};
use reel_app::listen_mods;
use reel_dsp::analysis::rms;

fn level(files: &[Listen], name: &str, from: f32, to: f32) -> [f64; 2] {
    let f = &files.iter().find(|l| l.file == name).expect("the file").frames;
    let at = |t: f32| (t * RATE as f32) as usize;
    [0, 1].map(|c| rms(&f[at(from)..at(to)].iter().map(|f| f[c]).collect::<Vec<_>>()))
}

#[test]
fn the_modulator_files_sound_stay_under_full_scale_and_render_the_same_twice() {
    let a = listen_mods::render();
    let b = listen_mods::render();
    assert_eq!(a.len(), 6);
    for (x, y) in a.iter().zip(&b) {
        let peak = x.frames.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
        assert!(peak > 0.05 && peak < 1.0, "{}: peak {peak}", x.file);
        assert!(x.frames == y.frames, "{} differs between two renders", x.file);
    }
}

#[test]
fn the_chords_duck_under_the_voice_and_the_controllers_pan_and_fade() {
    let files = listen_mods::render();
    let duck = |from, to| level(&files, "follow_voice_ducks_chords.wav", from, to)[0];
    let (spoken, between) = (duck(0.7, 0.85), duck(0.97, 1.02));
    assert!(spoken < 0.6 * between, "{spoken} while it speaks, {between} between");
    let name = "controllers_one_after_another.wav";
    let [l, r] = level(&files, name, 1.75, 1.85);
    assert!(l > 2.0 * r, "left first: {l} {r}");
    let [l, r] = level(&files, name, 2.82, 2.88);
    assert!(r > 4.0 * l, "then right: {l} {r}");
    let [_, r] = level(&files, name, 5.86, 5.9);
    assert!(r < 0.01, "faded out: {r}");
}
