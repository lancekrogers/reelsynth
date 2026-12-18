mod bench;
mod common;
use bench::*;
use reel_app::panel::browser::{self, Item};
use reel_app::panel::{Action, Cmd, Control, Overlay, RowAction, View, run_cmd};
use reel_tape::RATE;

fn seek(b: &mut Bench, pos: f64) {
    reel_app::host::Host::tape(&b.host).unwrap().seek(pos);
    b.pull(0.05);
}

fn row(b: &mut Bench, label: &str) {
    let v = View::of(&b.m);
    let list = v.list.expect("a list is open");
    let i = list.rows.iter().position(|r| r.label.contains(label)).unwrap_or_else(|| panic!("no row {label:?}"));
    b.m.act(Action::Row(RowAction::Tap(i)));
}

fn chunks_on_disk(b: &Bench) -> Vec<(String, Vec<u8>)> {
    let dir = b.m.tape.tape.folder().unwrap().join("chunks");
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().to_string(), std::fs::read(e.path()).unwrap()))
        .collect();
    v.sort();
    v
}

#[test]
fn lift_all_region_lift_and_drop_back_on_their_tracks() {
    let mut b = tape_bench("te-lift-all");
    b.record(0, 0.5);
    b.press(Control::ToStart);
    b.record(1, 0.4);
    b.press(Control::ToStart);
    b.pull(0.05);
    let before = (b.takes(0), b.takes(1));
    seek(&mut b, 1000.0);
    b.shifted(Control::Lift);
    assert!(b.takes(0).is_empty() && b.takes(1).is_empty(), "{}", b.m.status);
    assert!(b.m.status.contains("on 2 tracks"), "{}", b.m.status);
    assert!(View::of(&b.m).tape.unwrap().lifted.contains("2 tracks"));
    assert_eq!(b.m.tape.undo_name().unwrap(), "Undo 3/3: lift on all tracks");
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Drop);
    assert_eq!((b.takes(0), b.takes(1)), before, "{}", b.m.status);
    assert!(b.m.status.contains("their own tracks"), "{}", b.m.status);

    let a = (RATE / 10) as f64;
    seek(&mut b, a);
    b.press(Control::Sound(0));
    seek(&mut b, 2.0 * a);
    b.press(Control::Sound(1));
    b.press(Control::Sound(2));
    b.press(Control::Stop);
    b.press(Control::T(0));
    b.press(Control::Lift);
    assert!(b.m.status.contains("between") || b.m.status.contains("loop's"), "{}", b.m.status);
    let t0 = b.takes(0);
    assert_eq!(t0.len(), 2, "cut at the loop points: {t0:?}");
    assert_eq!((t0[0].1, t0[1].0), (a as i64, 2 * a as i64));
    assert_eq!(b.m.tape.undo_name().unwrap(), "Undo 5/5: region lift on track 1");
    b.press(Control::Undo);
    b.press(Control::Undo);
    b.press(Control::Undo);
    b.press(Control::Undo);
    b.press(Control::Undo);
    assert!(b.takes(0).is_empty() && b.takes(1).is_empty());
    b.press(Control::Undo);
    assert!(b.m.status.contains("Nothing to undo") || b.m.status.contains("nothing to undo"), "{}", b.m.status);
    for _ in 0..5 {
        b.press(Control::Redo);
    }
    assert_eq!(b.takes(0), t0, "redo walks all the way back");
}

#[test]
fn an_overdub_is_announced_before_it_starts() {
    let mut b = tape_bench("te-overdub");
    b.press(Control::Rec);
    assert!(!b.m.status.contains("overdub"), "{}", b.m.status);
    b.press(Control::Stop);
    b.record(0, 0.3);
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Rec);
    assert!(b.m.status.contains("overdub"), "{}", b.m.status);
    assert!(reel_app::panel::coach_line(&b.m).contains("adds to what is there"));
    b.press(Control::T(1));
    b.press(Control::Stop);
    b.press(Control::Rec);
    assert!(!b.m.status.contains("overdub"), "an empty track: {}", b.m.status);
}

#[test]
fn tapping_a_lane_picks_the_track_and_moves_the_head() {
    let mut b = tape_bench("te-touch");
    b.record(0, 0.5);
    b.m.act(Action::TapeTouch { lane: 2, at: 0.0, first: true });
    assert_eq!(reel_app::panel::tape::track(&b.m), 2);
    b.pull(0.05);
    assert!(b.head() < 1.0, "{}", b.head());
    let at = 0.25 * RATE as f32 / (20.0 * RATE as f32);
    b.m.act(Action::TapeTouch { lane: 0, at, first: true });
    b.pull(0.05);
    assert!((b.head() - 0.25 * RATE as f64).abs() < 2.0, "{}", b.head());
    assert!(b.m.status.contains("track 1"), "{}", b.m.status);
    let v = View::of(&b.m).tape.unwrap();
    assert!(v.lanes[0].iter().any(|t| t.2), "the take under the head is marked");

    seek(&mut b, 30.0 * SR);
    b.m.act(Action::TapeTouch { lane: 1, at: 0.5, first: true });
    b.pull(0.05);
    let first = b.head();
    for _ in 0..3 {
        b.m.act(Action::TapeTouch { lane: 1, at: 0.5, first: false });
        b.pull(0.05);
    }
    assert!((b.head() - first).abs() < 2.0, "a finger held still keeps the head still: {first} then {}", b.head());
    assert!((first - 35.0 * SR).abs() < 2.0, "half way across a 20 s view starting at 25 s: {first}");
}

#[test]
fn the_browser_makes_loads_renames_styles_and_erases_tapes() {
    let mut b = tape_bench("te-browser");
    b.record(0, 0.4);
    let first = b.m.tape.id.clone().unwrap();
    run_cmd(&mut b.m, Cmd::Tapes);
    assert!(matches!(b.m.overlay, Some(Overlay::Tapes { .. })));
    assert_eq!(browser::listed(&b.m).len(), 1);

    let tracks = b.m.tape.tape.tracks.clone();
    let chunks = chunks_on_disk(&b);
    row(&mut b, "Worn");
    assert_eq!(b.m.tape.tape.style.name, "worn");
    assert_eq!(b.m.tape.tape.tracks, tracks, "a style leaves the takes alone");
    assert_eq!(chunks_on_disk(&b), chunks, "and the audio files");
    assert!(b.m.status.contains("unchanged"), "{}", b.m.status);

    row(&mut b, "Rename this tape");
    assert!(View::of(&b.m).typing);
    for _ in 0..10 {
        b.m.act(Action::Type('\u{8}'));
    }
    for c in "bass ideas\n".chars() {
        b.m.act(Action::Type(c));
    }
    assert_eq!(b.m.tape.tape.name, "bass ideas");
    assert!(!View::of(&b.m).typing);

    row(&mut b, "New empty tape");
    let second = b.m.tape.id.clone().unwrap();
    assert_ne!(second, first);
    assert!(b.m.tape.tape.tracks.iter().all(|t| t.takes.is_empty()));
    assert_eq!(browser::listed(&b.m).len(), 2);
    row(&mut b, "bass ideas");
    assert_eq!(b.m.tape.id.as_deref(), Some(first.as_str()));
    assert_eq!(b.m.tape.tape.tracks, tracks, "loaded back as it was");
    assert_eq!(b.m.tape.tape.style.name, "worn");
    let ms = b.m.tape.switch_ms.unwrap();
    assert!(b.m.status.starts_with("Loaded bass ideas in"), "{}", b.m.status);
    eprintln!("tape switch took {ms:.1} ms");
    assert!(ms < 500.0, "switching tapes took {ms} ms");
    assert!(b.head() > 0.3 * RATE as f64, "each tape keeps its head: {}", b.head());
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Play);
    let heard = b.pull(0.3);
    b.press(Control::Stop);
    assert!(peak(&heard) > 0.01, "the loaded tape plays");

    row(&mut b, "Erase this tape");
    assert!(b.m.tape.id.is_some(), "one tap only asks");
    assert!(View::of(&b.m).list.unwrap().rows.iter().any(|r| r.label.contains("Tap again to erase")));
    row(&mut b, "Erase bass ideas");
    assert!(b.m.tape.id.is_none(), "{}", b.m.status);
    assert_eq!(browser::listed(&b.m).len(), 1);
    assert!(!b.tmp.0.join("data/tapes").join(&first).exists());
    assert!(b.m.tape.tape.tracks.iter().all(|t| t.takes.is_empty()));
}

#[test]
fn the_browser_waits_while_a_recording_is_written() {
    let mut b = tape_bench("te-busy");
    b.record(0, 0.2);
    b.press(Control::Rec);
    b.press(Control::Play);
    b.pull(0.2);
    run_cmd(&mut b.m, Cmd::Tapes);
    let id = b.m.tape.id.clone();
    browser::run(&mut b.m, Item::New);
    assert!(b.m.status.contains("STOP"), "{}", b.m.status);
    assert_eq!(b.m.tape.id, id);
    browser::run(&mut b.m, Item::Erase);
    assert!(b.m.status.contains("STOP"), "{}", b.m.status);
    b.m.overlay = None;
    b.press(Control::Stop);
    b.settle();
    run_cmd(&mut b.m, Cmd::Tapes);
    browser::run(&mut b.m, Item::New);
    assert_ne!(b.m.tape.id, id, "{}", b.m.status);
    let (old, _) = reel_tape::Tape::open(&b.tmp.0.join("data/tapes").join(id.unwrap())).unwrap();
    assert_eq!(old.undo_steps().len(), 2, "both recordings were kept before the switch");
}

fn passes(b: &Bench) -> usize {
    let dir = b.m.tape.tape.folder().unwrap();
    std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("pass-")).count()
}

#[test]
fn edits_and_undo_wait_until_a_recording_is_stored() {
    let mut b = tape_bench("te-wait");
    b.record(0, 0.3);
    b.press(Control::ToStart);
    b.press(Control::Rec);
    b.pull(0.02);
    b.press(Control::Play);
    b.note(true);
    b.pull(0.3);
    b.note(false);
    b.press(Control::Stop);
    assert!(reel_app::panel::coach_line(&b.m).starts_with("Storing the recording on track 1"));
    let before = b.takes(0);
    b.press(Control::Lift);
    assert!(b.m.status.contains("still being stored"), "{}", b.m.status);
    b.press(Control::Undo);
    assert!(b.m.status.contains("wait"), "{}", b.m.status);
    assert_eq!(b.takes(0), before);
    b.settle();
    assert_eq!(b.m.tape.undo_name().unwrap(), "Undo 2/2: record track 1", "the recording is the last step");
    b.press(Control::Stop);
    b.press(Control::OctaveDown);
    b.pull(0.05);
    b.press(Control::Lift);
    assert!(b.takes(0).is_empty(), "{}", b.m.status);
}

#[test]
fn rec_during_the_count_in_cancels_it() {
    let mut b = tape_bench("te-count");
    run_cmd(&mut b.m, Cmd::CountIn);
    assert!(b.m.tape.count_in);
    b.press(Control::Rec);
    b.press(Control::Play);
    b.pull(0.5);
    b.press(Control::Rec);
    assert!(b.m.status.contains("Count-in cancelled"), "{}", b.m.status);
    b.note(true);
    b.pull(2.5);
    b.note(false);
    b.settle();
    assert!(b.m.tape.live.recording.is_none());
    assert!(b.takes(0).is_empty(), "nothing recorded after a cancelled count-in");
}

#[test]
fn turning_the_count_in_off_while_it_clicks_still_records() {
    let mut b = tape_bench("te-count-off");
    run_cmd(&mut b.m, Cmd::CountIn);
    b.press(Control::Rec);
    b.press(Control::Play);
    b.pull(0.3);
    run_cmd(&mut b.m, Cmd::CountIn);
    b.pull(2.0);
    assert_eq!(b.m.tape.live.recording, Some(0), "the count-in already started runs out");
    b.press(Control::Stop);
    b.settle();
}

#[test]
fn closing_the_output_while_recording_keeps_what_was_recorded() {
    let mut b = tape_bench("te-close");
    b.press(Control::Rec);
    b.pull(0.02);
    b.press(Control::Play);
    b.note(true);
    b.pull(0.4);
    reel_app::host::Host::close_output(&mut b.host);
    b.m.act(Action::Tick(b.now));
    assert_eq!(b.takes(0).len(), 1, "{}", b.m.status);
    assert!(b.m.status.starts_with("Track 1 recorded"), "{}", b.m.status);
    assert_eq!(passes(&b), 0, "stored and saved, so the pass file is gone");
    assert!(!b.m.tape.writing());
}

#[test]
fn a_recording_that_meets_the_tape_start_at_once_says_so() {
    let mut b = tape_bench("te-edge");
    b.press(Control::Rec);
    b.shifted(Control::Play);
    b.note(true);
    b.pull(0.1);
    b.note(false);
    b.settle();
    assert!(b.m.status.contains("already at its start"), "{}", b.m.status);
}

#[test]
fn a_failed_save_keeps_the_pass_for_the_next_start() {
    let mut b = tape_bench("te-save");
    b.record(0, 0.2);
    let folder = b.m.tape.tape.folder().unwrap().to_path_buf();
    let manifest = folder.join("tape.manifest");
    std::fs::remove_file(&manifest).unwrap();
    std::fs::create_dir_all(manifest.join("blocked")).unwrap();
    b.press(Control::ToStart);
    b.record(1, 0.3);
    assert!(b.m.status.contains("not saved") && b.m.status.contains("kept"), "{}", b.m.status);
    assert_eq!(passes(&b), 1, "the pass stays until a save succeeds");
    std::fs::remove_dir_all(&manifest).unwrap();
    reel_app::host::Host::close_output(&mut b.host);
    let (mut again, report) = reel_tape::Tape::open(&folder).unwrap();
    assert_eq!(report.passes.len(), 1);
    assert!(again.tracks[1].takes.is_empty());
    let got = again.recover(&report.passes[0]).unwrap();
    assert_eq!(got.map(|g| g.0), Some(1), "track 2 comes back on the next start");
    assert_eq!(again.tracks[1].takes.len(), 1);
}

#[test]
fn a_new_output_keeps_the_loop() {
    let mut b = tape_bench("te-loop-reopen");
    b.record(0, 1.0);
    seek(&mut b, 0.2 * SR);
    b.press(Control::Sound(0));
    seek(&mut b, 0.6 * SR);
    b.press(Control::Sound(1));
    b.press(Control::Sound(2));
    b.pull(0.05);
    let before = (b.m.tape.live.loop_in, b.m.tape.live.loop_out, b.m.tape.live.looping);
    assert!(before.2, "{}", b.m.status);
    reel_app::panel::settings_page::apply_output(&mut b.m);
    b.pull(0.1);
    let l = b.m.tape.live;
    assert_eq!((l.loop_in, l.loop_out, l.looping), before);
}

#[test]
fn stop_during_the_count_in_leaves_the_track_free_to_edit() {
    let mut b = tape_bench("te-count-stop");
    b.record(0, 0.3);
    run_cmd(&mut b.m, Cmd::CountIn);
    b.press(Control::ToStart);
    b.press(Control::Rec);
    b.press(Control::Play);
    b.pull(0.3);
    b.press(Control::Stop);
    b.settle();
    assert!(!b.m.tape.writing());
    b.press(Control::Split);
    assert!(!b.m.status.contains("stored"), "{}", b.m.status);
}

#[test]
fn lift_all_waits_while_any_track_is_being_stored() {
    let mut b = tape_bench("te-lift-all-wait");
    b.record(0, 0.3);
    b.press(Control::ToStart);
    b.press(Control::T(1));
    b.press(Control::Rec);
    b.pull(0.02);
    b.press(Control::Play);
    b.pull(0.3);
    b.press(Control::Stop);
    b.press(Control::T(0));
    b.shifted(Control::Lift);
    assert!(b.m.status.contains("still being stored"), "{}", b.m.status);
    assert_eq!(b.takes(0).len(), 1);
    b.settle();
}

#[test]
fn loading_a_tape_puts_back_a_recording_a_crash_cut_short() {
    let mut b = tape_bench("te-load-recover");
    b.record(0, 0.3);
    let first = b.m.tape.id.clone().unwrap();
    run_cmd(&mut b.m, Cmd::Tapes);
    browser::run(&mut b.m, Item::New);
    let folder = b.tmp.0.join("data/tapes").join(&first);
    let (mut t, _) = reel_tape::Tape::open(&folder).unwrap();
    let mut pass = reel_tape::pass::PassFile::create(&folder, 1, false).unwrap();
    pass.write(100, &[[0.5, 0.5]; 400]).unwrap();
    pass.sync().unwrap();
    drop(pass);
    t.save().unwrap();
    browser::run(&mut b.m, Item::Load(first));
    assert!(b.m.status.contains("Recovered"), "{}", b.m.status);
    assert_eq!(b.takes(1).len(), 1);
}
