//! The tape in real time: the callback side, the loader that reads blocks ahead of the head,
//! and the writer that streams a recording to disk, joined by lock-free rings. The callback
//! never frees, allocates, locks or waits: buffers and take lists travel back to the loader.

use crate::cache::{BlockCache, CacheConfig, Fault, block_buf, note_fault};
use crate::loader::Loader;
use crate::store::{ChunkId, ChunkStore};
use crate::track::Track;
use crate::writer::{Writer, WriterNote};
use reel_dsp::Frame;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

/// Loader to callback: a loaded block for a slot, forget every block, or new take lists.
pub enum ToAudio {
    Install {
        slot: usize,
        key: (ChunkId, u64),
        buf: Box<[Frame]>,
    },
    Clear,
    Tracks {
        tracks: Arc<Vec<Track>>,
        capacity: i64,
    },
    /// Move the head here; the blocks around it are loaded.
    Seek(f64),
}

/// Callback to loader: things to free away from the audio thread.
pub enum FromAudio {
    Buf(Box<[Frame]>),
    Tracks(Arc<Vec<Track>>),
}

/// Callback to writer: what the recorder wrote, in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rec {
    /// A recording on `track` starts. With `replace` it takes the place of what is there
    /// instead of adding to it.
    Begin {
        track: usize,
        replace: bool,
    },
    Frame(i64, Frame),
    /// A loop wrap: what came before is one pass, what follows the next.
    Boundary,
    End,
}

/// Panel to the workers.
pub enum ToWorkers {
    /// A tape to play and record: its audio, its take lists and where passes are written.
    Tape { store: Arc<dyn ChunkStore>, tracks: Arc<Vec<Track>>, capacity: i64, dir: Option<PathBuf> },
    /// The take lists changed (an edit, an undo, a committed recording).
    Tracks(Arc<Vec<Track>>),
    /// Move the head once the blocks there are loaded.
    Seek(f64),
}

pub const STOPPED: u8 = 0;
pub const COUNT_IN: u8 = 1;
pub const PLAYING: u8 = 2;
pub const NONE: u8 = u8::MAX;
/// Tape ends met by the head, as `LiveStatus::take_edge` reports them.
pub const EDGE_END: u8 = 1;
pub const EDGE_START: u8 = 2;

fn put_f64(a: &AtomicU64, v: f64) {
    a.store(v.to_bits(), Relaxed);
}

fn get_f64(a: &AtomicU64) -> f64 {
    f64::from_bits(a.load(Relaxed))
}

/// What the callback and the workers report, by atomics; faults from the workers under a
/// lock the callback never takes.
#[derive(Debug)]
pub struct LiveStatus {
    pub(crate) head: AtomicU64,
    pub(crate) motion: AtomicU64,
    pub(crate) speed: AtomicU64,
    pub(crate) state: AtomicU8,
    pub(crate) reverse: AtomicBool,
    pub(crate) armed: AtomicU8,
    pub(crate) still: AtomicBool,
    pub(crate) recording: AtomicU8,
    pub(crate) count: AtomicU32,
    pub(crate) loop_in: AtomicI64,
    pub(crate) loop_out: AtomicI64,
    pub(crate) looping: AtomicBool,
    pub(crate) brk: AtomicBool,
    pub(crate) trick_reverse: AtomicBool,
    pub(crate) chop: AtomicBool,
    pub(crate) heard: AtomicBool,
    pub(crate) edge: AtomicU8,
    pub(crate) misses: AtomicU64,
    pub(crate) lost: AtomicU64,
    pub(crate) ring_high: AtomicU64,
    pub(crate) rec_peak: AtomicU32,
    pub(crate) blocks: AtomicU64,
    pub(crate) loads: AtomicU64,
    pub(crate) leaked: AtomicU64,
    pub(crate) flushing: AtomicBool,
    faults: Mutex<Vec<Fault>>,
}

impl Default for LiveStatus {
    fn default() -> Self {
        LiveStatus {
            head: AtomicU64::new(0f64.to_bits()),
            motion: AtomicU64::new(0f64.to_bits()),
            speed: AtomicU64::new(1f64.to_bits()),
            state: AtomicU8::new(STOPPED),
            reverse: AtomicBool::new(false),
            armed: AtomicU8::new(NONE),
            still: AtomicBool::new(false),
            recording: AtomicU8::new(NONE),
            count: AtomicU32::new(0),
            loop_in: AtomicI64::new(-1),
            loop_out: AtomicI64::new(-1),
            looping: AtomicBool::new(false),
            brk: AtomicBool::new(false),
            trick_reverse: AtomicBool::new(false),
            chop: AtomicBool::new(false),
            heard: AtomicBool::new(false),
            edge: AtomicU8::new(0),
            misses: AtomicU64::new(0),
            lost: AtomicU64::new(0),
            ring_high: AtomicU64::new(0),
            rec_peak: AtomicU32::new(0),
            blocks: AtomicU64::new(0),
            loads: AtomicU64::new(0),
            leaked: AtomicU64::new(0),
            flushing: AtomicBool::new(false),
            faults: Mutex::new(Vec::new()),
        }
    }
}

fn track_of(v: u8) -> Option<usize> {
    (v != NONE).then_some(v as usize)
}

impl LiveStatus {
    /// Head position in tape frames.
    pub fn head(&self) -> f64 {
        get_f64(&self.head)
    }

    pub(crate) fn set_head(&self, h: f64) {
        put_f64(&self.head, h);
    }

    /// Tape frames the head moved per tape-rate frame at the end of the last block, signed.
    pub fn motion(&self) -> f64 {
        get_f64(&self.motion)
    }

    pub(crate) fn set_motion(&self, v: f64) {
        put_f64(&self.motion, v);
    }

    /// The speed setting, 1 for normal.
    pub fn speed(&self) -> f64 {
        get_f64(&self.speed)
    }

    pub(crate) fn set_speed(&self, v: f64) {
        put_f64(&self.speed, v);
    }

    /// `STOPPED`, `COUNT_IN` or `PLAYING`.
    pub fn state(&self) -> u8 {
        self.state.load(Relaxed)
    }

    pub fn reverse(&self) -> bool {
        self.reverse.load(Relaxed)
    }

    /// The track armed for recording, and whether the reels stay still.
    pub fn armed(&self) -> Option<(usize, bool)> {
        track_of(self.armed.load(Relaxed)).map(|t| (t, self.still.load(Relaxed)))
    }

    /// The track being recorded now.
    pub fn recording(&self) -> Option<usize> {
        track_of(self.recording.load(Relaxed))
    }

    /// Count-in beats still to come.
    pub fn count_in(&self) -> u32 {
        self.count.load(Relaxed)
    }

    /// Loop start and end in tape frames, and whether the loop is on.
    pub fn loop_points(&self) -> (Option<i64>, Option<i64>, bool) {
        let get = |a: &AtomicI64| Some(a.load(Relaxed)).filter(|v| *v >= 0);
        (get(&self.loop_in), get(&self.loop_out), self.looping.load(Relaxed))
    }

    pub fn breaking(&self) -> bool {
        self.brk.load(Relaxed)
    }

    pub fn trick_reverse(&self) -> bool {
        self.trick_reverse.load(Relaxed)
    }

    pub fn chopping(&self) -> bool {
        self.chop.load(Relaxed)
    }

    /// The recording under way takes everything heard, not the keys alone.
    pub fn recording_heard(&self) -> bool {
        self.heard.load(Relaxed)
    }

    /// The tape end the head ran into since the last call, if any.
    pub fn take_edge(&self) -> Option<u8> {
        Some(self.edge.swap(0, Relaxed)).filter(|e| *e != 0)
    }

    /// Reads that found a block not yet loaded (played as silence).
    pub fn misses(&self) -> u64 {
        self.misses.load(Relaxed)
    }

    /// Recorded frames lost because the writer fell behind.
    pub fn lost(&self) -> u64 {
        self.lost.load(Relaxed)
    }

    /// The most recorded frames that ever waited in the ring for the writer.
    pub fn ring_high(&self) -> u64 {
        self.ring_high.load(Relaxed)
    }

    /// Loudest sample sent to the tape since recording started.
    pub fn rec_peak(&self) -> f32 {
        f32::from_bits(self.rec_peak.load(Relaxed))
    }

    pub fn blocks(&self) -> u64 {
        self.blocks.load(Relaxed)
    }

    /// Blocks the loader has read from disk.
    /// Buffers the callback could not hand back (the loader stopped taking them).
    pub fn leaked(&self) -> u64 {
        self.leaked.load(Relaxed)
    }

    pub fn loads(&self) -> u64 {
        self.loads.load(Relaxed)
    }

    /// The recorder is still writing the last frames of a pass.
    pub fn flushing(&self) -> bool {
        self.flushing.load(Relaxed)
    }

    pub(crate) fn fault(&self, chunk: Option<ChunkId>, message: String) {
        if let Ok(mut f) = self.faults.lock() {
            note_fault(&mut f, chunk, message);
        }
    }

    /// Problems the loader and writer met since the last call.
    pub fn take_faults(&self) -> Vec<Fault> {
        self.faults.lock().map(|mut f| std::mem::take(&mut *f)).unwrap_or_default()
    }
}

/// Sizes of the link.
#[derive(Clone, Copy, Debug)]
pub struct LiveConfig {
    pub cache: CacheConfig,
    /// Block buffers the loader keeps for loading while the callback holds the rest.
    pub spare: usize,
    /// Recorded tape frames the ring to the writer holds.
    pub ring: usize,
}

impl Default for LiveConfig {
    /// The default cache, 16 spare blocks, and two seconds of recording at speed 4.
    fn default() -> Self {
        LiveConfig { cache: CacheConfig::default(), spare: 16, ring: 2 * 4 * crate::RATE as usize }
    }
}

/// The callback's ends of the link.
pub struct LiveAudio {
    pub(crate) cache: Option<BlockCache>,
    pub(crate) from_loader: rtrb::Consumer<ToAudio>,
    pub(crate) to_loader: rtrb::Producer<FromAudio>,
    pub(crate) rec: rtrb::Producer<Rec>,
    pub(crate) status: Arc<LiveStatus>,
}

/// The panel's ends of the link.
pub struct LivePanel {
    to_loader: mpsc::Sender<ToWorkers>,
    to_writer: mpsc::Sender<ToWorkers>,
    notes: mpsc::Receiver<WriterNote>,
    pub status: Arc<LiveStatus>,
}

impl LivePanel {
    pub fn send(&self, msg: impl Fn() -> ToWorkers) {
        let _ = self.to_loader.send(msg());
        let _ = self.to_writer.send(msg());
    }

    pub fn set_tape(&self, store: Arc<dyn ChunkStore>, tracks: Arc<Vec<Track>>, capacity: i64, dir: Option<PathBuf>) {
        self.send(|| ToWorkers::Tape { store: store.clone(), tracks: tracks.clone(), capacity, dir: dir.clone() });
    }

    pub fn set_tracks(&self, tracks: Arc<Vec<Track>>) {
        self.send(|| ToWorkers::Tracks(tracks.clone()));
    }

    /// Moves the head to `pos` once the audio there is loaded.
    pub fn seek(&self, pos: f64) {
        let _ = self.to_loader.send(ToWorkers::Seek(pos));
    }

    /// What the writer finished since the last call.
    pub fn notes(&self) -> Vec<WriterNote> {
        self.notes.try_iter().collect()
    }
}

/// The loader and the writer, run by threads (`spawn`) or stepped by a test (`pump`).
pub struct Workers {
    pub loader: Loader,
    pub writer: Writer,
}

const POLL: Duration = Duration::from_millis(2);

impl Workers {
    /// One pass of each: load what the head needs next, write what was recorded.
    pub fn pump(&mut self) -> bool {
        let a = self.loader.step();
        let b = self.writer.step();
        a || b
    }

    /// Runs the loader and the writer on their own threads until the panel's end is dropped.
    pub fn spawn(self) -> std::io::Result<Threads> {
        let stop = Arc::new(AtomicBool::new(false));
        let Workers { mut loader, mut writer } = self;
        let flag = stop.clone();
        let a = std::thread::Builder::new().name("tape-loader".into()).spawn(move || {
            while !flag.load(Relaxed) && loader.alive() {
                if !loader.step() {
                    std::thread::sleep(POLL);
                }
            }
        })?;
        let flag = stop.clone();
        let b = std::thread::Builder::new().name("tape-writer".into()).spawn(move || {
            while !flag.load(Relaxed) && writer.alive() {
                if !writer.step() {
                    std::thread::sleep(POLL);
                }
            }
            while writer.step() {}
            writer.close();
        })?;
        Ok(Threads { stop, handles: vec![a, b] })
    }
}

/// Worker threads; stopped and joined when dropped.
pub struct Threads {
    stop: Arc<AtomicBool>,
    handles: Vec<JoinHandle<()>>,
}

impl Threads {
    /// True while both threads run.
    pub fn alive(&self) -> bool {
        self.handles.iter().all(|h| !h.is_finished())
    }
}

impl Drop for Threads {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        for h in self.handles.drain(..) {
            let _ = h.join();
        }
    }
}

/// Makes the three ends of a link. Every block buffer is allocated here.
pub fn link(config: LiveConfig) -> (LivePanel, LiveAudio, Workers) {
    let status = Arc::new(LiveStatus::default());
    let cache = BlockCache::new(config.cache);
    let slots = cache.slots();
    let block = cache.block_frames();
    let (to_audio, from_loader) = rtrb::RingBuffer::new(256);
    let (to_loader, back) = rtrb::RingBuffer::new(slots + config.spare + 64);
    let (rec, ring) = rtrb::RingBuffer::new(config.ring.max(1024));
    let (load_tx, load_rx) = mpsc::channel();
    let (write_tx, write_rx) = mpsc::channel();
    let (note_tx, notes) = mpsc::channel();
    let spare = (0..config.spare).map(|_| block_buf(block)).collect();
    let loader = Loader::new(load_rx, to_audio, back, status.clone(), slots, block, spare);
    let writer = Writer::new(write_rx, ring, note_tx, status.clone());
    let audio = LiveAudio { cache: Some(cache), from_loader, to_loader, rec, status: status.clone() };
    let panel = LivePanel { to_loader: load_tx, to_writer: write_tx, notes, status };
    (panel, audio, Workers { loader, writer })
}
