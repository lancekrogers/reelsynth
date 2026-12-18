use reel_app::listen::{Listen, RATE};
use reel_app::listen_input;
use reel_dsp::analysis::{db, rms};

fn part(files: &[Listen], name: &str, from: f32, to: f32) -> Vec<f32> {
    let f = &files.iter().find(|l| l.file == name).expect("the file").frames;
    let at = |t: f32| (t * RATE as f32) as usize;
    f[at(from)..at(to)].iter().map(|f| f[0]).collect()
}

#[test]
fn the_input_files_sound_stay_under_full_scale_and_render_the_same_twice() {
    let a = listen_input::render();
    let b = listen_input::render();
    assert_eq!(a.len(), 7);
    for (x, y) in a.iter().zip(&b) {
        let peak = x.frames.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
        let left: Vec<f32> = x.frames.iter().map(|f| f[0]).collect();
        println!("{}: peak {peak:.2}, rms {:.1} dB", x.file, db(rms(&left)));
        assert!(peak > 0.05 && peak < 1.0, "{}: peak {peak}", x.file);
        assert!(x.frames == y.frames, "{} differs between two renders", x.file);
    }
}

#[test]
fn the_compressed_plucks_are_nearer_each_other_in_level() {
    let files = listen_input::render();
    let spread = |name: &str| {
        let [hard, soft] = [0.05, 0.55].map(|t| db(rms(&part(&files, name, t, t + 0.3))));
        hard - soft
    };
    let (before, after) = (spread("input_1_plucks.wav"), spread("processor_compressed.wav"));
    println!("hard over soft: {before:.1} dB fed, {after:.1} dB out");
    assert!(after < before - 3.0, "{before} to {after}");
}
