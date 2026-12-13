mod common;
mod rig;

use common::{TempDir, noise, sine};
use reel_dsp::Frame;
use reel_tape::{RATE, Tape, WriteModel, WriterNote};
use rig::{Rig, err_db};

fn disk_tape(dir: &TempDir) -> Tape {
    Tape::create(&dir.path().join("tape-1"), "live").unwrap()
}

fn phrase(seed: u32, secs: f64) -> Vec<Frame> {
    let mut v = sine(220.0 * (1.0 + seed as f64), secs, 0.3);
    let hiss = noise(v.len(), seed);
    for (x, n) in v.iter_mut().zip(hiss) {
        x[0] += 0.05 * n[0];
        x[1] += 0.05 * n[1];
    }
    v
}

#[test]
fn record_overdub_and_a_second_track_match_the_offline_tape() {
    let dir = TempDir::new("live-record");
    let mut r = Rig::new(disk_tape(&dir), RATE as f32);
    let (a, b, c) = (phrase(1, 1.0), phrase(2, 0.7), phrase(3, 1.3));
    let n1 = r.record(0, 4410.0, &a);
    assert!(matches!(n1[..], [WriterNote::Committed { track: 0, start: 4410, .. }]), "{n1:?}");
    r.record(0, 8820.0, &b);
    r.record(1, 0.0, &c);

    let mut offline = Tape::new(Tape::default().capacity);
    offline.record(0, 4410.0, &a, |_| 1.0, WriteModel::Resampled);
    offline.record(0, 8820.0, &b, |_| 1.0, WriteModel::Resampled);
    offline.record(1, 0.0, &c, |_| 1.0, WriteModel::Resampled);
    let frames = 2 * RATE as usize;
    let want = offline.play(0.0, frames, |_| 1.0);
    let got = r.listen(0.0, frames);
    let e = err_db(&got, &want);
    assert!(e < -90.0, "real-time render differs from the offline tape by {e:.1} dB");
    assert_eq!(
        r.tape.undo_steps().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["record track 1", "record track 1", "record track 2"]
    );
    assert_eq!(r.panel.status.misses(), 0, "every block was loaded before it played");
    assert_eq!(r.panel.status.lost(), 0);
    assert!(reel_tape::pass::pass_files(dir.path().join("tape-1").as_path()).unwrap().is_empty());
}
