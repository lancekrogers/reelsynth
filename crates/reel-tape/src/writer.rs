use crate::live::{LiveStatus, Rec, ToWorkers};
use crate::pass::PassFile;
use crate::store::{ChunkId, ChunkStore};
use crate::track::{Take, Track};
use reel_dsp::Frame;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// How often a pass being recorded is made durable.
pub const SYNC_EVERY: Duration = Duration::from_secs(1);
const RUN: usize = 16_384;
const PER_STEP: usize = 1 << 17;

/// What happened to a recording pass.
#[derive(Clone, Debug, PartialEq)]
pub enum WriterNote {
    /// The pass and what was under it are one new chunk; its file can go once the tape's
    /// manifest names the chunk.
    Committed {
        track: usize,
        start: i64,
        end: i64,
        chunk: ChunkId,
        peak: f32,
        pass: PathBuf,
        unread: usize,
        /// It took the place of what was there instead of adding to it.
        replaced: bool,
    },
    /// The head never moved over the tape while recording, so nothing was written.
    Empty {
        track: usize,
    },
    Failed {
        track: usize,
        error: String,
        pass: Option<PathBuf>,
    },
    /// The recording on `track` is over and every note about it has been sent.
    Ended {
        track: usize,
    },
}

/// Drains what the callback recorded into a pass file on disk, and at the end of a pass (or
/// at a loop wrap) stores it with the old material as a new chunk.
pub struct Writer {
    rx: mpsc::Receiver<ToWorkers>,
    ring: rtrb::Consumer<Rec>,
    notes: mpsc::Sender<WriterNote>,
    status: Arc<LiveStatus>,
    store: Option<Arc<dyn ChunkStore>>,
    dir: Option<PathBuf>,
    tracks: Arc<Vec<Track>>,
    own: Vec<(usize, Take)>,
    pass: Option<PassFile>,
    track: Option<usize>,
    replace: bool,
    failed: bool,
    run: Vec<Frame>,
    run_start: i64,
    run_last: i64,
    run_dir: i64,
    synced: Instant,
    alive: bool,
}

impl Writer {
    pub(crate) fn new(
        rx: mpsc::Receiver<ToWorkers>,
        ring: rtrb::Consumer<Rec>,
        notes: mpsc::Sender<WriterNote>,
        status: Arc<LiveStatus>,
    ) -> Writer {
        Writer {
            rx,
            ring,
            notes,
            status,
            store: None,
            dir: None,
            tracks: Arc::new(Vec::new()),
            own: Vec::new(),
            pass: None,
            track: None,
            replace: false,
            failed: false,
            run: Vec::with_capacity(RUN),
            run_start: 0,
            run_last: 0,
            run_dir: 0,
            synced: Instant::now(),
            alive: true,
        }
    }

    pub fn alive(&self) -> bool {
        self.alive || !self.ring.is_empty()
    }

    /// One round: messages, then what the ring holds. Returns whether anything was done.
    pub fn step(&mut self) -> bool {
        let mut work = false;
        loop {
            match self.rx.try_recv() {
                Ok(ToWorkers::Tape { store, tracks, dir, .. }) => {
                    self.store = Some(store);
                    self.dir = dir;
                    self.tracks = tracks;
                    self.own.clear();
                }
                Ok(ToWorkers::Tracks(t)) => {
                    self.own.retain(|(_, take)| !t.iter().any(|tr| tr.takes.iter().any(|k| k.chunk == take.chunk)));
                    self.tracks = t;
                }
                Ok(ToWorkers::Seek(_)) => {}
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.alive = false;
                    break;
                }
            }
            work = true;
        }
        let waiting = self.ring.slots();
        self.status.ring_high.fetch_max(waiting as u64, Relaxed);
        for _ in 0..waiting.min(PER_STEP) {
            let Ok(r) = self.ring.pop() else { break };
            self.take(r);
            work = true;
        }
        if self.synced.elapsed() >= SYNC_EVERY || (!self.alive && self.ring.is_empty()) {
            self.flush_run();
            if let Some(p) = &mut self.pass
                && let Err(e) = p.sync()
            {
                self.fail(e.to_string());
            }
            self.synced = Instant::now();
        }
        work
    }

    /// The output is going away: stores what was recorded as if the recording had ended, so the
    /// panel gets it now. If storing fails the pass stays on disk and the next load recovers it.
    pub fn close(&mut self) {
        self.flush_run();
        if let Some(p) = &mut self.pass
            && let Err(e) = p.sync()
        {
            self.fail(e.to_string());
        }
        if self.track.is_some() {
            self.commit();
            self.end();
        }
    }

    fn end(&mut self) {
        if let Some(track) = self.track.take() {
            let _ = self.notes.send(WriterNote::Ended { track });
        }
    }

    fn take(&mut self, r: Rec) {
        match r {
            Rec::Begin { track, replace } => {
                if self.track.is_some() {
                    self.commit();
                }
                self.track = Some(track);
                self.replace = replace;
                self.open();
            }
            Rec::Frame(p, f) => self.put(p, f),
            Rec::Boundary => {
                self.commit();
                self.open();
            }
            Rec::End => {
                self.commit();
                self.end();
            }
        }
    }

    fn open(&mut self) {
        let Some(track) = self.track else { return };
        self.failed = false;
        self.pass = None;
        let made = match &self.dir {
            Some(d) => PassFile::create(d, track, self.replace)
                .map_err(|e| format!("starting a recording in {}: {e}", d.display())),
            None => Err("this tape has no folder to record into".into()),
        };
        match made {
            Ok(p) => {
                self.pass = Some(p);
                self.synced = Instant::now();
            }
            Err(e) => self.fail(e),
        }
    }

    fn fail(&mut self, error: String) {
        if self.failed {
            return;
        }
        self.failed = true;
        let pass = self.pass.take().map(|p| p.path().to_path_buf());
        let _ = self.notes.send(WriterNote::Failed { track: self.track.unwrap_or(0), error, pass });
    }

    fn put(&mut self, p: i64, f: Frame) {
        if self.pass.is_none() {
            return;
        }
        let joins = !self.run.is_empty()
            && ((self.run_dir >= 0 && p == self.run_last + 1) || (self.run_dir <= 0 && p == self.run_last - 1));
        if !joins || self.run.len() >= RUN {
            self.flush_run();
            self.run_start = p;
            self.run_dir = 0;
        } else {
            self.run_dir = p - self.run_last;
        }
        self.run.push(f);
        self.run_last = p;
    }

    fn flush_run(&mut self) {
        if self.run.is_empty() {
            return;
        }
        let start = if self.run_dir < 0 {
            self.run.reverse();
            self.run_last
        } else {
            self.run_start
        };
        let result = match &mut self.pass {
            Some(pass) => pass.write(start, &self.run),
            None => Ok(()),
        };
        self.run.clear();
        if let Err(e) = result {
            self.fail(format!("recording to disk: {e}"));
        }
    }

    /// What is on `track` now as the writer knows it: the panel's take list plus its own
    /// commits the panel has not adopted yet.
    fn view(&self, track: usize) -> Track {
        let mut tr = self.tracks.get(track).cloned().unwrap_or_default();
        for (_, take) in self.own.iter().filter(|(t, _)| *t == track) {
            tr.cut_range(take.start, take.end());
            tr.insert(*take);
        }
        tr
    }

    fn commit(&mut self) {
        self.flush_run();
        let Some(track) = self.track else { return };
        let Some(mut pass) = self.pass.take() else { return };
        if pass.is_empty() {
            let _ = pass.remove();
            let _ = self.notes.send(WriterNote::Empty { track });
            return;
        }
        let Some(store) = self.store.clone() else {
            let _ = self.notes.send(WriterNote::Failed {
                track,
                error: "no tape to record onto".into(),
                pass: Some(pass.path().to_path_buf()),
            });
            return;
        };
        let (start, end) = pass.range();
        let view = self.view(track);
        let result = pass.sync().and_then(|_| pass.commit(&*store, &view));
        let path = pass.path().to_path_buf();
        let peak = pass.peak();
        let note = match result {
            Ok((chunk, unread)) => {
                if let Err(e) = pass.mark_stored(chunk) {
                    self.status.fault(Some(chunk), format!("noting the recording as stored: {e}"));
                }
                self.own.push((track, Take { start, len: end - start, chunk, offset: 0 }));
                for (id, e) in &unread {
                    self.status.fault(Some(*id), e.to_string());
                }
                let replaced = pass.replaces();
                WriterNote::Committed { track, start, end, chunk, peak, pass: path, unread: unread.len(), replaced }
            }
            Err(e) => WriterNote::Failed { track, error: format!("storing the recording: {e}"), pass: Some(path) },
        };
        let _ = self.notes.send(note);
    }
}
