use reel_dsp::Frame;
use reel_tape::*;
use std::sync::Arc;

mod common;
use common::{Maker, TempDir, noise};

fn disk_tape(dir: &TempDir) -> Tape {
    Tape::create(&dir.path().join("tape-1"), "t").unwrap()
}

fn chunk_file(t: &Tape, id: ChunkId) -> std::path::PathBuf {
    t.folder().unwrap().join("chunks").join(format!("{}.chunk", id.0))
}

#[test]
fn chunk_file_is_a_header_then_little_endian_stereo_f32() {
    let dir = TempDir::new("format");
    let mut t = disk_tape(&dir);
    let x: Vec<Frame> = vec![[0.25, -0.5], [1.0, 0.125], [-2.0, 3.5]];
    t.record(0, 0.0, &x, |_| 1.0, WriteModel::Resampled);
    let id = t.tracks[0].takes[0].chunk;
    let bytes = std::fs::read(chunk_file(&t, id)).unwrap();
    assert_eq!(&bytes[0..4], b"RLCK");
    assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), 1);
    assert_eq!(u64::from_le_bytes(bytes[8..16].try_into().unwrap()), 3);
    assert_eq!(bytes.len(), 16 + 3 * 8);
    let f = |i: usize| f32::from_le_bytes(bytes[16 + 4 * i..20 + 4 * i].try_into().unwrap());
    assert_eq!([f(0), f(1), f(2), f(3), f(4), f(5)], [0.25, -0.5, 1.0, 0.125, -2.0, 3.5]);
    let leftovers: Vec<_> = std::fs::read_dir(t.folder().unwrap().join("chunks"))
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn chunks_are_never_rewritten() {
    let dir = TempDir::new("immutable");
    let mut t = disk_tape(&dir);
    t.record(0, 0.0, &noise(1000, 1), |_| 1.0, WriteModel::Resampled);
    let first = t.tracks[0].takes[0].chunk;
    let before = std::fs::read(chunk_file(&t, first)).unwrap();
    t.record(0, 500.0, &noise(1000, 2), |_| 1.0, WriteModel::Resampled);
    t.split(0, 700);
    t.join(0, 10);
    assert_ne!(t.tracks[0].takes[0].chunk, first);
    assert_eq!(std::fs::read(chunk_file(&t, first)).unwrap(), before);
}

fn played_through_small_blocks(m: &Maker, block_frames: usize, out_block: usize) -> Vec<Frame> {
    let mut t = m.tape(200_000);
    t.record(0, 0.0, &noise(30_000, 3), |_| 1.0, WriteModel::Resampled);
    t.record(1, 40_000.5, &noise(20_000, 4), |_| 1.3, WriteModel::Resampled);
    t.split(0, 12_345);
    t.lift(0, 20_000);
    t.drop_at(2, 50_000);
    let mut deck = t.deck(CacheConfig { block_frames, slots: (16_000 / block_frames).max(64) });
    let mut out = vec![[0.0; 2]; 120_000];
    let mut h = 100.25;
    let speed = |n: usize| if n < 60_000 { 1.7 } else { -0.9 };
    let mut base = 0;
    for chunk in out.chunks_mut(out_block) {
        h = deck.read_block_loading(t.store(), h, |k| speed(base + k), chunk);
        base += chunk.len();
    }
    assert_eq!(deck.cache().misses(), 0);
    out
}

fn reads_agree_for_any_block_size(m: &Maker) {
    let reference = played_through_small_blocks(m, 4096, DECK_BLOCK);
    for (block, out) in [(64, 1), (64, 257), (100, 64), (16, 1000)] {
        assert_eq!(played_through_small_blocks(m, block, out), reference, "cache block {block}, read block {out}");
    }
}

fn record_through(m: &Maker, block: usize) -> Vec<Frame> {
    let mut t = m.tape(400_000);
    t.record(0, 3000.0, &noise(20_000, 5), |_| 1.0, WriteModel::Resampled);
    let input = noise(30_000, 6);
    let speed = |n: usize| 0.3 + 1.2 * (n as f64 / 30_000.0) - if n > 20_000 { 2.0 } else { 0.0 };
    let mut rec = Recorder::new(WriteModel::Resampled);
    rec.start(1000.25);
    let mut pass = Pass::default();
    for (i, b) in input.chunks(block).enumerate() {
        rec.write_block(b, |k| speed(i * block + k), |p: i64, f: Frame| pass.put(p, f));
    }
    rec.finish(|p: i64, f: Frame| pass.put(p, f));
    t.commit_pass(0, &pass).unwrap();
    (0..40_000).map(|p| t.frame_at(0, p)).collect()
}

fn writes_agree_for_any_block_size(m: &Maker) {
    let reference = record_through(m, 30_000);
    for block in [1, 64, 257, 5000] {
        assert_eq!(record_through(m, block), reference, "write block {block}");
    }
}

fn read_ahead_follows_the_direction_of_travel(m: &Maker) {
    let mut t = m.tape(60 * RATE as i64);
    t.record(0, 0.0, &noise(400_000, 7), |_| 1.0, WriteModel::Resampled);
    t.record(1, 0.0, &noise(400_000, 8), |_| 1.0, WriteModel::Resampled);
    let frames = (READ_AHEAD / 4) as usize - DECK_BLOCK;
    for (start, speed) in [(1000.5, 4.0), (390_000.5, -4.0)] {
        let mut deck = t.deck(CacheConfig::default());
        assert!(deck.prefetch(t.store(), start, speed));
        let mut out = vec![[0.0; 2]; frames];
        deck.read_block(start, |_| speed, &mut out);
        assert_eq!(deck.cache().misses(), 0, "speed {speed}");
        let mut more = vec![[0.0; 2]; 2 * DECK_BLOCK];
        deck.read_block(start + speed * (frames + DECK_BLOCK) as f64, |_| speed, &mut more);
        assert!(deck.cache().misses() > 0, "speed {speed}: read past the window without loading");
    }
}

fn missing_chunk_plays_silence_and_is_reported_once(m: &Maker) {
    let mut t = m.tape(200_000);
    t.record(0, 0.0, &noise(50_000, 9), |_| 1.0, WriteModel::Resampled);
    t.record(1, 0.0, &noise(50_000, 10), |_| 1.0, WriteModel::Resampled);
    let gone = t.tracks[0].takes[0].chunk;
    let solo1: Vec<Frame> = (0..50_000).map(|p| t.frame_at(1, p)).collect();
    t.store().remove(gone).unwrap();
    let out = t.play(0.0, 60_000, |_| 1.0);
    assert_eq!(&out[..50_000], &solo1[..]);
    t.play(0.0, 60_000, |_| 1.5);
    let faults = t.faults();
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert_eq!(faults[0].chunk, Some(gone));
}

fn short_chunk_plays_what_is_there(m: &Maker) {
    let mut t = m.tape(200_000);
    let x = noise(20_000, 11);
    t.record(0, 0.0, &x, |_| 1.0, WriteModel::Resampled);
    if t.folder().is_none() {
        return;
    }
    t.save().unwrap();
    let folder = t.folder().unwrap();
    let id = t.tracks[0].takes[0].chunk;
    let path = folder.join("chunks").join(format!("{}.chunk", id.0));
    let f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    f.set_len(16 + 8 * 12_000 + 3).unwrap();
    drop(f);
    let (t, report) = Tape::open(folder).unwrap();
    assert!(report.problems.is_empty() && report.missing.is_empty());
    let out = t.play(0.0, 20_000, |_| 1.0);
    assert_eq!(&out[..12_000], &x[..12_000]);
    assert!(out[12_000..].iter().all(|f| *f == [0.0; 2]));
    for p in [12_000, 15_000, 19_999] {
        assert_eq!(t.frame_at(0, p), [0.0; 2]);
    }
    assert_eq!(t.faults().len(), 1, "{:?}", t.faults());
}

fn many_short_takes_from_different_chunks_play_in_full(m: &Maker) {
    let mut t = m.tape(200_000);
    let x = noise(3000, 70);
    for k in 0..300 {
        let a = 10 * k;
        t.record(0, (1000 + a) as f64, &x[a..a + 10], |_| 1.0, WriteModel::Resampled);
    }
    assert_eq!(t.tracks[0].takes.len(), 300);
    let out = t.play(1000.0, 3000, |_| 1.0);
    assert_eq!(out, x);
    assert!(t.faults().is_empty(), "{:?}", t.faults());
    let fast = t.play(1000.5, 375, |_| 8.0);
    assert!(fast.iter().all(|f| f[0].is_finite()));
    assert!(t.faults().is_empty(), "{:?}", t.faults());
}

fn absurd_speeds_and_heads_neither_hang_nor_panic(m: &Maker) {
    let mut t = m.tape(100_000);
    let end = t.record(0, 0.0, &noise(10, 71), |_| 1e12, WriteModel::Resampled);
    assert_eq!(end, 1e13);
    assert_eq!(t.last_end(0), 100_000);
    t.record(1, -1e18, &noise(10, 72), |_| 1.0, WriteModel::Nearest);
    t.record(2, 1e300, &noise(10, 73), |_| -1e300, WriteModel::Resampled);
    let out = t.play(1e30, 100, |_| f64::NAN);
    assert!(out.iter().all(|f| f[0].is_finite()));
    assert!(t.play(-1e30, 100, |_| 1e25).iter().all(|f| f[0].is_finite()));
    let mut deck = t.deck(CacheConfig::default());
    deck.prefetch(t.store(), f64::MAX, 4.0);
    deck.prefetch(t.store(), f64::MIN, -4.0);
    assert_eq!(t.drop_at(0, i64::MAX - 5), None);
}

on_both_stores!(
    reads_agree_for_any_block_size,
    writes_agree_for_any_block_size,
    read_ahead_follows_the_direction_of_travel,
    missing_chunk_plays_silence_and_is_reported_once,
    short_chunk_plays_what_is_there,
    a_deck_plays_a_swapped_take_list,
    many_short_takes_from_different_chunks_play_in_full,
    absurd_speeds_and_heads_neither_hang_nor_panic,
);

#[test]
fn a_failing_store_leaves_the_tape_unchanged() {
    struct Full(MemStore);
    impl ChunkStore for Full {
        fn create(&self, _: &[Frame]) -> std::io::Result<ChunkId> {
            Err(std::io::Error::other("no space left on device"))
        }
        fn frames(&self, id: ChunkId) -> std::io::Result<u64> {
            self.0.frames(id)
        }
        fn read(&self, id: ChunkId, offset: u64, out: &mut [Frame]) -> std::io::Result<usize> {
            self.0.read(id, offset, out)
        }
        fn remove(&self, id: ChunkId) -> std::io::Result<()> {
            self.0.remove(id)
        }
        fn ids(&self) -> std::io::Result<Vec<ChunkId>> {
            self.0.ids()
        }
        fn resident_bytes(&self) -> usize {
            0
        }
        fn reserve(&self, id: ChunkId) {
            self.0.reserve(id)
        }
    }
    let mut t = Tape::with_store(100_000, Arc::new(Full(MemStore::new())));
    let err = t.try_record(0, 0.0, &noise(1000, 12), |_| 1.0, WriteModel::Resampled).unwrap_err();
    assert!(err.to_string().contains("record track 1") && err.to_string().contains("no space"), "{err}");
    assert!(t.tracks[0].takes.is_empty());
    assert_eq!(t.history_len(), 0);
    let end = t.record(0, 0.0, &noise(1000, 12), |_| 1.0, WriteModel::Resampled);
    assert_eq!(end, 1000.0);
    assert_eq!(t.faults().len(), 1);
}

#[cfg(unix)]
#[test]
fn a_read_only_chunk_folder_fails_the_write_with_its_path() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("readonly");
    let mut t = disk_tape(&dir);
    let chunks = t.folder().unwrap().join("chunks");
    std::fs::set_permissions(&chunks, std::fs::Permissions::from_mode(0o555)).unwrap();
    let r = t.try_record(2, 0.0, &noise(1000, 13), |_| 1.0, WriteModel::Resampled);
    std::fs::set_permissions(&chunks, std::fs::Permissions::from_mode(0o755)).unwrap();
    let err = r.unwrap_err();
    assert!(err.to_string().contains("chunks"), "{err}");
    assert!(t.tracks[2].takes.is_empty());
}

/// Six minutes on one track, played at speed 2: the disk store holds no audio and the cache
/// stays within its fixed size.
#[test]
fn a_six_minute_track_plays_within_the_cache() {
    let dir = TempDir::new("six");
    let mut t = disk_tape(&dir);
    let minute = 60 * RATE as usize;
    for k in 0..MINUTES as usize {
        t.record(0, (k * minute) as f64, &noise(minute, 20 + k as u32), |_| 1.0, WriteModel::Resampled);
    }
    assert_eq!(t.last_end(0), MINUTES * 60 * RATE as i64);
    let config = CacheConfig::default();
    let mut deck = t.deck(config);
    let mut block = vec![[0.0; 2]; 4096];
    let mut h = 0.0;
    let mut peak_resident = 0;
    let mut silent_blocks = 0;
    while h < t.last_end(0) as f64 - 10_000.0 {
        h = deck.read_block_loading(t.store(), h, |_| 2.0, &mut block);
        peak_resident = peak_resident.max(t.resident_bytes() + deck.cache().resident_bytes());
        if block.iter().all(|f| f[0].abs() < 0.01) {
            silent_blocks += 1;
        }
    }
    assert_eq!(t.resident_bytes(), 0);
    assert!(peak_resident <= config.bytes(), "{peak_resident} > {}", config.bytes());
    assert_eq!(deck.cache().misses(), 0);
    assert_eq!(silent_blocks, 0);
    assert!(t.faults().is_empty());
    let (live, _) = t.memory();
    assert!(live > 40 * config.bytes(), "the track is far larger than the cache");
}

fn a_deck_plays_a_swapped_take_list(m: &Maker) {
    let mut t = m.tape(200_000);
    t.record(0, 0.0, &noise(20_000, 60), |_| 1.0, WriteModel::Resampled);
    let mut deck = t.deck(CacheConfig::default());
    let mut out = vec![[0.0; 2]; 20_000];
    deck.read_block_loading(t.store(), 0.0, |_| 1.0, &mut out);
    assert_eq!(out, t.play(0.0, 20_000, |_| 1.0));
    t.erase(0);
    t.record(1, 0.0, &noise(20_000, 61), |_| 1.0, WriteModel::Resampled);
    let old = deck.swap_tracks(t.snapshot());
    assert_eq!(old[0].takes.len(), 1);
    deck.reset_style();
    deck.read_block_loading(t.store(), 0.0, |_| 1.0, &mut out);
    assert_eq!(out, t.play(0.0, 20_000, |_| 1.0));
}
