//! Merge drop, resampling onto a track, a sound kept on tape and what is lifted bounced into a
//! sampler, each with its failures.

mod bench;
mod common;
use bench::*;
use reel_app::panel::{Action, Cmd, Control, Light, Mode, View, mixdown, run_cmd};
use reel_core::preset::to_text;
use reel_dsp::{Frame, Kind};
use reel_tape::RATE;

fn four_tracks(tag: &str) -> Bench {
    let mut b = tape_bench(tag);
    for t in 0..4 {
        b.press(Control::ToStart);
        b.pull(0.05);
        b.record(t, 0.3 + 0.1 * t as f64);
    }
    b.press(Control::T(1));
    b.press(Control::ToStart);
    b.pull(0.05);
    b
}

fn sum_at(b: &Bench, pos: i64) -> Frame {
    (0..4).fold([0.0; 2], |s, t| {
        let f = b.m.tape.tape.frame_at(t, pos);
        [s[0] + f[0], s[1] + f[1]]
    })
}

#[cfg(unix)]
fn chunks(b: &Bench) -> std::path::PathBuf {
    b.m.tape.tape.folder().unwrap().join("chunks")
}

/// Runs `f` with the tape's audio folder out of reach, as on a disk that takes no more. Windows
/// does not let a folder in use be moved.
#[cfg(unix)]
fn without_room(b: &mut Bench, f: impl FnOnce(&mut Bench)) {
    let (dir, away) = (chunks(b), chunks(b).with_extension("away"));
    std::fs::rename(&dir, &away).unwrap();
    f(b);
    std::fs::rename(&away, &dir).unwrap();
}

#[test]
fn shift_and_drop_merge_all_that_is_lifted_onto_one_track() {
    let mut b = four_tracks("ot-merge");
    let want: Vec<Frame> = (0..20_000).step_by(53).map(|p| sum_at(&b, p)).collect();
    b.shifted(Control::Lift);
    b.shifted(Control::Drop);
    assert!(b.m.status.starts_with("Merged 4 lifted takes onto track 2"), "{}", b.m.status);
    assert_eq!((b.takes(0).len(), b.takes(1).len(), b.takes(2).len(), b.takes(3).len()), (0, 1, 0, 0));
    for (k, w) in want.iter().enumerate() {
        let got = b.m.tape.tape.frame_at(1, k as i64 * 53);
        assert!((got[0] - w[0]).abs() < 1e-6 && (got[1] - w[1]).abs() < 1e-6);
    }
    assert!(b.m.tape.undo_name().unwrap().ends_with("merge drop on track 2"));
    b.pull(0.05);
    assert_eq!(b.head(), b.takes(1)[0].1 as f64, "the head is at the end of the drop");
    b.press(Control::Undo);
    assert!(b.takes(1).is_empty());
    b.press(Control::Undo);
    assert_eq!((0..4).map(|t| b.takes(t).len()).sum::<usize>(), 4, "undo brings all four takes back");
}

#[cfg(unix)]
#[test]
fn a_merge_drop_with_no_room_on_the_disk_leaves_the_tape_and_the_lift() {
    let mut b = four_tracks("ot-merge-full");
    b.shifted(Control::Lift);
    let (tracks, undo) = (b.m.tape.tape.tracks.clone(), b.m.tape.undo_name());
    without_room(&mut b, |b| {
        b.shifted(Control::Drop);
        assert!(b.m.status.contains("as it was"), "{}", b.m.status);
    });
    assert_eq!((b.m.tape.tape.tracks.clone(), b.m.tape.undo_name()), (tracks, undo));
    b.shifted(Control::Drop);
    assert!(b.m.status.starts_with("Merged 4"), "the lift is still there: {}", b.m.status);
}

#[test]
fn a_merge_drop_whose_tape_cannot_be_saved_says_so() {
    let mut b = four_tracks("ot-merge-save");
    b.shifted(Control::Lift);
    let file = b.m.tape.tape.folder().unwrap().join(reel_tape::MANIFEST_FILE);
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    b.shifted(Control::Drop);
    assert!(b.m.status.contains("not saved"), "{}", b.m.status);
    assert_eq!(b.takes(1).len(), 1);
    std::fs::remove_dir(&file).unwrap();
}

#[cfg(unix)]
fn resample(b: &mut Bench, secs: f64) -> Vec<Frame> {
    run_cmd(&mut b.m, Cmd::Resample);
    b.pull(0.02);
    b.press(Control::Play);
    let heard = b.pull(secs);
    b.press(Control::Stop);
    b.settle();
    heard
}

/// The track then plays alone what was heard, the mixer's drive and effect with it, within
/// -60 dB, for the sound of the tape and a key played along.
#[test]
fn everything_heard_goes_onto_a_track_in_place_of_what_was_there() {
    let mut b = four_tracks("ot-resample");
    b.press(Control::Mode(Mode::Mixer));
    b.press(Control::T(3));
    b.m.act(Action::Turn { encoder: 2, steps: 20 });
    b.press(Control::T(2));
    b.press(Control::T(2));
    assert!(b.m.mixer.mix.fx.on);
    b.press(Control::Mode(Mode::Tape));
    b.press(Control::T(3));
    run_cmd(&mut b.m, Cmd::Resample);
    assert!(b.m.status.contains("in place of") || b.m.status.contains("takes the place"), "{}", b.m.status);
    assert!(View::of(&b.m).banner.unwrap().sub.contains("everything heard"));
    b.pull(0.02);
    b.note(true);
    b.pull(0.1);
    b.press(Control::Play);
    let heard = b.pull(0.8);
    assert!(View::of(&b.m).banner.unwrap().title.starts_with("RESAMPLE"));
    b.press(Control::Stop);
    b.note(false);
    b.settle();
    assert!(b.m.status.contains("Resampled"), "{}", b.m.status);
    assert!(b.m.tape.undo_name().unwrap().ends_with("resample onto track 4"));
    let start = b.takes(3)[0].0;
    let volume = b.m.mixer.mix.volume;
    assert_eq!(volume, reel_dsp::mix::UNITY_LEVEL);
    let (mut e, mut s) = (0.0f64, 0.0f64);
    for (k, want) in heard.iter().enumerate().take(30_000).skip(2000) {
        let got = b.m.tape.tape.frame_at(3, start + k as i64);
        for (g, h) in got.iter().zip(want) {
            e += ((g - h) as f64).powi(2);
            s += (*h as f64).powi(2);
        }
    }
    let db = 10.0 * (e / s).log10();
    assert!(s > 1.0 && db < -60.0, "{db:.1} dB");
    b.press(Control::Undo);
    assert_eq!(b.takes(3).len(), 1);
    b.press(Control::ToStart);
    b.pull(0.05);
    b.record(3, 0.2);
    assert!(b.m.tape.undo_name().unwrap().ends_with("record track 4"), "REC takes the keys again");
}

#[test]
fn the_clicks_and_the_volume_stay_out_of_a_resample() {
    let mut b = four_tracks("ot-resample-dry");
    b.m.tempo.metronome = 1.0;
    run_cmd(&mut b.m, Cmd::CountIn);
    b.m.act(Action::Turn { encoder: reel_app::panel::VOLUME, steps: -100 });
    b.press(Control::T(3));
    run_cmd(&mut b.m, Cmd::Resample);
    b.pull(0.02);
    b.press(Control::Play);
    b.pull(2.6);
    b.press(Control::Stop);
    b.settle();
    let (a, z) = b.takes(3)[0];
    let want = b.m.tape.tape.undo();
    assert!(want && z - a > 10_000);
    let mix: Vec<Frame> = (2000..9000).map(|p| sum_at(&b, a + p)).collect();
    assert!(b.m.tape.tape.redo());
    let worst = (0..7000).map(|k| (b.m.tape.tape.frame_at(3, a + 2000 + k as i64)[0] - mix[k][0]).abs());
    let worst = worst.fold(0.0f32, f32::max);
    let top = peak(&mix);
    assert!(worst < 0.01 * top.max(0.01), "{worst} against {top}");
}

#[cfg(unix)]
#[test]
fn a_resample_the_disk_cannot_take_says_so_and_keeps_the_track() {
    let mut b = four_tracks("ot-resample-full");
    b.press(Control::T(3));
    let was = b.takes(3);
    without_room(&mut b, |b| {
        resample(b, 0.3);
    });
    assert_eq!(b.takes(3), was);
    assert!(b.m.status.contains("not recorded"), "{}", b.m.status);
}

/// Closing the app mid-way stores what was taken; a crash leaves the pass, which the next start
/// puts in place of the track.
#[test]
fn closing_the_app_in_a_resample_keeps_it_and_undo_is_not_needed_to_hear_it() {
    let mut b = four_tracks("ot-resample-quit");
    b.press(Control::T(3));
    let before: Vec<Frame> = (0..12_000).step_by(500).map(|p| b.m.tape.tape.frame_at(3, p)).collect();
    assert!(before.iter().any(|f| f[0] != 0.0));
    run_cmd(&mut b.m, Cmd::Resample);
    b.pull(0.02);
    b.press(Control::Play);
    let heard = b.pull(0.3);
    mixdown::quit(&mut b.m);
    let host = reel_app::host::FakeHost::with(common::lists());
    let mut m = common::open(&b.tmp, &host).model;
    let k = *m.tape.tape.tracks[3].takes.first().unwrap();
    let got = m.tape.tape.frame_at(3, k.start + 5000);
    assert!((got[0] - heard[5000][0]).abs() < 0.01, "{got:?} {:?}; {}", heard[5000], m.status);
    assert!(m.tape.tape.undo(), "what was there before can be brought back");
    for (p, was) in (0..12_000).step_by(500).zip(&before) {
        assert_eq!(m.tape.tape.frame_at(3, p), *was, "{p}");
    }
}

#[test]
fn a_sound_lifted_drops_on_tape_and_comes_back_into_a_slot() {
    let mut b = tape_bench("ot-sound");
    b.record(0, 0.3);
    b.press(Control::Mode(Mode::Synth));
    b.press(Control::Sound(4));
    b.m.act(Action::Turn { encoder: 1, steps: 7 });
    let want = to_text(&b.m.sound().clamped());
    let name = b.m.sound().name.clone();
    b.press(Control::Lift);
    assert!(b.m.status.contains("lifted"), "{}", b.m.status);
    b.press(Control::Mode(Mode::Tape));
    b.press(Control::T(2));
    assert!(View::of(&b.m).tape.unwrap().lifted.contains(&name));
    b.press(Control::Drop);
    assert_eq!(b.takes(2).len(), 1, "{}", b.m.status);
    b.m.save_now();
    let (dirs, at) = (b.tmp.dirs(), b.takes(2)[0].0);
    let host = reel_app::host::FakeHost::with(common::lists());
    host.0.borrow_mut().rate = SR as u32;
    b.m = reel_app::session::open(Box::new(host.clone()), Some(dirs), 0.0);
    b.m.learn.offer = false;
    b.host = host;
    b.now = 0.0;
    b.press(Control::T(2));
    reel_app::host::Host::tape(&b.host).unwrap().seek(at as f64);
    b.pull(0.05);
    b.press(Control::Lift);
    b.press(Control::Mode(Mode::Synth));
    b.press(Control::Sound(1));
    let old = b.m.sound().name.clone();
    assert_ne!(old, name);
    b.press(Control::Drop);
    assert_eq!(to_text(&b.m.sound().clamped()), want, "{}", b.m.status);
    assert!(b.m.status.contains("reverts"), "{}", b.m.status);
    b.shifted(Control::Mode(Mode::Synth));
    assert_eq!(b.m.sound().name, old);
}

#[cfg(unix)]
#[test]
fn a_sound_that_cannot_be_lifted_leaves_the_lift_buffer() {
    let mut b = tape_bench("ot-sound-full");
    b.record(0, 0.3);
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Lift);
    let held = b.m.tape.tape.lifted().cloned();
    b.press(Control::Mode(Mode::Synth));
    without_room(&mut b, |b| {
        b.press(Control::Lift);
        assert!(b.m.status.contains("still there"), "{}", b.m.status);
    });
    assert_eq!(b.m.tape.tape.lifted().cloned(), held);
}

#[test]
fn four_tracks_lifted_drop_into_a_sampler_as_one_recording() {
    let mut b = four_tracks("ot-bounce");
    let want: Vec<Frame> = (0..12_000).map(|p| sum_at(&b, p)).collect();
    b.shifted(Control::Lift);
    b.press(Control::Mode(Mode::Synth));
    let sound = to_text(b.m.sound());
    b.press(Control::Drop);
    assert!(b.m.status.contains("pick a sampler"), "{}", b.m.status);
    assert_eq!(to_text(b.m.sound()), sound);
    assert!(b.m.tape.tape.lifted().is_some());
    let slot = b.m.sounds.synth.selected();
    b.m.sounds.synth.swap_engine(slot, Kind::Sampler).unwrap();
    let samples = b.tmp.dirs().data.join("samples");
    std::fs::create_dir_all(samples.parent().unwrap()).unwrap();
    let _ = std::fs::remove_dir_all(&samples);
    std::fs::write(&samples, "in the way").unwrap();
    b.press(Control::Drop);
    assert!(b.m.status.contains("still lifted"), "{}", b.m.status);
    std::fs::remove_file(&samples).unwrap();
    b.press(Control::Drop);
    assert!(b.m.status.starts_with("Dropped the lifted"), "{}", b.m.status);
    let file = samples.join(b.m.sound().sample.as_ref().unwrap());
    let got = reel_dsp::wav::read(&std::fs::read(&file).unwrap()).unwrap();
    for k in (0..12_000).step_by(37) {
        assert!((got.frames[k][0] - want[k][0]).abs() < 1e-6, "{k}");
    }
    b.note(true);
    assert!(peak(&b.pull(0.2)) > 0.001);
    b.note(false);
    let (kept, bytes) = (to_text(b.m.sound()), std::fs::read(&file).unwrap());
    let (held, away) = (b.m.tape.tape.lifted().cloned(), samples.with_extension("away"));
    std::fs::rename(&samples, &away).unwrap();
    std::fs::write(&samples, "in the way").unwrap();
    b.press(Control::Drop);
    assert!(b.m.status.contains("still lifted"), "{}", b.m.status);
    assert_eq!(to_text(b.m.sound()), kept, "the sampler keeps the recording it had");
    assert_eq!(b.m.tape.tape.lifted().cloned(), held);
    std::fs::remove_file(&samples).unwrap();
    std::fs::rename(&away, &samples).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    b.press(Control::Drop);
    assert_ne!(to_text(b.m.sound()), kept);
    assert_eq!(std::fs::read(&file).unwrap(), bytes, "a later bounce writes its own file");
}

const LONG: f64 = reel_dsp::sample::SYNTH_SECONDS as f64 + 1.0;

#[test]
fn a_bounce_longer_than_the_sampler_keeps_says_what_did_not_fit() {
    let mut b = tape_bench("ot-long");
    b.record(0, LONG);
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Lift);
    b.press(Control::Mode(Mode::Synth));
    let slot = b.m.sounds.synth.selected();
    b.m.sounds.synth.swap_engine(slot, Kind::Sampler).unwrap();
    b.press(Control::Drop);
    assert!(b.m.status.contains("only its first"), "{}", b.m.status);
    assert!(b.m.tape.tape.lifted().is_some_and(|l| l.len as f64 > 0.9 * LONG * RATE as f64));
}

#[test]
fn the_last_thing_lifted_is_what_drops_on_a_drum_sampler() {
    let mut b = tape_bench("ot-order");
    b.record(0, 0.3);
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Mode(Mode::Drum));
    let slot = b.m.sounds.drum.selected();
    b.m.sounds.drum.swap_engine(slot, Kind::Drums).unwrap();
    b.press(Control::T(0));
    b.press(Control::Mode(Mode::Tape));
    b.press(Control::Lift);
    b.press(Control::Mode(Mode::Drum));
    b.press(Control::Drop);
    assert!(b.m.status.starts_with("Dropped the lifted"), "{}", b.m.status);
    b.press(Control::Lift);
    assert!(b.m.status.starts_with("Slice of"), "{}", b.m.status);
    b.press(Control::Drop);
    assert!(b.m.status.starts_with("Slice dropped"), "{}", b.m.status);
}

#[test]
fn lift_and_drop_look_usable_wherever_they_work() {
    let mut b = tape_bench("ot-lights");
    for (mode, split) in [(Mode::Synth, Light::Dim), (Mode::Drum, Light::Dim), (Mode::Tape, Light::Off)] {
        b.press(Control::Mode(mode));
        for page in 0..4 {
            b.press(Control::T(page));
            let v = View::of(&b.m);
            assert_eq!((v.light(Control::Lift), v.light(Control::Drop)), (Light::Off, Light::Off), "{mode:?} {page}");
            assert_eq!(v.light(Control::Split), split, "{mode:?} {page}");
        }
    }
}
