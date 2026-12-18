use reel_tape::*;
use std::fs;
use std::path::Path;

mod common;
use common::{TempDir, noise, sine};

fn edited_tape(folder: &Path) -> Tape {
    let mut t = Tape::create(folder, "round trip").unwrap();
    t.record(0, 0.0, &sine(440.0, 1.0, 0.4), |_| 1.0, WriteModel::Resampled);
    t.record(1, 20_000.5, &noise(30_000, 1), |n| 0.8 + n as f64 / 100_000.0, WriteModel::Resampled);
    t.record(0, 10_000.0, &noise(5000, 2), |_| -1.0, WriteModel::Resampled);
    t.split(0, 30_000);
    t.lift(0, 35_000);
    t.drop_at(3, 70_000);
    t.split(1, 40_000);
    t.style = Style::WORN;
    t.head = 12_345.678_901_234_567;
    t
}

#[test]
fn saved_tape_loads_into_a_new_instance_identically() {
    let dir = TempDir::new("roundtrip");
    let folder = dir.path().join("tape-1");
    let mut a = edited_tape(&folder);
    a.save().unwrap();
    let render = a.play(0.0, 120_000, |_| 1.3);
    let (mut b, report) = Tape::open(&folder).unwrap();
    assert!(report.problems.is_empty() && report.missing.is_empty() && report.orphans.is_empty(), "{report:?}");
    assert_eq!(b.name, "round trip");
    assert_eq!(b.head, a.head);
    assert_eq!(b.style, Style::WORN);
    assert_eq!(b.tracks, a.tracks);
    assert_eq!(b.lifted(), a.lifted());
    assert_eq!(b.undo_steps(), a.undo_steps());
    assert_eq!(b.play(0.0, 120_000, |_| 1.3), render);
    for _ in 0..3 {
        assert!(a.undo() && b.undo());
        assert_eq!(b.tracks, a.tracks);
        assert_eq!(b.play(0.0, 120_000, |_| 1.0), a.play(0.0, 120_000, |_| 1.0));
    }
    assert!(b.redo());
    assert_eq!(b.redo_steps().len(), 2);
    b.save().unwrap();
    let (c, _) = Tape::open(&folder).unwrap();
    assert_eq!(c.redo_steps(), b.redo_steps());
    assert_eq!(c.tracks, b.tracks);
}

#[test]
fn a_damaged_manifest_is_moved_aside_and_its_audio_kept() {
    let dir = TempDir::new("corrupt");
    let folder = dir.path().join("tape-1");
    let mut t = edited_tape(&folder);
    t.save().unwrap();
    let chunks = t.store().ids().unwrap();
    let manifest = folder.join(MANIFEST_FILE);
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, text.replace("take 0 ", "take x ")).unwrap();
    let (mut t, report) = Tape::open(&folder).unwrap();
    assert_eq!(report.problems.len(), 1, "{report:?}");
    assert!(report.problems[0].contains("line"), "{}", report.problems[0]);
    assert!(folder.join(format!("{MANIFEST_FILE}.bad")).exists());
    assert!(t.tracks.iter().all(|tr| tr.takes.is_empty()));
    assert_eq!(report.orphans, chunks);
    fs::write(&manifest, "reelsynth tape\nversion 1\nname cut").unwrap();
    let (_, again) = Tape::open(&folder).unwrap();
    assert_eq!(again.problems.len(), 1);
    assert!(folder.join(format!("{MANIFEST_FILE}.bad")).exists());
    assert!(folder.join(format!("{MANIFEST_FILE}.bad.1")).exists(), "a second damaged manifest replaced the first");
    t.set_history_caps(2, 0);
    for k in 0..5 {
        t.record(0, 0.0, &noise(1000, k), |_| 1.0, WriteModel::Resampled);
    }
    t.save().unwrap();
    for id in &chunks {
        assert!(t.store().frames(*id).is_ok(), "chunk {} of the damaged tape was deleted", id.0);
    }
}

#[test]
fn a_manifest_cut_anywhere_never_panics() {
    let dir = TempDir::new("cut");
    let folder = dir.path().join("tape-1");
    let mut t = edited_tape(&folder);
    t.undo();
    t.save().unwrap();
    let text = fs::read_to_string(folder.join(MANIFEST_FILE)).unwrap();
    assert!(Manifest::parse(&text).is_ok());
    for cut in 0..text.len() - 1 {
        assert!(Manifest::parse(&text[..cut]).is_err(), "a manifest cut at byte {cut} parsed");
    }
    fs::write(folder.join(MANIFEST_FILE), &text[..text.len() / 2]).unwrap();
    let (_, report) = Tape::open(&folder).unwrap();
    assert_eq!(report.problems.len(), 1);
}

#[test]
fn bad_takes_in_a_manifest_are_rejected() {
    let good = Tape::new(1000).to_manifest().to_text();
    let with = |takes: &str| good.replacen("track 1\n", &format!("track 1\n{takes}"), 1);
    assert!(Manifest::parse(&with("take 0 10 1 0\ntake 10 5 1 10\n")).is_ok());
    for bad in [
        "take 0 10 1 0\ntake 5 10 1 0\n",
        "take 10 5 1 0\ntake 0 5 1 0\n",
        "take 995 10 1 0\n",
        "take 0 0 1 0\n",
        "take 0 10 1 -4\n",
        "take 0 10 1 99999999999999999999\n",
        "take 0 10 1\n",
        "take 0 10 1 0 7\n",
    ] {
        assert!(Manifest::parse(&with(bad)).is_err(), "accepted {bad:?}");
    }
    assert!(Manifest::parse(&good.replace("head 0", "head NaN")).is_err());
    assert!(Manifest::parse(&good.replace("version 2", "version 3")).is_err());
    for bad in
        ["lifted 10\n", "lifted 10\npart 5 0 10 1 0\n", "lifted 10\npart 1 5 10 1 0\n", "lifted 0\npart 1 0 1 1 0\n"]
    {
        assert!(Manifest::parse(&good.replacen("live\n", &format!("{bad}live\n"), 1)).is_err(), "accepted {bad:?}");
    }
}

/// A tape saved before the lift buffer could hold several takes still opens, its buffer intact.
#[test]
fn a_version_one_manifest_still_loads() {
    let v1 = "reelsynth tape\nversion 1\nname old\ncapacity 100000\nstyle clean\nreader band-limited\nhead 12.5\n\
              lifted 500 300 7 20\nlive\ntrack 1\ntake 0 1000 3 0\ntrack 2\ntrack 3\ntrack 4\n\
              undo lift\ntrack 1\ntake 0 1000 3 0\ntake 1000 300 7 20\ntrack 2\ntrack 3\ntrack 4\nend\n";
    let m = Manifest::parse(v1).unwrap();
    let l = m.lifted.as_ref().unwrap();
    assert_eq!((l.len, l.parts.len(), l.parts[0].take.start, l.parts[0].take.len), (300, 1, 0, 300));
    assert_eq!(l.parts[0].take.chunk.0, 7);
    assert_eq!(m.undo[0].name, "lift");
    let again = Manifest::parse(&m.to_text()).unwrap();
    assert_eq!(again, m, "saved again as version 2 and read back the same");
    assert!(m.to_text().contains("version 2"));
}

/// A tape holds recordings and edits, never an engine or its values.
#[test]
fn a_version_two_manifest_is_written_back_byte_for_byte() {
    let text = "reelsynth tape\nversion 2\nname old\ncapacity 100000\nstyle clean\nreader band-limited\nhead 12.5\n\
                lifted 300\npart 2 0 300 7 20\nlive\ntrack 1\ntake 0 1000 3 0\ntrack 2\ntrack 3\ntrack 4\n\
                undo lift\ntrack 1\ntake 0 1000 3 0\ntrack 2\ntake 1000 300 7 20\ntrack 3\ntrack 4\nend\n";
    assert_eq!(Manifest::parse(text).unwrap().to_text(), text);
}

#[test]
fn missing_orphan_and_unfinished_chunks_are_reported_on_load() {
    let dir = TempDir::new("report");
    let folder = dir.path().join("tape-1");
    let mut t = Tape::create(&folder, "r").unwrap();
    t.record(0, 0.0, &noise(1000, 3), |_| 1.0, WriteModel::Resampled);
    t.record(1, 0.0, &noise(1000, 4), |_| 1.0, WriteModel::Resampled);
    t.save().unwrap();
    let last = t.tracks[1].takes[0].chunk;
    let orphan = t.store().create(&noise(10, 5)).unwrap();
    t.store().remove(last).unwrap();
    fs::write(folder.join("chunks").join(".99.tmp"), b"partial").unwrap();
    let (mut t, report) = Tape::open(&folder).unwrap();
    assert_eq!(report.missing, vec![last]);
    assert_eq!(report.orphans, vec![orphan]);
    assert_eq!(report.leftovers.len(), 1);
    t.record(2, 0.0, &noise(1000, 6), |_| 1.0, WriteModel::Resampled);
    assert!(t.tracks[2].takes[0].chunk.0 > 99, "a new chunk reused an id that is still named or left over");
}

#[test]
fn eight_tapes_list_create_rename_and_erase() {
    let dir = TempDir::new("eight");
    let tapes = Tapes::open(&dir.path().join("tapes")).unwrap();
    assert!(tapes.list().unwrap().is_empty());
    for k in 1..=MAX_TAPES {
        let (id, mut t) = tapes.create(None).unwrap();
        assert_eq!(id, format!("tape-{k}"));
        assert_eq!(t.name, format!("tape {k}"));
        t.record(0, 0.0, &noise(100 * k, k as u32), |_| 1.0, WriteModel::Resampled);
        t.save().unwrap();
    }
    assert!(matches!(tapes.create(Some("ninth")), Err(TapeError::AllSlotsUsed(8))));
    let list = tapes.list().unwrap();
    assert_eq!(list.len(), 8);
    for (k, info) in list.iter().enumerate() {
        assert_eq!(info.id, format!("tape-{}", k + 1));
        assert_eq!(info.used, 100 * (k as i64 + 1));
        assert_eq!(info.style, "clean");
    }
    tapes.rename("tape-5", "  bass\nideas ").unwrap();
    assert_eq!(tapes.list().unwrap()[4].name, "bass ideas");
    assert!(matches!(tapes.rename("tape-5", " \t"), Err(TapeError::BadName(_))));
    tapes.erase("tape-3").unwrap();
    assert!(!dir.path().join("tapes/tape-3").exists());
    let ids: Vec<String> = tapes.list().unwrap().into_iter().map(|i| i.id).collect();
    assert_eq!(ids.len(), 7);
    assert!(!ids.contains(&"tape-3".to_string()));
    let (id, _) = tapes.create(Some("new one")).unwrap();
    assert_eq!(id, "tape-3");
    for bad in ["tape-9", "tape-0", "../tapes", "tape-03", "tape-3/..", ""] {
        assert!(matches!(tapes.erase(bad), Err(TapeError::NoSuchTape(_))), "{bad}");
    }
    let (t, report) = tapes.load("tape-2").unwrap();
    assert!(report.problems.is_empty());
    assert_eq!(t.last_end(0), 200);
    assert_eq!(t.resident_bytes(), 0);
}

#[test]
fn creating_over_an_existing_tape_is_refused() {
    let dir = TempDir::new("exists");
    let folder = dir.path().join("tape-1");
    Tape::create(&folder, "a").unwrap();
    assert!(Tape::create(&folder, "b").is_err());
    assert_eq!(Tape::open(&folder).unwrap().0.name, "a");
}

#[test]
fn a_missing_chunk_id_is_never_handed_out_again() {
    let dir = TempDir::new("reserve");
    let folder = dir.path().join("tape-1");
    let mut t = Tape::create(&folder, "r").unwrap();
    t.record(0, 0.0, &noise(1000, 7), |_| 1.0, WriteModel::Resampled);
    t.record(1, 0.0, &noise(1000, 8), |_| 1.0, WriteModel::Resampled);
    t.save().unwrap();
    let newest = t.tracks[1].takes[0].chunk;
    t.store().remove(newest).unwrap();
    let (mut t, report) = Tape::open(&folder).unwrap();
    assert_eq!(report.missing, vec![newest]);
    t.record(2, 0.0, &noise(1000, 9), |_| 1.0, WriteModel::Resampled);
    assert!(t.tracks[2].takes[0].chunk > newest);
    assert!(t.play(0.0, 1000, |_| 1.0).iter().any(|f| f[0] != 0.0));
}

#[test]
fn unused_chunks_go_only_when_nothing_could_still_need_them() {
    let dir = TempDir::new("unused");
    let folder = dir.path().join("tape-1");
    let mut t = edited_tape(&folder);
    t.save().unwrap();
    let render = t.play(0.0, 120_000, |_| 1.0);
    let kept = t.store().ids().unwrap();
    let orphan = t.store().create(&noise(500, 9)).unwrap();
    fs::write(folder.join("chunks").join(".77.tmp"), b"partial").unwrap();

    let pass = reel_tape::pass::PassFile::create(&folder, 2, false).unwrap();
    let (t2, report) = Tape::open(&folder).unwrap();
    assert_eq!(t2.remove_unused(&report).unwrap(), (0, 0), "a recording still waiting keeps everything");
    pass.remove().unwrap();

    let manifest = folder.join(MANIFEST_FILE);
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, text.replace("take 0 ", "take x ")).unwrap();
    let (mut t3, report) = Tape::open(&folder).unwrap();
    assert_eq!(t3.remove_unused(&report).unwrap(), (0, 0), "a damaged manifest deletes nothing");
    assert!(t3.store().ids().unwrap().contains(&orphan));
    t3.head = 1_000.0;
    t3.save().unwrap();
    let (t3, report) = Tape::open(&folder).unwrap();
    assert!(report.problems.is_empty() && t3.damaged_manifest());
    assert_eq!(
        t3.remove_unused(&report).unwrap(),
        (0, 0),
        "nor does the clean start after it, while the damaged one is kept"
    );
    assert_eq!(t3.store().ids().unwrap().len(), kept.len() + 1);
    let bad: Vec<_> = fs::read_dir(&folder)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.to_string_lossy().contains(".bad"))
        .collect();
    for p in bad {
        fs::remove_file(p).unwrap();
    }
    fs::write(&manifest, &text).unwrap();

    let (t4, report) = Tape::open(&folder).unwrap();
    let (n, bytes) = t4.remove_unused(&report).unwrap();
    assert_eq!(n, 2, "the orphan and the unfinished write");
    assert!(bytes > 4_000, "{bytes}");
    assert_eq!(t4.store().ids().unwrap(), kept, "every chunk the tape, its lift buffer and its history name stays");
    assert!(!folder.join("chunks").join(".77.tmp").exists());
    assert_eq!(t4.play(0.0, 120_000, |_| 1.0), render, "and the tape plays as before");
    let (mut t5, report) = Tape::open(&folder).unwrap();
    assert!(report.orphans.is_empty() && report.leftovers.is_empty(), "{report:?}");
    while t5.undo() {}
    while t5.redo() {}
    assert_eq!(t5.play(0.0, 120_000, |_| 1.0), render, "undo and redo still find their audio");
}
