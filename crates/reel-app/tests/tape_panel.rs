mod bench;
mod common;
use bench::*;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Mode, View};
use reel_tape::RATE;

#[test]
fn record_overdub_and_a_second_track_through_the_panel_play_back_as_the_tape_holds_them() {
    let mut b = tape_bench("tp-record");
    b.record(0, 0.5);
    assert!(b.m.status.starts_with("Track 1 recorded"), "{}", b.m.status);
    let first = b.takes(0);
    assert_eq!(first.len(), 1);
    assert!((first[0].1 - first[0].0 - RATE as i64 / 2).abs() < 3000, "{first:?}");
    b.press(Control::ToStart);
    b.record(0, 0.3);
    b.press(Control::ToStart);
    b.record(1, 0.4);
    assert_eq!(b.takes(1).len(), 1);
    let names: Vec<_> = b.m.tape.tape.undo_steps().iter().map(|s| s.name.clone()).collect();
    assert_eq!(names, ["record track 1", "record track 1", "record track 2"]);
    assert_eq!(b.m.tape.undo_name().unwrap(), "Undo 3/3: record track 2");

    b.pull(1.0);
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Play);
    let heard = b.pull(0.8);
    b.press(Control::Stop);
    let want = b.m.tape.tape.play(0.0, heard.len(), |_| 1.0);
    let at = heard.iter().position(|f| f[0] != 0.0).unwrap_or(0);
    let start = want.iter().position(|f| f[0] != 0.0).unwrap_or(0);
    let n = 20_000;
    let (e, s) = heard[at..at + n]
        .iter()
        .zip(&want[start..start + n])
        .fold((0.0f64, 0.0f64), |(e, s), (x, y)| (e + ((x[0] - y[0]) as f64).powi(2), s + (y[0] as f64).powi(2)));
    assert!(10.0 * (e / s).log10() < -90.0, "the panel plays back what the tape holds");
    assert!(peak(&heard) > 0.01);
}

#[test]
fn rec_arms_in_words_and_count_in_clicks_before_recording() {
    let mut b = Bench::new("tp-arm");
    b.press(Control::Mode(Mode::Tape));
    b.press(Control::Rec);
    assert!(b.m.status.contains("armed"), "{}", b.m.status);
    b.pull(0.05);
    assert!(View::of(&b.m).readout.contains("T1 armed"), "{}", View::of(&b.m).readout);
    assert!(View::of(&b.m).coach.contains("PLAY"), "{}", View::of(&b.m).coach);
    b.press(Control::Play);
    let clicks = b.pull(0.3);
    assert!(peak(&clicks) > 0.1, "the count-in is heard");
    assert!(View::of(&b.m).readout.contains("count-in"));
    assert!(b.m.tape.live.recording.is_none());
    b.pull(1.8);
    assert_eq!(b.m.tape.live.recording, Some(0), "recording starts after four beats at 120");
    b.press(Control::Stop);
    b.settle();
}

#[test]
fn recording_that_holds_nothing_says_why() {
    let mut b = tape_bench("tp-why");
    b.press(Control::Rec);
    b.pull(0.02);
    b.press(Control::Play);
    b.pull(0.3);
    b.press(Control::Stop);
    b.settle();
    assert!(b.m.status.contains("no key was played"), "{}", b.m.status);

    for _ in 0..50 {
        b.m.act(Action::Turn { encoder: 3, steps: -1 });
    }
    assert_eq!(b.m.tape.level, 0.0);
    b.press(Control::Rec);
    assert!(b.m.status.contains("record level is 0"), "{}", b.m.status);
    b.pull(0.02);
    b.press(Control::Play);
    b.note(true);
    b.pull(0.3);
    b.note(false);
    b.press(Control::Stop);
    b.settle();
    assert!(b.m.status.contains("record level is 0"), "{}", b.m.status);
    b.m.act(Action::Turn { encoder: 3, steps: 50 });

    reel_app::panel::run_cmd(&mut b.m, reel_app::panel::Cmd::RecStill);
    b.pull(0.2);
    b.press(Control::Stop);
    b.settle();
    assert!(b.m.status.contains("the tape did not move"), "{}", b.m.status);

    let near_end = b.m.tape.tape.capacity as f64 - 0.2 * SR;
    reel_app::host::Host::tape(&b.host).unwrap().seek(near_end);
    b.pull(0.05);
    b.press(Control::Rec);
    b.pull(0.02);
    b.press(Control::Play);
    b.note(true);
    b.pull(0.5);
    b.note(false);
    b.settle();
    assert!(b.m.status.contains("end of the tape"), "{}", b.m.status);
}

#[test]
fn without_an_output_or_a_data_folder_recording_says_why() {
    let host = FakeHost::default();
    let tmp = TempDir::new("tp-none");
    let mut m = open(&tmp, &host).model;
    press(&mut m, Control::Rec);
    assert!(m.status.contains("no sound output"), "{}", m.status);
    press(&mut m, Control::Play);
    assert!(m.status.contains("Cannot play the tape"), "{}", m.status);

    let host = FakeHost::with(lists());
    let mut m = reel_app::session::open(Box::new(host.clone()), None, 0.0);
    press(&mut m, Control::Rec);
    assert!(m.status.contains("no data folder"), "{}", m.status);
}

#[cfg(unix)]
#[test]
fn a_disk_error_while_recording_is_named() {
    use std::os::unix::fs::PermissionsExt;
    let mut b = tape_bench("tp-disk");
    b.press(Control::Rec);
    let folder = b.m.tape.tape.folder().unwrap().to_path_buf();
    let keep = std::fs::metadata(&folder).unwrap().permissions();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    b.pull(0.02);
    b.press(Control::Play);
    b.note(true);
    b.pull(0.2);
    b.note(false);
    b.press(Control::Stop);
    b.settle();
    std::fs::set_permissions(&folder, keep).unwrap();
    assert!(b.m.status.contains("was not recorded"), "{}", b.m.status);
    assert!(!b.m.tape.writing(), "a failed recording does not leave the track waiting");
    b.press(Control::Split);
    assert!(!b.m.status.contains("being stored"), "{}", b.m.status);
    b.press(Control::Undo);
    assert!(b.m.status.contains("Nothing to undo"), "{}", b.m.status);
}

#[test]
fn lift_drop_split_join_erase_undo_and_redo_from_the_panel() {
    let mut b = tape_bench("tp-edit");
    b.record(0, 0.5);
    let take = b.takes(0)[0];
    let mid = (take.0 + take.1) as f64 / 2.0;
    reel_app::host::Host::tape(&b.host).unwrap().seek(mid);
    b.pull(0.05);
    b.press(Control::Split);
    assert_eq!(b.takes(0).len(), 2, "{}", b.m.status);
    b.shifted(Control::Split);
    assert_eq!(b.takes(0).len(), 1, "{}", b.m.status);
    b.press(Control::Lift);
    assert!(b.takes(0).is_empty(), "{}", b.m.status);
    b.press(Control::T(2));
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Drop);
    assert_eq!(b.takes(2).len(), 1, "{}", b.m.status);
    b.pull(0.05);
    assert!((b.head() - (take.1 - take.0) as f64).abs() < 2.0, "the head moved to the drop's end");
    assert_eq!(b.m.tape.undo_name().unwrap(), "Undo 5/5: drop on track 3");
    reel_app::panel::run_cmd(&mut b.m, reel_app::panel::Cmd::TapeErase);
    b.press(Control::T(2));
    assert!(b.takes(2).is_empty(), "{}", b.m.status);
    b.press(Control::Undo);
    assert_eq!(b.takes(2).len(), 1);
    assert!(b.m.status.contains("erase track 3"), "{}", b.m.status);
    b.press(Control::Redo);
    assert!(b.takes(2).is_empty());
    b.press(Control::Undo);
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Play);
    let heard = b.pull(0.3);
    b.press(Control::Stop);
    assert!(peak(&heard) > 0.01, "the dropped take plays from track 3");
    let (tape, _) = reel_tape::Tape::open(b.m.tape.tape.folder().unwrap()).unwrap();
    assert_eq!(tape.tracks[2].takes.len(), 1, "edits are saved");
}

#[test]
fn loop_points_toggle_and_the_loop_of_a_take_repeat_the_tape() {
    let mut b = tape_bench("tp-loop");
    b.record(0, 1.0);
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Play);
    b.pull(0.2);
    b.press(Control::Sound(0));
    b.pull(0.3);
    b.press(Control::Sound(1));
    assert!(b.m.status.contains("key 3"), "{}", b.m.status);
    b.press(Control::Sound(2));
    b.pull(1.0);
    let (a, z) = (b.m.tape.live.loop_in.unwrap() as f64, b.m.tape.live.loop_out.unwrap() as f64);
    assert!(b.m.tape.live.looping);
    assert!((a..z).contains(&b.head()), "head {} stays in the loop {a}..{z}", b.head());
    assert!(View::of(&b.m).readout.contains("loop"), "{}", View::of(&b.m).readout);
    b.press(Control::Sound(3));
    assert!(b.m.status.contains("stays on"), "a tap latches break: {}", b.m.status);
    let quiet = b.pull(0.2);
    assert!(peak(&quiet[1000..]) < 1e-6);
    b.press(Control::Sound(3));
    b.shifted(Control::OctaveUp);
    b.pull(0.05);
    let (a2, z2) = (b.m.tape.live.loop_in.unwrap(), b.m.tape.live.loop_out.unwrap());
    assert_eq!(z2 - a2, (z - a) as i64, "a moved loop keeps its length");
    b.press(Control::Stop);
    b.shifted(Control::Sound(2));
    b.pull(0.05);
    let take = b.takes(0)[0];
    assert_eq!((b.m.tape.live.loop_in, b.m.tape.live.loop_out), (Some(take.0), Some(take.1)));
    press(&mut b.m, Control::Sound(5));
    assert!(b.m.status.contains("later"), "{}", b.m.status);
}

#[test]
fn rewind_forward_and_jumps() {
    let mut b = tape_bench("tp-wind");
    b.record(0, 0.5);
    let end = b.takes(0)[0].1 as f64;
    b.press(Control::OctaveDown);
    b.pull(0.3);
    assert!(b.head() < end - 1000.0, "a tap of << keeps rewinding");
    b.press(Control::Stop);
    b.press(Control::Stop);
    assert!(View::of(&b.m).coach.contains("<< goes to the start"));
    b.press(Control::OctaveUp);
    b.pull(0.05);
    assert!((b.head() - end).abs() < 1.0, "STOP then >> goes to the end of the last take: {}", b.head());
    b.m.act(Action::Press(Control::Stop));
    press(&mut b.m, Control::OctaveDown);
    b.m.act(Action::Release(Control::Stop));
    b.pull(0.05);
    assert_eq!(b.head(), 0.0, "STOP held with << goes to the start");
}

#[test]
fn speed_and_reverse_from_the_panel() {
    let mut b = tape_bench("tp-speed");
    b.record(0, 0.5);
    b.m.act(Action::Turn { encoder: 2, steps: -48 });
    assert!((b.m.tape.speed - 0.5).abs() < 1e-9, "48 plain steps is an octave: {}", b.m.tape.speed);
    b.m.act(Action::Press(Control::Shift));
    b.m.act(Action::Turn { encoder: 2, steps: 1 });
    b.m.act(Action::Release(Control::Shift));
    assert!((b.m.tape.speed - 0.667_42).abs() < 1e-4, "{}", b.m.tape.speed);
    assert!(View::of(&b.m).readout.contains("speed 67%"), "{}", View::of(&b.m).readout);
    b.press(Control::ToEnd);
    b.pull(0.05);
    let end = b.head();
    b.shifted(Control::Play);
    b.pull(0.3);
    assert!(b.head() < end - 0.18 * SR, "SHIFT then PLAY plays backwards at the speed set: {}", b.head());
    b.press(Control::Stop);
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Play);
    b.pull(0.3);
    let before = b.head();
    b.press(Control::Sound(4));
    assert!(b.m.status.contains("stays on"), "{}", b.m.status);
    b.pull(0.1);
    assert!(b.head() < before, "the reverse key runs the tape backwards: {} then {}", before, b.head());
    b.press(Control::Sound(4));
    b.pull(0.1);
    let after = b.head();
    b.pull(0.1);
    assert!(b.head() > after, "tapping it again plays forwards");
    b.press(Control::Stop);
}

#[test]
fn reels_still_recording_follows_the_blue_encoder_and_slide_stops_at_a_neighbour() {
    let mut b = tape_bench("tp-still");
    reel_app::panel::run_cmd(&mut b.m, reel_app::panel::Cmd::RecStill);
    b.note(true);
    b.pull(0.05);
    for _ in 0..10 {
        b.m.act(Action::Turn { encoder: 0, steps: 1 });
        b.pull(0.05);
    }
    b.pull(0.3);
    b.note(false);
    b.press(Control::Stop);
    b.settle();
    let t = b.takes(0);
    assert_eq!(t.len(), 1, "{}", b.m.status);
    let step = 20.0 * SR / 100.0;
    assert!(((t[0].1 - t[0].0) as f64 - 10.0 * step).abs() < 4000.0, "{t:?}");

    b.press(Control::ToEnd);
    b.pull(0.05);
    b.m.act(Action::Turn { encoder: 0, steps: 20 });
    b.pull(0.3);
    b.record(0, 0.3);
    let both = b.takes(0);
    assert_eq!(both.len(), 2);
    reel_app::host::Host::tape(&b.host).unwrap().seek(both[1].0 as f64 + 10.0);
    b.pull(0.05);
    b.m.act(Action::Press(Control::Shift));
    b.m.act(Action::Turn { encoder: 0, steps: -100 });
    b.m.act(Action::Release(Control::Shift));
    let slid = b.takes(0);
    assert_eq!(slid[1].0, slid[0].1, "the slide stops at the take before: {slid:?}");
    assert!(b.m.status.contains("Slid"), "{}", b.m.status);
}

#[test]
fn a_new_output_keeps_the_tape() {
    let mut b = tape_bench("tp-reopen");
    b.record(0, 0.4);
    reel_app::panel::settings_page::apply_output(&mut b.m);
    b.pull(0.05);
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Play);
    let heard = b.pull(0.4);
    assert!(peak(&heard) > 0.01, "the tape plays through the reopened output");
}

#[test]
fn a_recording_cut_short_by_a_crash_comes_back_on_the_next_start() {
    let mut b = tape_bench("tp-crash");
    b.press(Control::Rec);
    b.pull(0.02);
    b.press(Control::Play);
    b.note(true);
    b.pull(0.6);
    b.m.save_now();
    reel_app::host::Host::close_output(&mut b.host.clone());
    let host = FakeHost::with(lists());
    let again = open(&b.tmp, &host).model;
    assert!(again.status.contains("Recovered"), "{}", again.status);
    assert_eq!(again.tape.tape.tracks[0].takes.len(), 1);
}

#[test]
fn speed_runs_from_a_quarter_to_four_times_and_shift_steps_through_the_named_speeds() {
    let mut b = tape_bench("tp-speed-range");
    b.m.act(Action::Turn { encoder: 2, steps: -500 });
    assert!((b.m.tape.speed - 0.25).abs() < 1e-9, "slowest is 25 %: {}", b.m.tape.speed);
    b.m.act(Action::Turn { encoder: 2, steps: -1 });
    assert!(b.m.status.contains("slowest"), "{}", b.m.status);
    b.m.act(Action::Turn { encoder: 2, steps: 500 });
    assert!((b.m.tape.speed - 4.0).abs() < 1e-9, "fastest is 400 %: {}", b.m.tape.speed);
    b.m.act(Action::Turn { encoder: 2, steps: -96 });
    assert!((b.m.tape.speed - 1.0).abs() < 1e-9, "48 steps an octave, a quarter semitone a step: {}", b.m.tape.speed);
    b.m.act(Action::Turn { encoder: 2, steps: -500 });
    let mut seen = vec![b.m.tape.speed];
    b.m.act(Action::Press(Control::Shift));
    for _ in 0..12 {
        b.m.act(Action::Turn { encoder: 2, steps: 1 });
        if (b.m.tape.speed - seen[seen.len() - 1]).abs() > 1e-9 {
            seen.push(b.m.tape.speed);
        }
    }
    b.m.act(Action::Release(Control::Shift));
    let pct: Vec<String> = seen.iter().map(|s| format!("{:.1}", s * 100.0)).collect();
    assert_eq!(pct, ["25.0", "50.0", "66.7", "74.9", "100.0", "133.5", "149.8", "200.0", "400.0"]);
}
