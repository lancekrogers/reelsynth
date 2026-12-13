//! The target-machine benches: the guard on the ones that open devices, and short runs of the
//! ones that do not.

use reel_app::bench::{self, Job};

fn args(s: &str) -> Vec<String> {
    s.split_whitespace().map(String::from).collect()
}

#[test]
fn benches_that_open_devices_need_the_guard() {
    for cmd in ["list", "device", "device --output x --seconds 5"] {
        let e = bench::parse(&args(cmd)).unwrap_err();
        assert!(e.contains(bench::GUARD), "{cmd}: {e}");
    }
    let job = bench::parse(&args("device --output dev-1 --buffer 128 --seconds 20 --i-am-at-the-machine")).unwrap();
    match job {
        Job::Device { opts, seconds } => {
            assert_eq!((opts.device.as_deref(), opts.buffer_frames, seconds), (Some("dev-1"), Some(128), 20.0))
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        bench::parse(&args("engine")).unwrap(),
        Job::Engine { rate: 48_000, seconds: 10.0, blocks: vec![64, 128, 256, 512] }
    );
    for bad in [
        "engine --rate 5",
        "engine --block 3",
        "engine --seconds 0",
        "engine --what",
        "fly",
        "device --buffer -5 --i-am-at-the-machine",
        "device --buffer 100 --i-am-at-the-machine",
    ] {
        assert!(bench::parse(&args(bad)).is_err(), "{bad}");
    }
}

#[test]
fn the_engine_bench_times_every_callback_against_its_budget() {
    let run = bench::engine(48_000, 256, 0.2);
    assert_eq!(run.us.len(), (0.2 * 48_000.0 / 256.0) as usize);
    assert!((run.budget_us() - 5333.3).abs() < 1.0);
    assert!(run.us.iter().all(|&t| t > 0.0));
    let row = run.row();
    assert!(row.trim_start().starts_with("256"), "{row}");
}

#[test]
fn measure_writes_its_tapes_under_the_given_folder_and_removes_them() {
    let scratch = std::env::temp_dir().join(format!("reelsynth-measure-test-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let mut lines = Vec::new();
    bench::measure(0.5, &scratch, &mut |s| lines.push(s)).unwrap();
    let text = lines.join("\n");
    for want in ["FM", "String", "Phase", "speed 4", "open a tape", "switch to a tape and hear it", "memory"] {
        assert!(text.contains(want), "{want} missing:\n{text}");
    }
    assert!(!scratch.join("tapes").exists(), "the tapes are removed");
    let _ = std::fs::remove_dir(&scratch);
}

#[test]
fn measure_never_uses_or_removes_a_tapes_folder_it_did_not_make() {
    let scratch = std::env::temp_dir().join(format!("reelsynth-measure-theirs-{}", std::process::id()));
    let theirs = scratch.join("tapes");
    std::fs::create_dir_all(&theirs).unwrap();
    std::fs::write(theirs.join("keep.txt"), "not the bench's").unwrap();
    let err = bench::measure(0.5, &scratch, &mut |_| {}).unwrap_err();
    assert!(err.contains("tapes"), "{err}");
    assert!(theirs.join("keep.txt").exists(), "a folder already there is left alone");
    std::fs::remove_file(theirs.join("keep.txt")).unwrap();
    std::fs::remove_dir(&theirs).unwrap();
    std::fs::remove_dir(&scratch).unwrap();
}
