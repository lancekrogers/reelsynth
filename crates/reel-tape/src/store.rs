use reel_dsp::Frame;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Identifies one immutable piece of recorded audio inside a tape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChunkId(pub u64);

pub const FRAME_BYTES: usize = 8;
const MAGIC: &[u8; 4] = b"RLCK";
const VERSION: u32 = 1;
pub const HEADER_BYTES: usize = 16;
const CHUNK_EXT: &str = "chunk";
const TEMP_EXT: &str = "tmp";
const OPEN_HANDLES: usize = 32;
/// Frames filled at once when a chunk is made a block at a time.
pub const STREAM_BLOCK: usize = 1 << 16;

/// Where chunk audio lives. Chunks are written once and never changed.
pub trait ChunkStore: Send + Sync {
    fn create(&self, frames: &[Frame]) -> io::Result<ChunkId>;
    /// Makes a chunk of `len` frames that `fill(offset, block)` supplies a block at a time, so
    /// a long chunk never has to be held in memory whole.
    fn create_streamed(
        &self,
        len: u64,
        fill: &mut dyn FnMut(u64, &mut [Frame]) -> io::Result<()>,
    ) -> io::Result<ChunkId> {
        let mut v = vec![[0.0f32; 2]; len as usize];
        for (k, block) in v.chunks_mut(STREAM_BLOCK).enumerate() {
            fill((k * STREAM_BLOCK) as u64, block)?;
        }
        self.create(&v)
    }
    /// Frames the chunk declares.
    fn frames(&self, id: ChunkId) -> io::Result<u64>;
    /// Copies frames from `offset` into `out` and returns how many the chunk really holds
    /// there; the rest of `out` is zeroed.
    fn read(&self, id: ChunkId, offset: u64, out: &mut [Frame]) -> io::Result<usize>;
    fn remove(&self, id: ChunkId) -> io::Result<()>;
    fn ids(&self) -> io::Result<Vec<ChunkId>>;
    /// Bytes of audio the store itself keeps in memory.
    fn resident_bytes(&self) -> usize;
    /// Ensures ids handed out from now on are above `id`.
    fn reserve(&self, id: ChunkId);
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn not_found(id: ChunkId) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("chunk {} does not exist", id.0))
}

fn bump(next: &AtomicU64, id: ChunkId) {
    next.fetch_max(id.0 + 1, Ordering::SeqCst);
}

#[derive(Default)]
pub struct MemStore {
    chunks: Mutex<HashMap<ChunkId, Arc<[Frame]>>>,
    next: AtomicU64,
}

impl MemStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl ChunkStore for MemStore {
    fn create(&self, frames: &[Frame]) -> io::Result<ChunkId> {
        let id = ChunkId(self.next.fetch_add(1, Ordering::SeqCst));
        lock(&self.chunks).insert(id, frames.into());
        Ok(id)
    }

    fn frames(&self, id: ChunkId) -> io::Result<u64> {
        lock(&self.chunks).get(&id).map(|c| c.len() as u64).ok_or_else(|| not_found(id))
    }

    fn read(&self, id: ChunkId, offset: u64, out: &mut [Frame]) -> io::Result<usize> {
        out.fill([0.0; 2]);
        let chunks = lock(&self.chunks);
        let c = chunks.get(&id).ok_or_else(|| not_found(id))?;
        let from = (offset as usize).min(c.len());
        let n = (c.len() - from).min(out.len());
        out[..n].copy_from_slice(&c[from..from + n]);
        Ok(n)
    }

    fn remove(&self, id: ChunkId) -> io::Result<()> {
        lock(&self.chunks).remove(&id);
        Ok(())
    }

    fn ids(&self) -> io::Result<Vec<ChunkId>> {
        let mut v: Vec<ChunkId> = lock(&self.chunks).keys().copied().collect();
        v.sort();
        Ok(v)
    }

    fn resident_bytes(&self) -> usize {
        lock(&self.chunks).values().map(|c| c.len() * FRAME_BYTES).sum()
    }

    fn reserve(&self, id: ChunkId) {
        bump(&self.next, id);
    }
}

struct Handle {
    file: File,
    declared: u64,
    present: u64,
}

/// Chunk files in one folder: a 16-byte header (magic, format version, frame count) then
/// little-endian stereo f32 frames. Each file is written to a temporary name, synced and
/// renamed, so a finished chunk is never seen half written.
pub struct DiskStore {
    dir: PathBuf,
    next: AtomicU64,
    handles: Mutex<HashMap<ChunkId, Handle>>,
}

/// Makes a rename in `dir` last through a power cut. Windows refuses to open a folder for this,
/// and its file system keeps its own journal of renames, so there the folder need only exist.
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    if cfg!(windows) {
        return fs::metadata(dir).map(|_| ());
    }
    File::open(dir)?.sync_all()
}

/// Writes `bytes` to `path` through a temporary file, synced, renamed and the folder synced. A
/// write that fails leaves no temporary file behind.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| io::Error::other("path has no folder"))?;
    let name = path.file_name().ok_or_else(|| io::Error::other("path has no file name"))?;
    let tmp = dir.join(format!(".{}.{TEMP_EXT}", name.to_string_lossy()));
    let written = File::create(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    if let Err(e) = written.and_then(|()| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    sync_dir(dir)
}

fn parse_name(path: &Path) -> Option<ChunkId> {
    if path.extension()? != CHUNK_EXT {
        return None;
    }
    path.file_stem()?.to_str()?.parse().ok().map(ChunkId)
}

impl DiskStore {
    pub fn open(dir: &Path) -> io::Result<DiskStore> {
        fs::create_dir_all(dir)?;
        let store = DiskStore { dir: dir.to_path_buf(), next: AtomicU64::new(1), handles: Mutex::new(HashMap::new()) };
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            let stem = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.trim_start_matches('.').parse().ok());
            if let Some(n) = stem {
                bump(&store.next, ChunkId(n));
            }
        }
        Ok(store)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn path(&self, id: ChunkId) -> PathBuf {
        self.dir.join(format!("{}.{CHUNK_EXT}", id.0))
    }

    /// Unfinished chunk files left by an interrupted write.
    pub fn leftovers(&self) -> io::Result<Vec<PathBuf>> {
        let mut v = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == TEMP_EXT) {
                v.push(path);
            }
        }
        v.sort();
        Ok(v)
    }

    fn open_handle(&self, id: ChunkId) -> io::Result<Handle> {
        let path = self.path(id);
        let mut file = File::open(&path)
            .map_err(|e| if e.kind() == io::ErrorKind::NotFound { not_found(id) } else { with_path(e, &path) })?;
        let len = file.metadata()?.len();
        let mut h = [0u8; HEADER_BYTES];
        file.read_exact(&mut h).map_err(|_| bad_header(&path))?;
        if &h[0..4] != MAGIC {
            return Err(bad_header(&path));
        }
        let version = u32::from_le_bytes([h[4], h[5], h[6], h[7]]);
        if version != VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: chunk format {version} is not supported", path.display()),
            ));
        }
        let declared = u64::from_le_bytes(h[8..16].try_into().unwrap_or([0; 8]));
        let present = (len.saturating_sub(HEADER_BYTES as u64) / FRAME_BYTES as u64).min(declared);
        Ok(Handle { file, declared, present })
    }

    fn with_handle<R>(&self, id: ChunkId, f: impl FnOnce(&mut Handle) -> io::Result<R>) -> io::Result<R> {
        let mut handles = lock(&self.handles);
        if !handles.contains_key(&id) {
            let h = self.open_handle(id)?;
            if handles.len() >= OPEN_HANDLES
                && let Some(k) = handles.keys().next().copied()
            {
                handles.remove(&k);
            }
            handles.insert(id, h);
        }
        match handles.get_mut(&id) {
            Some(h) => f(h),
            None => Err(not_found(id)),
        }
    }
}

fn with_path(e: io::Error, path: &Path) -> io::Error {
    io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

fn bad_header(path: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("{}: not a chunk file", path.display()))
}

impl ChunkStore for DiskStore {
    fn create(&self, frames: &[Frame]) -> io::Result<ChunkId> {
        self.create_streamed(frames.len() as u64, &mut |offset, block| {
            let at = offset as usize;
            block.copy_from_slice(&frames[at..at + block.len()]);
            Ok(())
        })
    }

    fn create_streamed(
        &self,
        len: u64,
        fill: &mut dyn FnMut(u64, &mut [Frame]) -> io::Result<()>,
    ) -> io::Result<ChunkId> {
        let id = ChunkId(self.next.fetch_add(1, Ordering::SeqCst));
        let path = self.path(id);
        let tmp = self.dir.join(format!(".{}.{TEMP_EXT}", id.0));
        let mut write = || -> io::Result<()> {
            let mut w = io::BufWriter::with_capacity(1 << 20, File::create(&tmp)?);
            w.write_all(MAGIC)?;
            w.write_all(&VERSION.to_le_bytes())?;
            w.write_all(&len.to_le_bytes())?;
            let mut block = vec![[0.0f32; 2]; STREAM_BLOCK.min(len as usize)];
            let mut done = 0u64;
            while done < len {
                let n = (len - done).min(STREAM_BLOCK as u64) as usize;
                fill(done, &mut block[..n])?;
                for f in &block[..n] {
                    w.write_all(&f[0].to_le_bytes())?;
                    w.write_all(&f[1].to_le_bytes())?;
                }
                done += n as u64;
            }
            let f = w.into_inner().map_err(|e| e.into_error())?;
            f.sync_all()?;
            drop(f);
            fs::rename(&tmp, &path)?;
            sync_dir(&self.dir)
        };
        if let Err(e) = write() {
            let _ = fs::remove_file(&tmp);
            return Err(with_path(e, &path));
        }
        Ok(id)
    }

    fn frames(&self, id: ChunkId) -> io::Result<u64> {
        self.with_handle(id, |h| Ok(h.declared))
    }

    fn read(&self, id: ChunkId, offset: u64, out: &mut [Frame]) -> io::Result<usize> {
        out.fill([0.0; 2]);
        self.with_handle(id, |h| {
            if offset >= h.present {
                return Ok(0);
            }
            let n = ((h.present - offset) as usize).min(out.len());
            h.file.seek(SeekFrom::Start(HEADER_BYTES as u64 + offset * FRAME_BYTES as u64))?;
            let mut bytes = [0u8; 4096];
            let mut done = 0;
            while done < n {
                let k = (n - done).min(bytes.len() / FRAME_BYTES);
                let buf = &mut bytes[..k * FRAME_BYTES];
                h.file.read_exact(buf)?;
                let (frames, _) = buf.as_chunks::<FRAME_BYTES>();
                for (o, b) in out[done..done + k].iter_mut().zip(frames) {
                    *o = [f32::from_le_bytes([b[0], b[1], b[2], b[3]]), f32::from_le_bytes([b[4], b[5], b[6], b[7]])];
                }
                done += k;
            }
            Ok(n)
        })
    }

    fn remove(&self, id: ChunkId) -> io::Result<()> {
        lock(&self.handles).remove(&id);
        let path = self.path(id);
        match fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(with_path(e, &path)),
            _ => Ok(()),
        }
    }

    fn ids(&self) -> io::Result<Vec<ChunkId>> {
        let mut v = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            if let Some(id) = parse_name(&entry?.path()) {
                v.push(id);
            }
        }
        v.sort();
        Ok(v)
    }

    fn resident_bytes(&self) -> usize {
        0
    }

    fn reserve(&self, id: ChunkId) {
        bump(&self.next, id);
    }
}
