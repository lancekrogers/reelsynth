use reel_app::listen::RATE;
use reel_app::listen_tape;
use reel_dsp::analysis::rms;

#[test]
fn the_tape_files_sound_stay_under_full_scale_and_render_the_same_twice() {
    let a = listen_tape::render();
    let b = listen_tape::render();
    assert_eq!(a.len(), 3);
    for (x, y) in a.iter().zip(&b) {
        let peak = x.frames.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
        assert!(peak > 0.05 && peak < 1.0, "{}: peak {peak}", x.file);
        assert!(x.frames == y.frames, "{} differs between two renders", x.file);
    }
}

#[test]
fn the_files_do_what_their_names_say() {
    let files = listen_tape::render();
    let file = |name: &str| &files.iter().find(|l| l.file == name).expect("the file").frames;
    let chop = file("tape_chop.wav");
    let eighth = RATE as usize / 4;
    let at = 3 * RATE as usize + eighth;
    let same = (200..eighth - 200).filter(|k| (chop[at + k][0] - chop[at + eighth + k][0]).abs() < 1e-5).count();
    assert!(same > eighth * 9 / 10, "eighths repeat on the frame: {same} of {eighth}");
    let merged = file("tape_merge_drop.wav");
    let half = merged.len() - (4.5 * RATE as f64) as usize;
    let part = |from: usize| merged[from + 4000..from + 180_000].iter().map(|f| f[0]).collect::<Vec<f32>>();
    let (first, second) = (rms(&part(0)), rms(&part(half)));
    assert!((first / second - 1.0).abs() < 0.02, "{first} and {second}");
}
