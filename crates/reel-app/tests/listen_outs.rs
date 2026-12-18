use reel_app::listen::RATE;
use reel_app::listen_outs;

#[test]
fn the_ten_channel_files_hold_the_mix_and_each_track_apart_from_it() {
    let files = listen_outs::render();
    let again = listen_outs::render();
    assert_eq!(files.len(), 5);
    let loud = |k: usize, side: usize| files[k].frames.iter().fold(0.0f32, |m, f| m.max(f[side].abs()));
    for (k, (a, b)) in files.iter().zip(&again).enumerate() {
        assert!(loud(k, 0) > 0.02 && loud(k, 0) < 1.0 && loud(k, 1) < 1.0, "{}", a.file);
        assert!(a.frames == b.frames, "{} differs between two renders", a.file);
    }
    for k in 1..5 {
        assert!(files[k].frames != files[0].frames);
        let end = &files[k].frames[(9.5 * RATE as f32) as usize..];
        assert!(end.iter().flatten().all(|x| x.abs() < 0.02), "{} is braked with the rest", files[k].file);
    }
}
