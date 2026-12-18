use crate::bend::Bend;
use crate::chop::{Beat, Chop};
use crate::deck::Deck;
use crate::interp::Interp;
use crate::live::{COUNT_IN, EDGE_END, EDGE_START, FromAudio, LiveAudio, NONE, PLAYING, Rec, STOPPED, ToAudio};
use crate::recorder::{Recorder, Sink, WriteModel};
use crate::style::Style;
use crate::tape::RATE;
use reel_dsp::Frame;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

/// Slowest and fastest tape speed the speed control reaches (two octaves each way).
pub const MIN_SPEED: f64 = 0.25;
pub const MAX_SPEED: f64 = 4.0;
/// Speed of rewind and fast-forward.
pub const WIND: f64 = 4.0;
/// Fastest the head moves when scrubbed.
pub const MAX_SCRUB: f64 = 4.0;
/// Seconds a speed change takes to settle (time constant of the glide).
pub const GLIDE: f64 = 0.02;
/// Slowest the head moves while a scrub turn plays out, so it lands where the turn put it.
pub const MIN_SCRUB: f64 = 0.25;
/// Seconds a scrub turn takes to play out.
pub const SCRUB_TIME: f64 = 0.03;
/// Most frames processed at once; longer blocks are split.
pub const MAX_FRAMES: usize = 1024;
const FLUSH_PER_BLOCK: usize = 1024;
/// Ring slots kept free of frames so the start, end and loop marks of a pass always fit.
const CONTROL_ROOM: usize = 16;
/// Shortest loop that plays as a loop, in tape frames (50 ms).
pub const MIN_LOOP: i64 = RATE as i64 / 20;
const BREAK_FADE: f64 = 0.005;

/// A command to the tape transport. Positions are in tape frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TapeCmd {
    /// Start the tape, backwards if `reverse`; with a track armed, count in and record.
    Play {
        reverse: bool,
    },
    /// Stop the tape; ends a recording and disarms.
    Stop,
    /// Stopped: arm `track` (again: disarm). Playing: start recording now. Recording: stop
    /// recording and keep playing. With `still`, record at once with the reels still.
    Arm {
        track: usize,
        still: bool,
    },
    Track(usize),
    /// Level of what is played into the tape, 0 to 1; heard at that level while a track is
    /// armed or recording.
    Level(f32),
    /// Speed setting, `MIN_SPEED` to `MAX_SPEED`.
    Speed(f64),
    /// Rewind (-1), fast-forward (1) or neither (0).
    Wind(i8),
    Locate(f64),
    /// Moves the head by this many tape frames over `SCRUB_TIME`, so pitch follows the turn.
    Scrub(f64),
    LoopIn,
    LoopOut,
    LoopOn(bool),
    LoopSet {
        start: i64,
        end: i64,
    },
    /// Sets the loop points, leaving the loop on or off as it is.
    LoopPoints {
        start: Option<i64>,
        end: Option<i64>,
    },
    /// Moves both loop points (and the head, while looping) by this many frames.
    LoopMove(i64),
    Break(bool),
    /// Plays the other way while on.
    Reverse(bool),
    /// Repeats a short stretch of what the tape plays, in time, while the tape runs on.
    Chop(bool),
    /// How long that stretch is, in beats.
    ChopNote(f64),
    /// What the next recording takes: everything heard, in place of what is on the track, or
    /// the keys, added to it.
    Heard(bool),
    /// Beats counted in before recording (0 for none) at `bpm`.
    CountIn {
        beats: u8,
        bpm: f32,
    },
    Style(Style),
    Interp(Interp),
}

/// One step of a speed glide toward `target`; lands exactly on it once close.
pub fn glide(now: f64, target: f64, a: f64) -> f64 {
    let d = target - now;
    if d.abs() < 1e-9 { target } else { now + d * a }
}

/// The glide coefficient per frame at `rate` frames a second.
pub fn glide_coef(rate: f64) -> f64 {
    1.0 - (-1.0 / (GLIDE * rate)).exp()
}

/// Start, end and loop marks the ring had no room for, sent before anything else.
struct Held {
    q: [Rec; 8],
    len: usize,
    lost: u64,
}

impl Held {
    fn retry(&mut self, tx: &mut rtrb::Producer<Rec>) {
        let mut sent = 0;
        while sent < self.len && tx.push(self.q[sent]).is_ok() {
            sent += 1;
        }
        self.q.copy_within(sent..self.len, 0);
        self.len -= sent;
    }

    fn send(&mut self, tx: &mut rtrb::Producer<Rec>, r: Rec) {
        self.retry(tx);
        if self.len == 0 && tx.push(r).is_ok() {
            return;
        }
        if self.len < self.q.len() {
            self.q[self.len] = r;
            self.len += 1;
        } else {
            self.lost += 1;
        }
    }
}

struct RingSink<'a> {
    tx: &'a mut rtrb::Producer<Rec>,
    held: &'a mut Held,
}

impl Sink for RingSink<'_> {
    fn put(&mut self, p: i64, f: Frame) {
        if self.held.len > 0 || self.tx.slots() <= CONTROL_ROOM || self.tx.push(Rec::Frame(p, f)).is_err() {
            self.held.lost += 1;
        }
    }

    fn mark(&mut self) {
        self.held.send(self.tx, Rec::Boundary);
    }
}

enum Event {
    Wrap { by: f64, at: f64 },
    Edge(u8),
}

/// The tape as the audio callback runs it: head, motion, loop, recording and playback,
/// working only on memory made up front.
pub struct Transport {
    deck: Deck,
    rec: Recorder,
    link: LiveAudio,
    ratio: f64,
    rate: f64,
    head: f64,
    state: u8,
    reverse: bool,
    trick_reverse: bool,
    speed: f64,
    motion: f64,
    wind: f64,
    scrub: f64,
    bend: Bend,
    glide: f64,
    scrub_coef: f64,
    armed: Option<(usize, bool)>,
    recording: Option<usize>,
    flushing: bool,
    track: usize,
    level: f32,
    loop_in: Option<i64>,
    loop_out: Option<i64>,
    looping: bool,
    brk: bool,
    gain: f64,
    fade: f64,
    beats: u8,
    bpm: f32,
    count_left: u64,
    beat_len: u64,
    click: f64,
    click_phase: f64,
    click_step: f64,
    click_decay: f64,
    speeds: Vec<f64>,
    heads: Vec<f64>,
    rec_in: Vec<Frame>,
    tape: Vec<Frame>,
    held: Held,
    peak: f32,
    chop: Chop,
    chop_note: f64,
    /// Tape frames to a beat, and whether beats lie on the tape's lines.
    beat: (f64, bool),
    heard: bool,
    /// The recording under way takes everything heard.
    taking_heard: bool,
    /// Frames of this block such a recording still has to take.
    owed: usize,
}

impl Transport {
    /// A stopped transport at `rate` frames a second over the callback's ends of a link.
    pub fn new(rate: f32, mut link: LiveAudio) -> Transport {
        let rate = rate.max(1.0) as f64;
        let cache = link.cache.take().unwrap_or_else(|| crate::cache::BlockCache::new(Default::default()));
        Transport {
            deck: Deck::with_cache(cache, Arc::new(Vec::new()), 0),
            rec: Recorder::new(WriteModel::Resampled),
            link,
            ratio: RATE as f64 / rate,
            rate,
            head: 0.0,
            state: STOPPED,
            reverse: false,
            trick_reverse: false,
            speed: 1.0,
            motion: 0.0,
            wind: 0.0,
            scrub: 0.0,
            bend: Bend::default(),
            glide: glide_coef(rate),
            scrub_coef: 1.0 - (-1.0 / (SCRUB_TIME * rate)).exp(),
            armed: None,
            recording: None,
            flushing: false,
            track: 0,
            level: 1.0,
            loop_in: None,
            loop_out: None,
            looping: false,
            brk: false,
            gain: 1.0,
            fade: 1.0 / (BREAK_FADE * rate),
            beats: 4,
            bpm: 120.0,
            count_left: 0,
            beat_len: 1,
            click: 0.0,
            click_phase: 0.0,
            click_step: 0.0,
            click_decay: (-1.0 / (0.03 * rate)).exp(),
            speeds: vec![0.0; MAX_FRAMES],
            heads: vec![0.0; MAX_FRAMES],
            rec_in: vec![[0.0; 2]; MAX_FRAMES],
            tape: vec![[0.0; 2]; MAX_FRAMES],
            held: Held { q: [Rec::End; 8], len: 0, lost: 0 },
            peak: 0.0,
            chop: Chop::new(rate),
            chop_note: 0.25,
            beat: (0.5 * RATE as f64, true),
            heard: false,
            taking_heard: false,
            owed: 0,
        }
    }

    /// The speed set, whatever the tape is doing.
    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// Whether the tape plays (forward or back), not winding or stopped.
    pub fn playing(&self) -> bool {
        self.state == PLAYING
    }

    pub fn head(&self) -> f64 {
        self.head
    }

    pub fn loop_in(&self) -> Option<i64> {
        self.loop_in
    }

    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    /// Runs the playing tape on by `frames` (back when negative), a little fast or slow on the way.
    pub fn nudge(&mut self, frames: f64) {
        if self.state == PLAYING && self.recording.is_none() {
            self.bend.add(frames);
        }
    }

    /// Where the head was at each frame of the last `process` and how far it moved from there,
    /// in tape frames: what a click lined up with the tape's bars needs.
    pub fn last_motion(&self, frames: usize) -> (&[f64], &[f64]) {
        let n = frames.min(MAX_FRAMES);
        (&self.heads[..n], &self.speeds[..n])
    }

    pub fn capacity(&self) -> i64 {
        self.deck.capacity
    }

    fn give_back(&mut self, m: FromAudio) {
        if let Err(rtrb::PushError::Full(m)) = self.link.to_loader.push(m) {
            std::mem::forget(m);
            self.link.status.leaked.fetch_add(1, Relaxed);
        }
    }

    fn messages(&mut self) {
        while let Ok(m) = self.link.from_loader.pop() {
            match m {
                ToAudio::Install { slot, key, buf } => {
                    let old = self.deck.cache_mut().install(slot, key, buf);
                    self.give_back(FromAudio::Buf(old));
                }
                ToAudio::Clear => self.deck.cache_mut().clear(),
                ToAudio::Tracks { tracks, capacity } => {
                    let old = self.deck.swap_tracks(tracks);
                    self.deck.capacity = capacity;
                    self.set_loop(self.loop_in, self.loop_out);
                    self.give_back(FromAudio::Tracks(old));
                }
                ToAudio::Seek(p) => self.locate(p),
            }
        }
    }

    fn locate(&mut self, p: f64) {
        if p.is_finite() {
            self.jump(p);
            self.scrub = 0.0;
        }
    }

    /// The tempo: tape frames to a beat, and whether the tape's beat lines are in time with it.
    pub fn set_beat(&mut self, frames: f64, on_lines: bool) {
        self.beat = (frames, on_lines);
    }

    /// Frames of sound a chop's stretch lasts at the speed set.
    fn chop_every(&self) -> f64 {
        self.beat.0 * self.chop_note / (self.speed * self.ratio)
    }

    /// Where the head is between the beat lines the chop counts by, the way the tape runs.
    fn chop_beat(&self) -> Beat {
        let every = self.chop_every();
        let at = self.head / (self.beat.0 * self.chop_note);
        if !self.beat.1 || (at - at.round()).abs() * every < 0.5 {
            return Beat { every, since: 0.0, until: 0.0 };
        }
        let past = if self.reverse != self.trick_reverse { at.ceil() - at } else { at - at.floor() };
        Beat { every, since: past * every, until: (1.0 - past) * every }
    }

    /// Moves the head at once. A recording in progress ends where the head was and goes on
    /// as a new pass from where it lands, so audio never lands at the old place.
    fn jump(&mut self, to: f64) {
        self.chop.broken(0);
        let to = to.clamp(0.0, self.deck.capacity.max(0) as f64);
        match self.recording {
            Some(_) if (to - self.head).abs() < 0.5 => {}
            Some(track) if !self.flushing => {
                self.flushing = true;
                self.finish_flush(usize::MAX);
                self.head = to;
                self.start_recording(track);
            }
            _ => self.head = to,
        }
    }

    pub fn apply(&mut self, cmd: TapeCmd) {
        match cmd {
            TapeCmd::Play { reverse } => self.play(reverse),
            TapeCmd::Stop => self.stop(),
            TapeCmd::Arm { track, still } => self.arm(track.min(crate::TRACKS - 1), still),
            TapeCmd::Track(t) => {
                self.track = t.min(crate::TRACKS - 1);
                if let Some((_, still)) = self.armed {
                    self.armed = Some((self.track, still));
                }
            }
            TapeCmd::Level(l) => self.level = if l.is_finite() { l.clamp(0.0, 1.0) } else { 1.0 },
            TapeCmd::Speed(s) => self.speed = if s.is_finite() { s.clamp(MIN_SPEED, MAX_SPEED) } else { 1.0 },
            TapeCmd::Wind(d) => self.wind = if self.recording.is_some() { 0.0 } else { d.signum() as f64 * WIND },
            TapeCmd::Locate(p) => self.locate(p),
            TapeCmd::Scrub(d) if d.is_finite() => self.scrub += d,
            TapeCmd::Scrub(_) => {}
            TapeCmd::LoopIn => {
                self.set_loop(Some(self.head.round() as i64), self.loop_out);
                self.enter_loop();
            }
            TapeCmd::LoopOut => {
                self.set_loop(self.loop_in, Some(self.head.round() as i64));
                self.enter_loop();
            }
            TapeCmd::LoopOn(on) => {
                self.looping = on && self.loop_len() > 0;
                self.enter_loop();
            }
            TapeCmd::LoopSet { start, end } => {
                self.set_loop(Some(start), Some(end));
                self.looping = self.loop_len() > 0;
                self.enter_loop();
            }
            TapeCmd::LoopPoints { start, end } => {
                self.set_loop(start, end);
                self.enter_loop();
            }
            TapeCmd::LoopMove(d) => self.move_loop(d),
            TapeCmd::Break(b) => self.brk = b,
            TapeCmd::Reverse(r) => {
                self.chop.broken(0);
                self.trick_reverse = r;
            }
            TapeCmd::Chop(on) => self.chop.set(on),
            TapeCmd::ChopNote(b) => self.chop_note = if b.is_finite() { b.clamp(1.0 / 32.0, 1.0) } else { 0.25 },
            TapeCmd::Heard(on) => self.heard = on,
            TapeCmd::CountIn { beats, bpm } => {
                self.beats = beats;
                self.bpm = if bpm.is_finite() { bpm.clamp(20.0, 400.0) } else { 120.0 };
            }
            TapeCmd::Style(s) => self.deck.style = s,
            TapeCmd::Interp(i) => self.deck.interp = i,
        }
    }

    fn set_loop(&mut self, a: Option<i64>, b: Option<i64>) {
        let cap = if self.deck.capacity > 0 { self.deck.capacity } else { i64::MAX };
        let (a, b) = (a.map(|v| v.clamp(0, cap)), b.map(|v| v.clamp(0, cap)));
        (self.loop_in, self.loop_out) = match (a, b) {
            (Some(x), Some(y)) if y < x => (Some(y), Some(x)),
            other => other,
        };
        if self.loop_len() == 0 {
            self.looping = false;
        }
    }

    fn loop_len(&self) -> i64 {
        match (self.loop_in, self.loop_out) {
            (Some(a), Some(b)) if b - a >= MIN_LOOP => b - a,
            _ => 0,
        }
    }

    fn enter_loop(&mut self) {
        if let (true, Some(a), Some(b)) = (self.looping, self.loop_in, self.loop_out)
            && (self.head < a as f64 || self.head >= b as f64)
        {
            self.jump(a as f64);
        }
    }

    fn move_loop(&mut self, d: i64) {
        let (Some(a), Some(b)) = (self.loop_in, self.loop_out) else { return };
        let cap = self.deck.capacity.max(0);
        let d = d.clamp(-a, cap - b);
        self.loop_in = Some(a + d);
        self.loop_out = Some(b + d);
        if self.looping {
            self.jump(self.head + d as f64);
        }
    }

    fn play(&mut self, reverse: bool) {
        self.chop.broken(0);
        self.reverse = reverse;
        if self.state != STOPPED {
            return;
        }
        match self.armed {
            Some((t, false)) if self.beats > 0 => {
                self.track = t;
                self.beat_len = ((60.0 / self.bpm as f64) * self.rate).round().max(1.0) as u64;
                self.count_left = self.beat_len * self.beats as u64;
                self.state = COUNT_IN;
            }
            Some((t, false)) => {
                self.state = PLAYING;
                self.start_recording(t);
            }
            _ => self.state = PLAYING,
        }
    }

    fn stop(&mut self) {
        self.state = STOPPED;
        self.chop.stopped();
        self.wind = 0.0;
        self.armed = None;
        self.count_left = 0;
        self.end_recording();
    }

    fn arm(&mut self, track: usize, still: bool) {
        if self.recording.is_some() && !self.flushing {
            self.end_recording();
            return;
        }
        if self.state == PLAYING {
            self.start_recording(track);
        } else if still {
            self.armed = None;
            self.start_recording(track);
        } else if self.state == STOPPED {
            self.armed = if self.armed.is_some() { None } else { Some((track, false)) };
        }
    }

    fn start_recording(&mut self, track: usize) {
        if self.flushing {
            self.finish_flush(usize::MAX);
        }
        self.track = track;
        self.wind = 0.0;
        self.rec.limit(0, self.deck.capacity.max(0));
        self.bend.clear();
        self.rec.start(self.head);
        self.peak = 0.0;
        self.taking_heard = self.heard;
        self.held.send(&mut self.link.rec, Rec::Begin { track, replace: self.heard });
        self.recording = Some(track);
        self.armed = None;
    }

    fn end_recording(&mut self) {
        if self.recording.is_some() && !self.flushing {
            self.flushing = true;
        }
    }

    fn finish_flush(&mut self, max: usize) {
        let Transport { rec, link, held, .. } = self;
        if rec.flush(max, RingSink { tx: &mut link.rec, held }) {
            self.held.send(&mut self.link.rec, Rec::End);
            self.flushing = false;
            self.recording = None;
        }
    }

    /// Tape frames per output frame for the next frame.
    fn next_motion(&mut self) -> f64 {
        let dir = if self.reverse != self.trick_reverse { -1.0 } else { 1.0 };
        let target = if self.wind != 0.0 {
            self.wind
        } else if self.state == PLAYING {
            dir * self.speed
        } else {
            0.0
        };
        self.motion = if self.motion == 0.0 || target == 0.0 { target } else { glide(self.motion, target, self.glide) };
        let step = (self.scrub.abs() * self.scrub_coef).clamp(MIN_SCRUB * self.ratio, MAX_SCRUB * self.ratio);
        let s = self.scrub.signum() * step.min(self.scrub.abs());
        self.scrub -= s;
        let moved = self.motion * self.ratio;
        moved + s + self.bend.next(moved)
    }

    /// Where the next loop wrap or tape end falls in frames `from..n`: the frame after it
    /// and the event, or `n` and none.
    fn next_event(&self, from: usize, n: usize) -> (usize, Option<Event>) {
        let cap = self.deck.capacity as f64;
        let lp = match (self.looping, self.loop_in, self.loop_out) {
            (true, Some(a), Some(b)) if b > a => Some((a as f64, b as f64)),
            _ => None,
        };
        let mut h = self.head;
        for (k, &s) in self.speeds.iter().enumerate().take(n).skip(from) {
            let next = h + s;
            if let Some((a, b)) = lp {
                if s > 0.0 && h < b && next >= b {
                    return (k + 1, Some(Event::Wrap { by: a - b, at: b }));
                }
                if s < 0.0 && h >= a && next < a {
                    return (k + 1, Some(Event::Wrap { by: b - a, at: a }));
                }
            }
            if s > 0.0 && next >= cap {
                return (k + 1, Some(Event::Edge(EDGE_END)));
            }
            if s < 0.0 && next < 0.0 {
                return (k + 1, Some(Event::Edge(EDGE_START)));
            }
            h = next;
        }
        (n, None)
    }

    /// Each track's left and right gain from the mixer; see `Deck::set_gains`.
    pub fn set_gains(&mut self, gains: [[f32; 2]; crate::TRACKS]) {
        self.deck.set_gains(gains);
    }

    /// The loudest frame of each track since the last call, after the mixer's gains.
    pub fn take_peaks(&mut self) -> [f32; crate::TRACKS] {
        self.deck.take_peaks()
    }

    /// Mixes the tape with `input` (what is played live) into `out`, recording `input` when a
    /// recording runs. `out` and `input` are at most `MAX_FRAMES` long.
    pub fn process(&mut self, input: &[Frame], out: &mut [Frame]) {
        self.process_apart(input, out, None);
    }

    /// As `process`, with the count-in's clicks added to `clicks` instead of `out`, so they can
    /// stay out of a mixdown.
    pub fn process_apart(&mut self, input: &[Frame], out: &mut [Frame], mut clicks: Option<&mut [Frame]>) {
        self.messages();
        self.held.retry(&mut self.link.rec);
        let n = out.len().min(input.len()).min(MAX_FRAMES);
        let counting = self.state == COUNT_IN;
        for k in 0..n {
            self.speeds[k] = if counting { 0.0 } else { self.next_motion() };
        }
        if self.chop.waiting() && self.state == PLAYING && self.wind == 0.0 {
            let beat = self.chop_beat();
            self.chop.start(beat);
        }
        self.owed = 0;
        let mut taking = self.taking_heard && self.recording.is_some() && !self.flushing;
        let level = self.level;
        for (r, x) in self.rec_in[..n].iter_mut().zip(input) {
            *r = [x[0] * level, x[1] * level];
            if !self.taking_heard {
                self.peak = self.peak.max(r[0].abs()).max(r[1].abs());
            }
        }
        let monitor =
            if self.recording.is_some() || self.armed.is_some() || self.state == COUNT_IN { level } else { 1.0 };
        let moving = self.speeds[..n].iter().any(|s| *s != 0.0);
        let mut i = 0;
        while i < n {
            let (end, event) = self.next_event(i, n);
            if moving {
                self.deck.read_live(self.head, &self.speeds[i..end], &mut self.tape[i..end]);
            } else {
                self.deck.settle_gains();
                self.tape[i..end].fill([0.0; 2]);
            }
            if taking {
                self.owed = end;
            } else if self.recording.is_some() && !self.flushing && !self.taking_heard {
                let Transport { rec, link, held, speeds, rec_in, .. } = self;
                rec.write_block(&rec_in[i..end], |k| speeds[i + k], RingSink { tx: &mut link.rec, held });
            }
            let mut h = self.head;
            for (at, s) in self.heads[i..end].iter_mut().zip(&self.speeds[i..end]) {
                *at = h;
                h += s;
            }
            self.head += self.speeds[i..end].iter().sum::<f64>();
            match event {
                Some(Event::Wrap { by, at }) => {
                    self.head += by;
                    self.chop.broken(end);
                    if taking {
                        taking = false;
                        let cap = self.deck.capacity.max(0);
                        let (lo, hi) = if by < 0.0 { (0, at as i64) } else { (at as i64, cap) };
                        self.rec.limit(lo, hi);
                        self.end_recording();
                    } else if self.recording.is_some() && !self.flushing {
                        self.rec.wrap(by, at);
                    }
                }
                Some(Event::Edge(e)) => {
                    self.head = self.head.clamp(0.0, self.deck.capacity.max(0) as f64);
                    self.link.status.edge.store(e, Relaxed);
                    self.stop();
                    for s in &mut self.speeds[end..n] {
                        *s = 0.0;
                    }
                }
                None => {}
            }
            i = end;
        }
        if self.flushing && self.owed == 0 {
            self.finish_flush(FLUSH_PER_BLOCK);
        }
        if self.state == PLAYING || !self.chop.idle() {
            let every = self.chop_every();
            self.chop.process(&mut self.tape[..n], every);
        }
        for (k, o) in out[..n].iter_mut().enumerate() {
            let target = if self.brk { 0.0 } else { 1.0 };
            self.gain = if self.gain < target {
                (self.gain + self.fade).min(target)
            } else {
                (self.gain - self.fade).max(target)
            };
            let g = self.gain as f32;
            let c = self.count_click() as f32;
            let t = self.tape[k];
            let x = input[k];
            *o = [t[0] * g + x[0] * monitor, t[1] * g + x[1] * monitor];
            match clicks.as_deref_mut().and_then(|cl| cl.get_mut(k)) {
                Some(cl) => {
                    cl[0] += c;
                    cl[1] += c;
                }
                None => {
                    o[0] += c;
                    o[1] += c;
                }
            }
        }
        self.report(n);
    }

    /// Hands a recording of everything heard the block just mixed, as it left the master out;
    /// `mixed` lines up with the last `process`. Does nothing for a recording of the keys.
    pub fn take_heard(&mut self, mixed: &[Frame]) {
        let n = std::mem::take(&mut self.owed).min(mixed.len());
        if n == 0 {
            return;
        }
        let Transport { rec, link, held, speeds, peak, .. } = self;
        *peak = mixed[..n].iter().fold(*peak, |p, f| p.max(f[0].abs()).max(f[1].abs()));
        rec.write_block(&mixed[..n], |k| speeds[k], RingSink { tx: &mut link.rec, held });
        self.link.status.rec_peak.store(self.peak.to_bits(), Relaxed);
        if self.flushing {
            self.finish_flush(FLUSH_PER_BLOCK);
        }
    }

    fn count_click(&mut self) -> f64 {
        if self.state == COUNT_IN {
            let total = self.beat_len * self.beats as u64;
            let into = total.saturating_sub(self.count_left);
            if into.is_multiple_of(self.beat_len) {
                self.click = 0.3;
                self.click_phase = 0.0;
                let hz = if into == 0 { 1760.0 } else { 880.0 };
                self.click_step = std::f64::consts::TAU * hz / self.rate;
            }
            self.count_left -= 1;
            if self.count_left == 0 {
                self.state = PLAYING;
                self.start_recording(self.track);
            }
        }
        if self.click < 1e-4 {
            return 0.0;
        }
        let v = self.click * self.click_phase.sin();
        self.click_phase += self.click_step;
        self.click *= self.click_decay;
        v
    }

    fn report(&mut self, n: usize) {
        let st = &self.link.status;
        st.set_head(self.head);
        st.set_motion(if n > 0 { self.speeds[n - 1] / self.ratio } else { 0.0 });
        st.set_speed(self.speed);
        st.state.store(self.state, Relaxed);
        st.reverse.store(self.reverse, Relaxed);
        let (armed, still) = match self.armed {
            Some((t, s)) => (t as u8, s),
            None => (NONE, false),
        };
        st.armed.store(armed, Relaxed);
        st.still.store(still, Relaxed);
        st.recording.store(self.recording.map_or(NONE, |t| t as u8), Relaxed);
        st.flushing.store(self.flushing, Relaxed);
        let left = if self.state == COUNT_IN { self.count_left.div_ceil(self.beat_len) as u32 } else { 0 };
        st.count.store(left, Relaxed);
        st.loop_in.store(self.loop_in.unwrap_or(-1), Relaxed);
        st.loop_out.store(self.loop_out.unwrap_or(-1), Relaxed);
        st.looping.store(self.looping, Relaxed);
        st.brk.store(self.brk, Relaxed);
        st.trick_reverse.store(self.trick_reverse, Relaxed);
        st.chop.store(self.chop.on(), Relaxed);
        st.heard.store(self.recording.is_some() && self.taking_heard, Relaxed);
        st.misses.store(self.deck.cache().misses(), Relaxed);
        st.lost.fetch_add(std::mem::take(&mut self.held.lost), Relaxed);
        st.rec_peak.store(self.peak.to_bits(), Relaxed);
        st.blocks.fetch_add(1, Relaxed);
        let waiting = self.link.rec.buffer().capacity() - self.link.rec.slots();
        st.ring_high.fetch_max(waiting as u64, Relaxed);
    }
}
