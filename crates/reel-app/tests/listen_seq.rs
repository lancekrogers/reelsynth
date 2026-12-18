use reel_app::listen_seq;

fn peak(frames: &[[f32; 2]]) -> f32 {
    frames.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()))
}

#[test]
fn the_sequencer_files_sound_stay_under_full_scale_and_render_the_same_twice() {
    let a = listen_seq::render();
    let b = listen_seq::render();
    assert_eq!(a.len(), 9);
    for (x, y) in a.iter().zip(&b) {
        let p = peak(&x.frames);
        assert!(p > 0.02 && p < 1.0, "{}: peak {p}", x.file);
        assert!(x.frames == y.frames, "{} differs between two renders", x.file);
    }
}

#[test]
fn held_notes_sound_until_cleared_and_then_end() {
    let files = listen_seq::render();
    let at = |name: &str, from: f32, to: f32| {
        let f = &files.iter().find(|l| l.file == name).expect("the file").frames;
        let r = listen_seq_rate();
        peak(&f[(from * r) as usize..(to * r) as usize])
    };
    assert!(at("seq_latch_drone.wav", 4.5, 5.0) > 0.01, "the chord is still on long after its keys went up");
    let tail = at("seq_latch_drone.wav", 9.5, 10.0);
    assert!(tail < 0.2 * at("seq_latch_drone.wav", 6.0, 7.0), "and fades once cleared: {tail}");
    assert!(at("seq_arp_swung_and_held.wav", 11.0, 12.0) > 0.01, "the tapped chord plays on by itself");
}

fn listen_seq_rate() -> f32 {
    reel_app::listen::RATE as f32
}

#[test]
fn the_still_container_falls_silent_and_the_open_one_empties() {
    let files = listen_seq::render();
    let at = |name: &str, from: f32, to: f32| {
        let f = &files.iter().find(|l| l.file == name).expect("the file").frames;
        let r = listen_seq_rate();
        peak(&f[(from * r) as usize..(to * r) as usize])
    };
    let (first, last) = (at("seq_bounce_still.wav", 0.0, 4.0), at("seq_bounce_still.wav", 9.5, 10.5));
    assert!(last < 0.3 * first, "at rest: {last} against {first}");
    let (full, gone) = (at("seq_bounce_four_notes.wav", 8.0, 10.0), at("seq_bounce_four_notes.wav", 14.0, 15.0));
    assert!(gone < 0.3 * full, "all out: {gone} against {full}");
}
