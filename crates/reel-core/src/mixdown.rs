//! Recording the master out into a mixdown file, and playing one back. The callback only
//! pushes and pops frames on two rings; a worker (a thread, or a test's `step`) does the file
//! work: a WAV written as it goes, its header brought up to date every second, and moved over
//! the slot's file only once it is complete.

use crate::mixer::MixShared;
use reel_dsp::Frame;
use reel_dsp::wav;
use rtrb::{Consumer, Producer, RingBuffer};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

/// The longest mixdown, in seconds.
pub const MIXDOWN_SECONDS: u64 = 360;
/// Seconds of audio each ring holds.
const RING_SECONDS: usize = 4;
const HEADER: u64 = 44;

/// A command to the callback's side of the mixdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MixdownCmd {
    Record(bool),
    Play(bool),
}

/// The callback's side: frames out to the worker, frames back from it.
pub struct MixdownAudio {
    to_disk: Producer<Frame>,
    from_disk: Consumer<Frame>,
    limit: u64,
    recording: bool,
    playing: bool,
    pushed: u64,
    play: u64,
    shared: Arc<MixShared>,
}

/// Frames of a stopped playback cleared from the ring in one callback, at most.
const CLEAR: usize = 4096;

impl MixdownAudio {
    pub fn apply(&mut self, c: MixdownCmd) {
        match c {
            MixdownCmd::Record(on) if on != self.recording => {
                if on {
                    self.pushed = 0;
                    self.shared.recorded.store(0, Relaxed);
                    self.shared.full.store(false, Relaxed);
                    self.shared.takes.fetch_add(1, Release);
                }
                self.recording = on;
                self.shared.recording.store(on, Release);
            }
            MixdownCmd::Play(on) => {
                if on && !self.playing {
                    self.play = self.shared.plays.fetch_add(1, Release) + 1;
                }
                self.playing = on;
                self.shared.playing.store(on, Relaxed);
            }
            MixdownCmd::Record(_) => {}
        }
    }

    /// Sends the master out to the mixdown while it records.
    pub fn record(&mut self, frames: &[Frame]) {
        if !self.recording {
            return;
        }
        let room = (self.limit - self.pushed) as usize;
        let take = frames.len().min(room);
        let mut dropped = 0;
        for f in &frames[..take] {
            if self.to_disk.push(*f).is_err() {
                dropped += 1;
            }
        }
        self.pushed += (take - dropped) as u64;
        if dropped > 0 {
            self.shared.dropped.fetch_add(dropped as u64, Relaxed);
        }
        self.shared.recorded.store(self.pushed, Release);
        if self.pushed >= self.limit {
            self.shared.full.store(true, Relaxed);
            self.apply(MixdownCmd::Record(false));
        }
    }

    /// Adds the mixdown being played back to `out`, and to `alone`, as long, if it is given.
    pub fn play(&mut self, out: &mut [Frame], mut alone: Option<&mut [Frame]>) {
        if !self.playing {
            for _ in 0..CLEAR {
                if self.from_disk.pop().is_err() {
                    break;
                }
            }
            return;
        }
        let mut n = 0;
        for (k, o) in out.iter_mut().enumerate() {
            match self.from_disk.pop() {
                Ok(f) => {
                    if let Some(a) = alone.as_deref_mut() {
                        a[k][0] += f[0];
                        a[k][1] += f[1];
                    }
                    o[0] += f[0];
                    o[1] += f[1];
                    n += 1;
                }
                Err(_) => {
                    if self.shared.play_ended.load(Acquire) >= self.play {
                        self.apply(MixdownCmd::Play(false));
                    }
                    break;
                }
            }
        }
        self.shared.played.fetch_add(n, Relaxed);
    }
}

/// What the panel asks of the worker.
#[derive(Debug)]
pub enum Order {
    /// Start writing what the callback sends into `temp`, moved to `dest` when finished.
    Record {
        temp: PathBuf,
        dest: PathBuf,
        rate: u32,
        /// The count of takes once the callback starts this one.
        take: u64,
    },
    /// Finish once the callback has stopped and everything it sent is written.
    Finish,
    Play {
        path: PathBuf,
        /// The count of playbacks once the callback starts this one.
        play: u64,
    },
    StopPlay,
}

/// What the worker tells the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum MixNote {
    Stored {
        path: PathBuf,
        frames: u64,
    },
    /// Nothing was recorded; the slot's file is as it was.
    Empty,
    Failed(String),
}

struct Writing {
    file: File,
    temp: PathBuf,
    dest: PathBuf,
    rate: u32,
    take: u64,
    frames: u64,
    synced: u64,
    finishing: bool,
}

struct Playing {
    file: File,
    left: u64,
    play: u64,
}

/// The worker's side.
pub struct MixdownWorker {
    from_audio: Consumer<Frame>,
    to_audio: Producer<Frame>,
    orders: Receiver<Order>,
    notes: Sender<MixNote>,
    shared: Arc<MixShared>,
    writing: Option<Writing>,
    playing: Option<Playing>,
    buf: Vec<u8>,
    closed: bool,
}

/// The panel's side.
pub struct MixdownPanel {
    orders: Sender<Order>,
    notes: Receiver<MixNote>,
    pub shared: Arc<MixShared>,
}

impl MixdownPanel {
    pub fn send(&self, o: Order) {
        let _ = self.orders.send(o);
    }

    /// Starts writing a mixdown; send `MixdownCmd::Record(true)` to the callback after it.
    pub fn record(&self, temp: PathBuf, dest: PathBuf, rate: u32) {
        let take = self.shared.takes.load(Acquire) + 1;
        self.shared.full.store(false, Release);
        self.send(Order::Record { temp, dest, rate, take });
    }

    /// Starts reading a mixdown out; send `MixdownCmd::Play(true)` to the callback after it.
    /// Returns the playback's number: it has ended once `play_ended` reaches it.
    pub fn play(&self, path: PathBuf) -> u64 {
        let play = self.shared.plays.load(Acquire) + 1;
        self.send(Order::Play { path, play });
        play
    }

    /// Whether playback `play` has been heard to its end: the callback started it, the worker
    /// sent its last frame and the callback has played them all.
    pub fn ended(&self, play: u64) -> bool {
        let s = &self.shared;
        s.play_ended.load(Acquire) >= play && s.plays.load(Acquire) >= play && !s.playing.load(Acquire)
    }

    pub fn notes(&self) -> Vec<MixNote> {
        self.notes.try_iter().collect()
    }
}

/// The three sides of a mixdown at `rate` frames a second.
pub fn mixdown_link(rate: u32, shared: Arc<MixShared>) -> (MixdownPanel, MixdownAudio, MixdownWorker) {
    let ring = rate as usize * RING_SECONDS;
    let (to_disk, from_audio) = RingBuffer::new(ring);
    let (to_audio, from_disk) = RingBuffer::new(ring);
    let (orders_tx, orders) = channel();
    let (notes, notes_rx) = channel();
    let audio = MixdownAudio {
        to_disk,
        from_disk,
        limit: MIXDOWN_SECONDS * rate as u64,
        recording: false,
        playing: false,
        pushed: 0,
        play: 0,
        shared: shared.clone(),
    };
    let worker = MixdownWorker {
        from_audio,
        to_audio,
        orders,
        notes,
        shared: shared.clone(),
        writing: None,
        playing: None,
        buf: Vec::new(),
        closed: false,
    };
    (MixdownPanel { orders: orders_tx, notes: notes_rx, shared }, audio, worker)
}

fn patch(file: &mut File, rate: u32, frames: u64) -> io::Result<()> {
    file.seek(SeekFrom::Start(0))?;
    file.write_all(&wav::header(true, 32, rate, frames))?;
    file.seek(SeekFrom::End(0))?;
    file.sync_data()
}

impl MixdownWorker {
    /// One round of work; true if anything was done.
    pub fn step(&mut self) -> bool {
        if self.from_audio.is_abandoned() && !self.closed {
            self.closed = true;
            if let Some(w) = self.writing.as_mut() {
                w.finishing = true;
            }
        }
        let mut did = self.orders_step();
        did |= self.write_step();
        did |= self.play_step();
        did
    }

    /// Whether the callback's side is gone and everything it sent is written.
    pub fn done(&self) -> bool {
        self.closed && self.writing.is_none()
    }

    fn orders_step(&mut self) -> bool {
        let mut did = false;
        loop {
            let o = match self.orders.try_recv() {
                Ok(o) => o,
                Err(TryRecvError::Empty) => return did,
                Err(TryRecvError::Disconnected) => return did,
            };
            did = true;
            match o {
                Order::Record { .. } if self.writing.is_some() => {
                    self.fail("the last mixdown is still being stored; try again in a moment".into());
                }
                Order::Record { temp, dest, rate, take } => {
                    match File::create(&temp).and_then(|mut f| f.write_all(&wav::header(true, 32, rate, 0)).map(|_| f))
                    {
                        Ok(file) => {
                            let finishing = self.closed;
                            self.writing =
                                Some(Writing { file, temp, dest, rate, take, frames: 0, synced: 0, finishing })
                        }
                        Err(e) => self.fail(format!("cannot start the mixdown file {}: {e}", temp.display())),
                    }
                }
                Order::Finish => {
                    if let Some(w) = self.writing.as_mut() {
                        w.finishing = true;
                    }
                }
                Order::Play { path, play } => {
                    self.end_play();
                    match File::open(&path).and_then(|mut f| {
                        let len = f.metadata()?.len();
                        f.seek(SeekFrom::Start(HEADER))?;
                        Ok(Playing { file: f, left: len.saturating_sub(HEADER) / 8, play })
                    }) {
                        Ok(p) => self.playing = Some(p),
                        Err(e) => {
                            self.shared.play_ended.fetch_max(play, Release);
                            self.fail(format!("cannot play {}: {e}", path.display()));
                        }
                    }
                }
                Order::StopPlay => self.end_play(),
            }
        }
    }

    fn end_play(&mut self) {
        if let Some(p) = self.playing.take() {
            self.shared.play_ended.fetch_max(p.play, Release);
        }
    }

    fn fail(&mut self, why: String) {
        let _ = self.notes.send(MixNote::Failed(why));
    }

    fn write_step(&mut self) -> bool {
        let Some(w) = self.writing.as_mut() else {
            if !self.shared.recording.load(Acquire) {
                while self.from_audio.pop().is_ok() {}
            }
            return false;
        };
        let started = self.shared.takes.load(Acquire) >= w.take;
        let stopped = self.closed || (started && !self.shared.recording.load(Acquire));
        let sent = self.shared.recorded.load(Acquire);
        self.buf.clear();
        let n = self.from_audio.slots();
        for _ in 0..n {
            if let Ok(f) = self.from_audio.pop() {
                self.buf.extend_from_slice(&f[0].to_le_bytes());
                self.buf.extend_from_slice(&f[1].to_le_bytes());
            }
        }
        let mut result = Ok(());
        let mut good = w.frames;
        if !self.buf.is_empty() {
            result = w.file.write_all(&self.buf);
            w.frames += n as u64;
            if result.is_ok() {
                good = w.frames;
            }
            if result.is_ok() && w.frames - w.synced >= w.rate as u64 {
                w.synced = w.frames;
                result = patch(&mut w.file, w.rate, w.frames);
            }
        }
        if let Err(e) = result {
            let mut w = self.writing.take().expect("writing");
            let why = format!("writing the mixdown {}: {e}", w.temp.display());
            w.frames = good;
            let _ = w.file.set_len(HEADER + w.frames * 8);
            let note = match finish(w) {
                MixNote::Stored { frames, .. } if frames > 0 => {
                    format!("{why}; what was recorded before it is kept ({frames} frames)")
                }
                _ => why,
            };
            self.fail(note);
            return true;
        }
        let complete = if self.closed { n == 0 } else { stopped && w.frames >= sent };
        if w.finishing && complete {
            let w = self.writing.take().expect("writing");
            let note = finish(w);
            let _ = self.notes.send(note);
            return true;
        }
        n > 0
    }

    fn play_step(&mut self) -> bool {
        let Some(p) = self.playing.as_mut() else { return false };
        let room = self.to_audio.slots().min(p.left as usize).min(16_384);
        if room == 0 {
            if p.left == 0 {
                self.end_play();
                return true;
            }
            return false;
        }
        self.buf.resize(room * 8, 0);
        if let Err(e) = p.file.read_exact(&mut self.buf) {
            self.end_play();
            self.fail(format!("reading the mixdown: {e}"));
            return true;
        }
        p.left -= room as u64;
        for b in self.buf.as_chunks::<8>().0 {
            let l = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            let r = f32::from_le_bytes([b[4], b[5], b[6], b[7]]);
            let _ = self.to_audio.push([l, r]);
        }
        true
    }

    /// Runs `step` on its own thread until the callback's side is dropped and the file is done.
    pub fn spawn(mut self) -> io::Result<std::thread::JoinHandle<()>> {
        std::thread::Builder::new().name("reelsynth-mixdown".into()).spawn(move || {
            while !self.done() {
                if !self.step() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            }
        })
    }
}

fn finish(mut w: Writing) -> MixNote {
    if w.frames == 0 {
        drop(w.file);
        let _ = std::fs::remove_file(&w.temp);
        return MixNote::Empty;
    }
    let done = patch(&mut w.file, w.rate, w.frames)
        .and_then(|_| w.file.sync_all())
        .and_then(|_| std::fs::rename(&w.temp, &w.dest))
        .and_then(|_| w.dest.parent().map_or(Ok(()), reel_tape::store::sync_dir));
    match done {
        Ok(()) => MixNote::Stored { path: w.dest, frames: w.frames },
        Err(e) => MixNote::Failed(format!("storing the mixdown {}: {e}", w.dest.display())),
    }
}

/// Makes a mixdown file that a crash left unfinished whole again: its header is set from what
/// the file holds and it is moved to `dest`. Returns its frames. One that holds no audio is
/// removed and `dest` is left as it was; one that is not a mixdown is renamed `.bad`.
pub fn repair(temp: &Path, dest: &Path) -> io::Result<u64> {
    let mut f = std::fs::OpenOptions::new().read(true).write(true).open(temp)?;
    let len = f.metadata()?.len();
    let mut head = [0u8; 44];
    if len < HEADER + 8 {
        drop(f);
        std::fs::remove_file(temp)?;
        return Ok(0);
    }
    f.read_exact(&mut head)?;
    let rate = u32::from_le_bytes([head[24], head[25], head[26], head[27]]);
    if &head[0..4] != b"RIFF" || rate == 0 {
        drop(f);
        let mut bad = temp.as_os_str().to_owned();
        bad.push(".bad");
        std::fs::rename(temp, &bad)?;
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a mixdown file; kept with .bad on its name"));
    }
    let frames = len.saturating_sub(HEADER) / 8;
    f.set_len(HEADER + frames * 8)?;
    patch(&mut f, rate, frames)?;
    f.sync_all()?;
    std::fs::rename(temp, dest)?;
    dest.parent().map_or(Ok(()), reel_tape::store::sync_dir)?;
    Ok(frames)
}
