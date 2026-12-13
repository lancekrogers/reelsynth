use reel_dsp::Frame;
use reel_tape::*;

mod common;
use common::{Maker, TempDir, noise};

fn render(t: &Tape) -> Vec<Frame> {
    t.play(0.0, 90_000, |_| 1.0)
}

fn names(steps: &[Step]) -> Vec<&str> {
    steps.iter().map(|s| s.name.as_str()).collect()
}

fn undo_then_redo_is_sample_identical(m: &Maker) {
    let mut t = m.tape(60 * RATE as i64);
    let mut renders = vec![render(&t)];
    t.record(1, 0.0, &noise(40_000, 1), |_| 1.0, WriteModel::Resampled);
    renders.push(render(&t));
    t.record(1, 5000.5, &noise(10_000, 2), |_| 0.7, WriteModel::Resampled);
    renders.push(render(&t));
    t.lift(1, 20_000);
    renders.push(render(&t));
    t.drop_at(0, 50_000);
    renders.push(render(&t));
    t.split(0, 60_000);
    renders.push(render(&t));
    t.join(0, 50_000);
    renders.push(render(&t));
    t.erase(2);
    t.record(2, 100.0, &noise(5000, 3), |_| 1.0, WriteModel::Resampled);
    renders.push(render(&t));
    t.erase(2);
    renders.push(render(&t));
    let all = [
        "record track 2",
        "record track 2",
        "lift on track 2",
        "drop on track 1",
        "split on track 1",
        "join on track 1",
        "record track 3",
        "erase track 3",
    ];
    assert_eq!(names(t.undo_steps()), all);
    for k in (0..renders.len() - 1).rev() {
        assert!(t.undo());
        assert_eq!(render(&t), renders[k], "after undoing to state {k}");
    }
    assert!(!t.undo());
    assert_eq!(names(t.redo_steps()).into_iter().rev().collect::<Vec<_>>(), all);
    for (k, r) in renders.iter().enumerate().skip(1) {
        assert!(t.redo());
        assert_eq!(&render(&t), r, "after redoing to state {k}");
    }
    assert!(!t.redo());
}

fn a_change_after_undo_clears_redo_and_frees_its_audio(m: &Maker) {
    let mut t = m.tape(60 * RATE as i64);
    t.record(0, 0.0, &noise(10_000, 4), |_| 1.0, WriteModel::Resampled);
    t.record(0, 0.0, &noise(10_000, 5), |_| 1.0, WriteModel::Resampled);
    let overdub = t.tracks[0].takes[0].chunk;
    assert!(t.undo());
    assert_eq!(t.redo_steps().len(), 1);
    t.split(0, 300);
    assert!(t.redo_steps().is_empty());
    assert!(!t.redo());
    if t.folder().is_some() {
        assert_eq!(t.doomed(), &[overdub]);
        assert!(t.store().frames(overdub).is_ok(), "deleted before the manifest stopped naming it");
        t.save().unwrap();
    }
    assert!(t.store().frames(overdub).is_err(), "redo-only audio was kept");
}

fn depth_is_capped_at_sixty_four_oldest_first(m: &Maker) {
    let mut t = m.tape(60 * RATE as i64);
    t.record(0, 0.0, &noise(1000, 6), |_| 1.0, WriteModel::Resampled);
    for k in 1..=70 {
        assert!(t.split(0, k * 10));
    }
    assert_eq!(DEFAULT_MAX_STEPS, 64);
    assert_eq!(t.undo_steps().len(), 64);
    assert_eq!(t.undo_steps()[0].tracks[0].takes.len(), 7, "the record and six splits fell off");
    for _ in 0..64 {
        assert!(t.undo());
    }
    assert!(!t.undo());
    assert_eq!(t.tracks[0].takes.len(), 7);
    assert_eq!(t.redo_steps().len(), 64);
}

fn overdubs_keep_history_within_the_byte_cap(m: &Maker) {
    let mut t = m.tape(60 * RATE as i64);
    let pass = 44_100usize;
    let bytes = (pass * 8) as u64;
    t.set_history_caps(DEFAULT_MAX_STEPS, 3 * bytes);
    let mut created = Vec::new();
    for k in 0..10 {
        t.record(0, 0.0, &noise(pass, 10 + k), |_| 1.0, WriteModel::Resampled);
        created.push(t.tracks[0].takes[0].chunk);
        assert!(t.history_bytes() <= 3 * bytes, "pass {k}: {} bytes", t.history_bytes());
    }
    assert_eq!(t.history_bytes(), 3 * bytes);
    assert_eq!(t.undo_steps().len(), 3);
    t.save().ok();
    let kept = t.store().ids().unwrap();
    assert_eq!(kept, created[6..].to_vec(), "the live chunk and the three history chunks");
    if let Some(folder) = t.folder() {
        let files = std::fs::read_dir(folder.join("chunks")).unwrap().count();
        assert_eq!(files, 4);
    }
    let live = render(&t);
    for _ in 0..3 {
        assert!(t.undo());
    }
    assert_eq!(t.tracks[0].takes[0].chunk, created[6]);
    assert!(!t.undo());
    for _ in 0..3 {
        assert!(t.redo());
    }
    assert_eq!(render(&t), live);
}

fn a_step_larger_than_the_cap_is_dropped_and_the_tape_kept(m: &Maker) {
    let mut t = m.tape(60 * RATE as i64);
    t.set_history_caps(DEFAULT_MAX_STEPS, 1);
    t.record(0, 0.0, &noise(5000, 30), |_| 1.0, WriteModel::Resampled);
    assert_eq!(t.undo_steps().len(), 1, "the first record holds no audio in history");
    t.record(0, 0.0, &noise(5000, 31), |_| 1.0, WriteModel::Resampled);
    assert_eq!(t.history_bytes(), 0);
    assert!(t.undo_steps().is_empty());
    assert_eq!(t.tracks[0].takes.len(), 1);
    assert!(render(&t)[..5000].iter().all(|f| f[0] != 0.0));
    t.save().ok();
    assert_eq!(t.store().ids().unwrap(), vec![t.tracks[0].takes[0].chunk]);
}

fn a_chunk_shared_with_the_live_tape_survives_dropped_steps(m: &Maker) {
    let mut t = m.tape(60 * RATE as i64);
    t.set_history_caps(2, DEFAULT_MAX_BYTES);
    t.record(0, 0.0, &noise(20_000, 40), |_| 1.0, WriteModel::Resampled);
    let shared = t.tracks[0].takes[0].chunk;
    let before = render(&t);
    for p in [1000, 2000, 3000, 4000] {
        t.split(0, p);
    }
    t.lift(0, 500);
    t.drop_at(0, 0);
    t.save().ok();
    assert_eq!(t.undo_steps().len(), 2);
    assert!(t.store().frames(shared).is_ok());
    assert!(render(&t) == before, "render changed");
    let mut t = m.tape(60 * RATE as i64);
    t.set_history_caps(0, DEFAULT_MAX_BYTES);
    t.record(0, 0.0, &noise(5000, 41), |_| 1.0, WriteModel::Resampled);
    let only_live = t.tracks[0].takes[0].chunk;
    t.record(1, 0.0, &noise(5000, 42), |_| 1.0, WriteModel::Resampled);
    t.save().ok();
    assert!(t.undo_steps().is_empty());
    assert!(t.store().frames(only_live).is_ok(), "a chunk only the live tape uses was deleted");
}

fn a_replaced_lift_buffer_frees_its_audio(m: &Maker) {
    let mut t = m.tape(60 * RATE as i64);
    t.set_history_caps(1, DEFAULT_MAX_BYTES);
    t.record(0, 0.0, &noise(1000, 50), |_| 1.0, WriteModel::Resampled);
    let first = t.tracks[0].takes[0].chunk;
    t.lift(0, 10);
    t.record(1, 0.0, &noise(1000, 51), |_| 1.0, WriteModel::Resampled);
    assert!(t.store().frames(first).is_ok(), "still in the lift buffer");
    t.lift(1, 10);
    t.save().ok();
    assert!(t.store().frames(first).is_err());
    assert_eq!(t.lifted().map(|k| k.len), Some(1000));
}

on_both_stores!(
    undo_then_redo_is_sample_identical,
    a_change_after_undo_clears_redo_and_frees_its_audio,
    depth_is_capped_at_sixty_four_oldest_first,
    overdubs_keep_history_within_the_byte_cap,
    a_step_larger_than_the_cap_is_dropped_and_the_tape_kept,
    a_chunk_shared_with_the_live_tape_survives_dropped_steps,
    a_replaced_lift_buffer_frees_its_audio,
);

#[test]
fn nothing_to_undo_or_redo_on_a_new_tape() {
    let dir = TempDir::new("empty");
    let mut t = Tape::create(&dir.path().join("tape-1"), "e").unwrap();
    assert!(!t.undo() && !t.redo());
    assert!(!t.erase(0) && !t.lift(0, 0) && !t.split(0, 0) && !t.join(0, 0));
    assert_eq!(t.drop_at(0, 0), None);
    assert!(!t.lift(7, 0) && !t.erase(9));
    assert!(t.undo_steps().is_empty());
}
