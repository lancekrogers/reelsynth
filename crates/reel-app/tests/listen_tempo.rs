use reel_app::listen::RATE;
use reel_app::listen_tempo;
use reel_core::click_sync::PULSE_LEVEL;

#[test]
fn the_tempo_files_carry_pulses_left_and_line_up_after_the_nudges() {
    let files = listen_tempo::render();
    let again = listen_tempo::render();
    assert_eq!(files.len(), 3);
    for (a, b) in files.iter().zip(&again) {
        let side = |s: usize| a.frames.iter().fold(0.0f32, |m, f| m.max(f[s].abs()));
        assert!(side(0) > 0.02 && side(0) < 1.0 && side(1) > 0.02 && side(1) < 1.0, "{}", a.file);
        assert!(a.frames == b.frames, "{} differs between two renders", a.file);
    }
    let pulses = |k: usize| {
        let f = &files[k].frames;
        (0..f.len()).filter(|i| f[*i][0] == PULSE_LEVEL && (*i == 0 || f[i - 1][0] != PULSE_LEVEL)).count()
    };
    assert_eq!((pulses(0), pulses(1)), (32, 63), "8 s at 118 BPM");
    let apart = |from: f32, to: f32| {
        let f = &files[2].frames[(from * RATE as f32) as usize..(to * RATE as f32) as usize];
        let (e, s) = f.iter().fold((0.0, 0.0), |(e, s), f| (e + (f[0] - f[1]).powi(2), s + f[0].powi(2)));
        e / s
    };
    assert!(apart(2.0, 4.0) > 0.5 && apart(9.0, 12.0) < 0.1, "{} then {}", apart(2.0, 4.0), apart(9.0, 12.0));
}
