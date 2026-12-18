use reel_app::listen;

#[test]
fn the_listening_set_sounds_stays_under_full_scale_and_renders_the_same_twice() {
    let a = listen::render();
    let b = listen::render();
    assert_eq!(a.len(), 12);
    for (x, y) in a.iter().zip(&b) {
        let peak = x.frames.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
        assert!(peak > 0.02, "{} is silent", x.file);
        assert!(peak < 1.0, "{} clips: {peak}", x.file);
        assert!(!x.what.is_empty());
        assert!(x.frames == y.frames, "{} differs between two renders", x.file);
    }
    let dry = &a.iter().find(|l| l.file == "fx_0_dry.wav").unwrap().frames;
    for l in a
        .iter()
        .filter(|l| l.file.starts_with("fx_") || l.file.starts_with("mod_"))
        .filter(|l| l.file != "fx_0_dry.wav")
    {
        assert!(l.frames != *dry, "{} sounds the same as the dry file", l.file);
    }
}
