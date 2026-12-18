use crate::store::{ChunkId, ChunkStore, FRAME_BYTES, STREAM_BLOCK, sync_dir};
use crate::track::Track;
use reel_dsp::Frame;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 4] = b"RLPS";
const VERSION: u32 = 1;
/// Header: magic, format version, track, 1 when the pass replaces what is on the track (0 when
/// it adds to it), the first and one-past-last tape positions
/// written (synced on the first write and then now and then; recovery takes the end from the
/// file's length), and the chunk the pass was stored as (all ones until then), all little-endian.
/// Frames follow at `PASS_HEADER + position * 8`.
pub const PASS_HEADER: u64 = 40;
const NOT_STORED: u64 = u64::MAX;
pub const PASS_EXT: &str = "pass";

/// One recording pass as it is recorded: a file indexed by tape position, so writes in any
/// direction land in place and a crash leaves everything synced so far readable. Positions
/// never written read as silence; a position written twice in one pass holds the sum, as the
/// head records over what it just recorded.
pub struct PassFile {
    path: PathBuf,
    file: File,
    track: usize,
    replace: bool,
    lo: i64,
    hi: i64,
    peak: f32,
    written: u64,
    stored: Option<ChunkId>,
    bytes: Vec<u8>,
    old: Vec<u8>,
}

fn bad(path: &Path, why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("{}: {why}", path.display()))
}

/// Pass files left in `dir`, oldest name first.
pub fn pass_files(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut v = Vec::new();
    match fs::read_dir(dir) {
        Ok(entries) => {
            for e in entries {
                let p = e?.path();
                if p.extension().is_some_and(|x| x == PASS_EXT) {
                    v.push(p);
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    v.sort();
    Ok(v)
}

impl PassFile {
    /// A new, empty pass for `track` in `dir`, named after the first free number. With
    /// `replace` it will take the place of what is on the track.
    pub fn create(dir: &Path, track: usize, replace: bool) -> io::Result<PassFile> {
        fs::create_dir_all(dir)?;
        let used: Vec<u64> = pass_files(dir)?
            .iter()
            .filter_map(|p| p.file_stem()?.to_str()?.strip_prefix("pass-")?.parse().ok())
            .collect();
        let n = used.iter().max().map_or(1, |m| m + 1);
        let path = dir.join(format!("pass-{n:06}.{PASS_EXT}"));
        let file = OpenOptions::new().read(true).write(true).create_new(true).open(&path)?;
        let mut p = PassFile {
            path,
            file,
            track,
            replace,
            lo: 0,
            hi: 0,
            peak: 0.0,
            written: 0,
            stored: None,
            bytes: Vec::new(),
            old: Vec::new(),
        };
        p.write_header()?;
        p.file.sync_all()?;
        sync_dir(dir)?;
        Ok(p)
    }

    /// Opens a pass left by an earlier run, for recovery.
    pub fn open(path: &Path) -> io::Result<PassFile> {
        let mut file = OpenOptions::new().read(true).write(true).open(path)?;
        let mut h = [0u8; PASS_HEADER as usize];
        file.read_exact(&mut h).map_err(|_| bad(path, "not a recording pass"))?;
        if &h[0..4] != MAGIC {
            return Err(bad(path, "not a recording pass"));
        }
        let word = |i: usize| u32::from_le_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]);
        let long = |i: usize| i64::from_le_bytes(h[i..i + 8].try_into().unwrap_or([0; 8]));
        if word(4) != VERSION {
            return Err(bad(path, "pass format not supported"));
        }
        let (track, lo, hi) = (word(8) as usize, long(16), long(24));
        if track >= crate::TRACKS || lo < 0 || hi < lo || hi > 1 << 40 {
            return Err(bad(path, "pass header out of range"));
        }
        let stored = Some(long(32) as u64).filter(|&v| v != NOT_STORED).map(ChunkId);
        let len = file.metadata()?.len().saturating_sub(PASS_HEADER) / FRAME_BYTES as u64;
        let hi = if hi > lo { hi.max(len.min(1 << 40) as i64) } else { hi };
        Ok(PassFile {
            path: path.to_path_buf(),
            file,
            track,
            replace: word(12) & 1 == 1,
            lo,
            hi,
            peak: 0.0,
            written: 0,
            stored,
            bytes: Vec::new(),
            old: Vec::new(),
        })
    }

    fn write_header(&mut self) -> io::Result<()> {
        let mut h = [0u8; PASS_HEADER as usize];
        h[0..4].copy_from_slice(MAGIC);
        h[4..8].copy_from_slice(&VERSION.to_le_bytes());
        h[8..12].copy_from_slice(&(self.track as u32).to_le_bytes());
        h[12..16].copy_from_slice(&(self.replace as u32).to_le_bytes());
        h[16..24].copy_from_slice(&self.lo.to_le_bytes());
        h[24..32].copy_from_slice(&self.hi.to_le_bytes());
        h[32..40].copy_from_slice(&self.stored.map_or(NOT_STORED, |c| c.0).to_le_bytes());
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&h)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn track(&self) -> usize {
        self.track
    }

    /// Whether the pass takes the place of what is on the track.
    pub fn replaces(&self) -> bool {
        self.replace
    }

    /// Tape range written so far.
    pub fn range(&self) -> (i64, i64) {
        (self.lo, self.hi)
    }

    pub fn is_empty(&self) -> bool {
        self.hi <= self.lo
    }

    /// The chunk this pass was stored as, once it has been.
    pub fn stored(&self) -> Option<ChunkId> {
        self.stored
    }

    /// Notes durably that the pass is now chunk `id`, so recovery after a crash before the
    /// file is deleted does not add it twice.
    pub fn mark_stored(&mut self, id: ChunkId) -> io::Result<()> {
        self.stored = Some(id);
        self.sync()
    }

    /// Loudest sample written.
    pub fn peak(&self) -> f32 {
        self.peak
    }

    /// Frames written, counting a frame written twice twice.
    pub fn written(&self) -> u64 {
        self.written
    }

    /// Adds `frames` at tape positions `start..` to what the pass holds there.
    pub fn write(&mut self, start: i64, frames: &[Frame]) -> io::Result<()> {
        if frames.is_empty() || start < 0 {
            return Ok(());
        }
        let end = start + frames.len() as i64;
        let (a, b) = (start.max(self.lo), end.min(self.hi));
        self.old.clear();
        self.old.resize(frames.len() * FRAME_BYTES, 0);
        if !self.is_empty() && a < b {
            let at = (a - start) as usize * FRAME_BYTES;
            let len = (b - a) as usize * FRAME_BYTES;
            self.file.seek(SeekFrom::Start(PASS_HEADER + a as u64 * FRAME_BYTES as u64))?;
            self.file.read_exact(&mut self.old[at..at + len])?;
        }
        self.bytes.clear();
        for (f, o) in frames.iter().zip(self.old.as_chunks::<FRAME_BYTES>().0) {
            let l = f[0] + f32::from_le_bytes([o[0], o[1], o[2], o[3]]);
            let r = f[1] + f32::from_le_bytes([o[4], o[5], o[6], o[7]]);
            self.peak = self.peak.max(l.abs()).max(r.abs());
            self.bytes.extend_from_slice(&l.to_le_bytes());
            self.bytes.extend_from_slice(&r.to_le_bytes());
        }
        self.file.seek(SeekFrom::Start(PASS_HEADER + start as u64 * FRAME_BYTES as u64))?;
        self.file.write_all(&self.bytes)?;
        if self.is_empty() {
            (self.lo, self.hi) = (start, end);
            self.write_header()?;
            self.file.sync_data()?;
        } else {
            (self.lo, self.hi) = (self.lo.min(start), self.hi.max(end));
        }
        self.written += frames.len() as u64;
        Ok(())
    }

    /// Makes what is written so far durable, range included.
    pub fn sync(&mut self) -> io::Result<()> {
        self.write_header()?;
        self.file.sync_data()
    }

    /// Reads positions `start..start + out.len()`; anything not written is silence.
    pub fn read(&mut self, start: i64, out: &mut [Frame]) -> io::Result<()> {
        out.fill([0.0; 2]);
        let len = self.file.metadata()?.len();
        let first = PASS_HEADER + start.max(0) as u64 * FRAME_BYTES as u64;
        if start < 0 || first >= len {
            return Ok(());
        }
        let n = (((len - first) / FRAME_BYTES as u64) as usize).min(out.len());
        self.bytes.resize(n * FRAME_BYTES, 0);
        self.file.seek(SeekFrom::Start(first))?;
        self.file.read_exact(&mut self.bytes)?;
        for (o, b) in out.iter_mut().zip(self.bytes.as_chunks::<FRAME_BYTES>().0) {
            *o = [f32::from_le_bytes([b[0], b[1], b[2], b[3]]), f32::from_le_bytes([b[4], b[5], b[6], b[7]])];
        }
        Ok(())
    }

    /// Stores the pass as one new chunk, with what is on `track` across its range added unless
    /// it replaces that, and returns it with any chunk of the old material that could not be read (played as silence).
    pub fn commit(
        &mut self,
        store: &dyn ChunkStore,
        track: &Track,
    ) -> io::Result<(ChunkId, Vec<(ChunkId, io::Error)>)> {
        let (lo, hi) = (self.lo, self.hi);
        let mut faults = Vec::new();
        let mut pass = vec![[0.0f32; 2]; STREAM_BLOCK];
        let id = store.create_streamed((hi - lo) as u64, &mut |offset, block| {
            let at = lo + offset as i64;
            if self.replace {
                return self.read(at, block);
            }
            if let Err(e) = track.read_range(store, at, block) {
                faults.push(e);
            }
            let p = &mut pass[..block.len()];
            self.read(at, p)?;
            for (o, f) in block.iter_mut().zip(p.iter()) {
                o[0] += f[0];
                o[1] += f[1];
            }
            Ok(())
        })?;
        Ok((id, faults))
    }

    /// Deletes the pass file (its audio is in a chunk the manifest names).
    pub fn remove(self) -> io::Result<()> {
        let path = self.path.clone();
        drop(self);
        fs::remove_file(&path)?;
        if let Some(dir) = path.parent() {
            sync_dir(dir)?;
        }
        Ok(())
    }
}
