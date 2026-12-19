#[macro_use]
mod common;

use common::{Maker, noise};
use reel_tape::*;

fn three_tracks(m: &Maker) -> Tape {
    let mut t = m.tape(10 * RATE as i64);
    t.record(0, 1000.0, &noise(20_000, 1), |_| 1.0, WriteModel::Resampled);
    t.record(1, 5000.0, &noise(10_000, 2), |_| 1.0, WriteModel::Resampled);
    t.record(3, 0.0, &noise(30_000, 3), |_| 1.0, WriteModel::Resampled);
    t
}

fn tracks_at(t: &Tape, from: i64, n: usize) -> Vec<[Frame; 4]> {
    (0..n).map(|k| std::array::from_fn(|tr| t.frame_at(tr, from + k as i64))).collect()
}

type Frame = reel_dsp::Frame;

fn lift_all_keeps_the_takes_in_place_relative_to_each_other(m: &Maker) {
    let mut t = three_tracks(m);
    let before = tracks_at(&t, 0, 40_000);
    assert_eq!(t.lift_all(8000), 3);
    assert!((0..4).all(|k| t.tracks[k].takes.is_empty()));
    let l = t.lifted().unwrap();
    assert_eq!((l.len, l.tracks()), (30_000, vec![0, 1, 3]));
    assert_eq!(t.undo_steps().last().unwrap().name, "lift on all tracks");
    assert_eq!(t.drop_at(2, 0), Some(30_000), "a buffer from several tracks goes back onto its own tracks");
    assert_eq!(tracks_at(&t, 0, 40_000), before, "dropped where it was, sample-exact");
    assert_eq!(t.undo_steps().last().unwrap().name, "drop on all tracks");
    assert_eq!(t.lift_all(35_000), 0, "nothing under the head");
}

fn region_lift_cuts_at_the_points_and_drops_back_exactly(m: &Maker) {
    let mut t = three_tracks(m);
    let before = tracks_at(&t, 0, 40_000);
    assert!(t.lift_region(&[0], 6000, 9000));
    assert_eq!(t.undo_steps().last().unwrap().name, "region lift on track 1");
    let tr = &t.tracks[0].takes;
    assert_eq!((tr[0].end(), tr[1].start), (6000, 9000));
    assert_eq!(t.lifted().unwrap().len, 3000);
    assert_eq!(t.drop_at(0, 6000), Some(9000));
    assert_eq!(tracks_at(&t, 0, 40_000), before);
    assert!(t.lift_region(&[0, 1, 2, 3], 6000, 9000));
    assert_eq!(t.undo_steps().last().unwrap().name, "region lift on all tracks");
    assert_eq!(t.lifted().unwrap().tracks(), [0, 1, 3]);
    assert_eq!(t.drop_at(0, 6000), Some(9000));
    assert_eq!(tracks_at(&t, 0, 40_000), before);
    assert!(!t.lift_region(&[2], 6000, 9000), "an empty region lifts nothing");
    assert!(!t.lift_region(&[0], 9000, 9000));
}

fn a_single_track_buffer_drops_onto_the_chosen_track_and_again_after_it(m: &Maker) {
    let mut t = three_tracks(m);
    let src: Vec<Frame> = (0..20_000).map(|k| t.frame_at(0, 1000 + k)).collect();
    assert!(t.lift(0, 1500));
    assert_eq!(t.drop_at(2, 50_000), Some(70_000));
    assert_eq!(t.drop_at(2, 70_000), Some(90_000));
    let got: Vec<Frame> = (0..20_000).map(|k| t.frame_at(2, 70_000 + k)).collect();
    assert_eq!(got, src);
    assert_eq!(t.undo_steps().last().unwrap().name, "drop on track 3");
}

fn a_lift_buffer_of_several_tracks_is_saved_and_loaded(m: &Maker) {
    let mut t = three_tracks(m);
    t.lift_all(8000);
    let Some(folder) = t.folder().map(|p| p.to_path_buf()) else { return };
    t.save().unwrap();
    let (back, report) = Tape::open(&folder).unwrap();
    assert!(report.problems.is_empty() && report.missing.is_empty(), "{report:?}");
    assert_eq!(back.lifted(), t.lifted());
}

fn a_merge_drop_sums_the_parts_and_what_is_there_into_one_take(m: &Maker) {
    let mut t = three_tracks(m);
    let before = tracks_at(&t, 0, 40_000);
    assert!(t.lift_region(&[0, 1, 2, 3], 4000, 12_000));
    t.record(2, 22_000.0, &noise(3000, 8), |_| 1.0, WriteModel::Resampled);
    let under = tracks_at(&t, 20_000, 8000);
    let steps = t.history_len();
    assert_eq!(t.merge_drop_at(2, 20_000).unwrap(), Some(28_000));
    assert_eq!(t.history_len(), steps + 1);
    assert_eq!(t.undo_steps().last().unwrap().name, "merge drop on track 3");
    let takes = &t.tracks[2].takes;
    assert_eq!((takes.len(), takes[0].start, takes[0].end()), (1, 20_000, 28_000));
    for k in (0..8000).step_by(7) {
        let parts = &before[4000 + k];
        let got = t.frame_at(2, 20_000 + k as i64);
        for c in 0..2 {
            let want = under[k][2][c] + parts[0][c] + parts[1][c] + parts[3][c];
            assert!((got[c] - want).abs() < 1e-6, "frame {k}: {} for {want}", got[c]);
        }
    }
    assert_eq!(t.merge_drop_at(1, 28_000).unwrap(), Some(36_000), "what was lifted stays for another drop");
    assert!(t.undo() && t.undo());
    assert_eq!(tracks_at(&t, 20_000, 8000), under);
}

fn a_merge_drop_stops_at_the_tapes_end_and_needs_something_lifted(m: &Maker) {
    let mut t = three_tracks(m);
    assert_eq!(t.merge_drop_at(0, 0).unwrap(), None);
    t.lift_all(8000);
    assert_eq!(t.merge_drop_at(0, t.capacity - 5000).unwrap(), Some(t.capacity));
    assert_eq!(t.merge_drop_at(0, t.capacity).unwrap(), None);
}

#[test]
fn a_merge_drop_that_cannot_be_stored_or_read_changes_nothing() {
    let m = Maker::disk();
    let mut t = three_tracks(&m);
    t.lift_all(8000);
    t.record(0, 0.0, &noise(5000, 9), |_| 1.0, WriteModel::Resampled);
    t.save().unwrap();
    let chunks = t.folder().unwrap().join("chunks");
    let (tracks, steps, held) = (t.tracks.clone(), t.history_len(), t.lifted().cloned());
    let same = |t: &Tape| t.tracks == tracks && t.history_len() == steps && t.lifted() == held.as_ref();
    // Windows does not let a folder in use be moved.
    if cfg!(not(windows)) {
        let away = chunks.with_extension("away");
        std::fs::rename(&chunks, &away).unwrap();
        assert!(t.merge_drop_at(0, 1000).is_err(), "nowhere to store it");
        assert!(same(&t));
        std::fs::rename(&away, &chunks).unwrap();
    }
    let lost = held.as_ref().unwrap().parts[1].take.chunk;
    let file = chunks.join(format!("{}.chunk", lost.0));
    let bytes = std::fs::read(&file).unwrap();
    let folder = t.folder().unwrap().to_path_buf();
    drop(t);
    std::fs::write(&file, &bytes[..bytes.len() / 2]).unwrap();
    let (mut t, _) = Tape::open(&folder).unwrap();
    assert!(t.merge_drop_at(0, 1000).is_err(), "a part that cannot be read whole is not dropped as silence");
    assert!(t.lifted_sum(usize::MAX).is_err());
    assert!(same(&t));
    std::fs::write(&file, &bytes).unwrap();
    let (mut t, _) = Tape::open(&folder).unwrap();
    assert!(t.merge_drop_at(0, 1000).unwrap().is_some());
    drop(t);
    let (mut t, report) = Tape::open(&folder).unwrap();
    assert!(same(&t), "closed before the tape was saved: as it was");
    assert_eq!(t.remove_unused(&report).unwrap().0, 1, "the unfinished drop's audio is cleared");
    assert!(t.merge_drop_at(0, 1000).unwrap().is_some());
    t.save().unwrap();
    let (back, report) = Tape::open(&folder).unwrap();
    assert!(report.problems.is_empty() && report.missing.is_empty());
    assert_eq!(back.tracks, t.tracks);
}

fn what_is_held_drops_like_a_take(m: &Maker) {
    let mut t = three_tracks(m);
    let frames = noise(4000, 11);
    t.hold(1, &frames).unwrap();
    assert_eq!(t.lifted_sum(usize::MAX).unwrap().unwrap(), frames);
    assert_eq!(t.lifted_sum(100).unwrap().unwrap().len(), 100);
    assert_eq!(t.drop_at(2, 0), Some(4000));
    let got: Vec<Frame> = (0..4000).map(|p| t.frame_at(2, p)).collect();
    assert_eq!(got, frames);
}

on_both_stores!(
    a_merge_drop_sums_the_parts_and_what_is_there_into_one_take,
    a_merge_drop_stops_at_the_tapes_end_and_needs_something_lifted,
    what_is_held_drops_like_a_take,
    lift_all_keeps_the_takes_in_place_relative_to_each_other,
    region_lift_cuts_at_the_points_and_drops_back_exactly,
    a_single_track_buffer_drops_onto_the_chosen_track_and_again_after_it,
    a_lift_buffer_of_several_tracks_is_saved_and_loaded,
);
