//! Benches for the machine the instrument runs on. `engine` and `measure` open no device and
//! play nothing; `device` and `list` touch the real audio devices and refuse to start without
//! `--i-am-at-the-machine`.

use reel_audio::{NullBackend, OutputOptions};
use reel_core::mixer::Mix;
use reel_core::{Command, EffectKind, Machine, ModKind, Module, Sounds, Voice};
use reel_dsp::{Kind, PlayMode};
use reel_tape::live::{LiveConfig, LivePanel, Threads, link};
use reel_tape::{MemStore, RATE, TRACKS, Tape, TapeCmd, WriteModel};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const GUARD: &str = "--i-am-at-the-machine";

pub const USAGE: &str = "usage: reel-bench <command> [options]

  engine   time the audio callback under a dense session; no device
           [--rate HZ] [--seconds S] [--block FRAMES]   (default 48000, 10, 64/128/256/512)
  measure  CPU per engine voice, tape read at speeds 1 to 4, tape load and switch time and
           memory with eight tapes; no device; writes tapes only under the system temp folder
           [--seconds S] (seconds recorded on each track of each tape, default 30; 360 is full)
  list     list the sound outputs and their ids (queries each device; needs the guard)
  device   play the dense session silently through an output and report its timing
           [--output ID] [--buffer FRAMES] [--seconds S]   (needs the guard)
  icons    write the app icon's PNGs into DIR
  listen   render each effect, modulator, both samplers and a mixdown as WAVs into DIR,
           with what to listen for in each; no device

`list` and `device` open real devices: they run only with --i-am-at-the-machine.";

fn voice(engine: Option<Kind>) -> Voice {
    let sounds = Sounds::default();
    let slot = sounds.synth.slots().iter().find(|s| engine.is_none_or(|k| s.sound.engine == k));
    match slot.map(|s| s.sound.command()) {
        Some(Command::Sound(mut v)) => {
            v.play.mode = PlayMode::Poly;
            v
        }
        _ => panic!("no default sound for {engine:?}"),
    }
}

/// A tape whose four tracks each hold `secs` of a different tone, in memory.
fn tape(secs: f64) -> Tape {
    let mut t = Tape::with_store(Tape::default().capacity, Arc::new(MemStore::new()));
    fill(&mut t, secs);
    t
}

fn fill(t: &mut Tape, secs: f64) {
    for k in 0..TRACKS {
        let hz = 110.0 * (k + 2) as f64;
        let x: Vec<[f32; 2]> = (0..(secs * RATE as f64) as usize)
            .map(|i| {
                let v = 0.2 * (std::f64::consts::TAU * hz * i as f64 / RATE as f64).sin() as f32;
                [v, -v]
            })
            .collect();
        t.record(k, 0.0, &x, |_| 1.0, WriteModel::Resampled);
    }
}

/// The session the benches play: eight held notes with Reverb and Tremolo, a four-track tape at
/// twice its speed, the EQ, a master Reverb and the drive. `silent` turns the master out down.
struct Session {
    tx: reel_audio::Senders<Command>,
    backend: NullBackend<Machine>,
    panel: LivePanel,
    _threads: Threads,
}

fn commands(v: Voice, speed: Option<f64>, silent: bool) -> Vec<Command> {
    let mut out = vec![Command::Sound(v)];
    out.extend((0..8u8).map(|i| Command::NoteOn { note: 48 + 3 * i, velocity: 0.8 }));
    if let Some(s) = speed {
        out.push(Command::Tape(TapeCmd::Speed(s)));
        out.push(Command::Tape(TapeCmd::Play { reverse: false }));
    }
    let mut mix = Mix::default();
    mix.eq.values = [0.7, 0.4, 0.6];
    mix.fx = Module { on: true, ..Module::off(EffectKind::Reverb) };
    mix.out.drive = 0.5;
    if silent {
        mix.out.left = 0.0;
        mix.out.right = 0.0;
    }
    out.push(Command::Mix(mix));
    out
}

fn dense_voice() -> Voice {
    let mut v = voice(Some(Kind::Fm));
    v.effect = Module { on: true, ..Module::off(EffectKind::Reverb) };
    v.modulator = Module { on: true, ..Module::off(ModKind::Tremolo) };
    v
}

fn machine(rate: u32, tape: &Tape) -> (Machine, Threads, LivePanel) {
    let (panel, audio, workers) = link(LiveConfig::default());
    panel.set_tape(tape.shared_store(), tape.snapshot(), tape.capacity, None);
    let threads = workers.spawn().expect("starting the tape threads");
    (Machine::new(rate as f32, audio), threads, panel)
}

impl Session {
    fn new(rate: u32, tape: &Tape, cmds: Vec<Command>) -> Session {
        let (m, threads, panel) = machine(rate, tape);
        let (mut tx, backend) = NullBackend::new(m, 2, rate);
        for c in cmds {
            tx.ui.send(c);
        }
        Session { tx, backend, panel, _threads: threads }
    }

    /// Renders one block; every 47th a note changes, as fingers would.
    fn block(&mut self, out: &mut [f32], b: usize) {
        if b.is_multiple_of(47) {
            let note = 72 + (b / 47 % 12) as u8;
            self.tx.ui.send(Command::NoteOff { note: if note == 72 { 83 } else { note - 1 } });
            self.tx.ui.send(Command::NoteOn { note, velocity: 0.7 });
        }
        self.backend.pull_into(out);
    }
}

/// Times of each callback in a run, in microseconds.
pub struct Run {
    pub rate: u32,
    pub block: usize,
    pub us: Vec<f64>,
}

impl Run {
    pub fn budget_us(&self) -> f64 {
        self.block as f64 * 1e6 / self.rate as f64
    }

    fn pct(&self, p: f64) -> f64 {
        let mut v = self.us.clone();
        v.sort_by(f64::total_cmp);
        v[((v.len() - 1) as f64 * p).round() as usize]
    }

    pub fn row(&self) -> String {
        let b = self.budget_us();
        let mean = self.us.iter().sum::<f64>() / self.us.len().max(1) as f64;
        let max = self.us.iter().cloned().fold(0.0, f64::max);
        let over = |f: f64| self.us.iter().filter(|&&t| t > b * f).count();
        let cell = |t: f64| format!("{t:8.1} {:5.1}%", t / b * 100.0);
        format!(
            "{:6} {:9.0} |{}|{}|{}|{}|{}| {:6} {:6}",
            self.block,
            b,
            cell(mean),
            cell(self.pct(0.5)),
            cell(self.pct(0.99)),
            cell(self.pct(0.999)),
            cell(max),
            over(0.5),
            over(1.0)
        )
    }
}

pub const HEADER: &str =
    " block budget µs |   mean µs  % |    p50 µs  % |    p99 µs  % |  p99.9 µs  % |    max µs  % | >50%  >100%";

/// The dense session at `rate` in blocks of `block`, untimed for a second, then timed.
pub fn engine(rate: u32, block: usize, seconds: f64) -> Run {
    let t = tape(30.0);
    let mut s = Session::new(rate, &t, commands(dense_voice(), Some(2.0), false));
    let mut out = vec![0.0f32; block * 2];
    let per_second = rate as usize / block;
    for b in 0..per_second {
        s.block(&mut out, b);
    }
    let n = (seconds * per_second as f64) as usize;
    let mut us = Vec::with_capacity(n);
    for b in 0..n {
        let start = Instant::now();
        s.block(&mut out, b);
        us.push(start.elapsed().as_secs_f64() * 1e6);
        std::hint::black_box(&out);
    }
    Run { rate, block, us }
}

/// Seconds of one core per second of audio for a session, and the tape reads that missed.
fn load(rate: u32, tape: &Tape, cmds: Vec<Command>, seconds: f64) -> (f64, u64) {
    let mut s = Session::new(rate, tape, cmds);
    let block = 256;
    let mut out = vec![0.0f32; block * 2];
    let per_second = rate as usize / block;
    for b in 0..per_second {
        s.block(&mut out, b);
    }
    let start = Instant::now();
    let n = (seconds * per_second as f64) as usize;
    for b in 0..n {
        s.block(&mut out, b);
    }
    (start.elapsed().as_secs_f64() / (n * block) as f64 * rate as f64, s.panel.status.misses())
}

/// Removes the bench's own tape folder however the bench ends, early errors included.
struct Cleanup(std::path::PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!("could not remove {}: {e}", self.0.display());
        }
    }
}

fn rss_mb() -> Option<f64> {
    let pid = std::process::id().to_string();
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &pid]).output().ok()?;
    String::from_utf8(out.stdout).ok()?.trim().parse::<f64>().ok().map(|kb| kb / 1024.0)
}

/// Tape switching and memory first (so earlier work does not colour the memory figures), then
/// CPU per engine and the tape at each speed. Tapes are written under `scratch` and removed.
pub fn measure(seconds: f64, scratch: &Path, say: &mut dyn FnMut(String)) -> Result<(), String> {
    let rate = 48_000;
    let start_rss = rss_mb().unwrap_or(0.0);
    let home = scratch.join("tapes");
    std::fs::create_dir(&home).map_err(|e| format!("{}: {e}", home.display()))?;
    let cleanup = Cleanup(home.clone());
    let tapes = reel_tape::Tapes::open(&home).map_err(|e| e.to_string())?;
    say(format!("Eight tapes, {seconds} s on each track, under {}:", scratch.display()));
    let mut ids = Vec::new();
    for _ in 0..8 {
        let (id, mut t) = tapes.create(None).map_err(|e| e.to_string())?;
        fill(&mut t, seconds);
        t.save().map_err(|e| e.to_string())?;
        ids.push(id);
    }
    let before = rss_mb();
    let (mut loads, mut sounds, mut peak, mut misses) = (Vec::new(), Vec::new(), 0.0f64, 0);
    let mut out = vec![0.0f32; 256 * 2];
    for id in &ids {
        let start = Instant::now();
        let (t, _) = tapes.load(id).map_err(|e| e.to_string())?;
        loads.push(start.elapsed().as_secs_f64() * 1e3);
        let mut s = Session::new(
            rate,
            &t,
            vec![Command::Tape(TapeCmd::Speed(2.0)), Command::Tape(TapeCmd::Play { reverse: false })],
        );
        while start.elapsed() < Duration::from_secs(2) {
            s.backend.pull_into(&mut out);
            if out.iter().any(|v| v.abs() > 1e-4) {
                break;
            }
            std::thread::sleep(Duration::from_micros(200));
        }
        sounds.push(start.elapsed().as_secs_f64() * 1e3);
        for _ in 0..rate as usize / 256 {
            s.backend.pull_into(&mut out);
        }
        misses += s.panel.status.misses();
        peak = peak.max(rss_mb().unwrap_or(0.0));
    }
    let ms = |v: &[f64]| {
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        format!("{mean:.1} ms mean, {:.1} ms longest", v.iter().cloned().fold(0.0, f64::max))
    };
    say(format!("  open a tape (its manifest; audio streams as it plays): {}", ms(&loads)));
    say(format!("  switch to a tape and hear it (open, hand over, PLAY, first sound): {}", ms(&sounds)));
    say(format!("  tape reads that missed while playing each at speed 2 for a second: {misses}"));
    match (before, rss_mb()) {
        (Some(b), Some(a)) => say(format!(
            "  memory: {start_rss:.0} MB at start, {b:.0} MB after writing the tapes, {peak:.0} MB at most while playing each in turn, {a:.0} MB after"
        )),
        _ => say("  memory: not measured here (no ps)".into()),
    }
    drop(cleanup);

    let empty = Tape::default();
    say(format!("CPU, % of one core, {rate} Hz, 256-frame blocks, 3 s each:"));
    for (name, kind) in [("FM", Kind::Fm), ("String", Kind::String), ("Phase", Kind::Phase)] {
        let mut c = commands(voice(Some(kind)), None, false);
        let eight = load(rate, &empty, c.clone(), 3.0).0;
        c.truncate(2);
        let one = load(rate, &empty, c, 3.0).0;
        say(format!("  {name:7} 1 voice {:5.2}   8 voices {:5.2}", one * 100.0, eight * 100.0));
    }
    let t = tape(30.0);
    for speed in [1.0, 2.0, 3.0, 4.0] {
        let mut c = commands(voice(None), Some(speed), false);
        c.retain(|c| !matches!(c, Command::NoteOn { .. }));
        let (cpu, missed) = load(rate, &t, c, 3.0);
        say(format!("  tape, four tracks at speed {speed}: {:5.2}   (reads missed: {missed})", cpu * 100.0));
    }
    let (dense, missed) = load(rate, &t, commands(dense_voice(), Some(2.0), false), 3.0);
    say(format!(
        "  8 voices with Reverb and Tremolo, four tracks at speed 2, EQ, master Reverb, drive: {:5.2}   (reads missed: {missed})",
        dense * 100.0
    ));
    Ok(())
}

/// Plays the dense session silently through an output for `seconds` and reports its timing.
pub fn device(opts: &OutputOptions, seconds: f64, say: &mut dyn FnMut(String)) -> Result<(), String> {
    let t = tape(30.0);
    let mut threads = Vec::new();
    let mut make = |rate: u32| {
        let (m, th, panel) = machine(rate, &t);
        threads.push((th, panel));
        m
    };
    let (mut tx, out) = reel_audio::start_output(&mut make, opts).map_err(|e| e.to_string())?;
    for c in commands(dense_voice(), Some(2.0), true) {
        tx.ui.send(c);
    }
    let i = &out.info;
    say(format!(
        "{} ({}) at {} Hz, {} channels, {}; buffer asked {}, given {}",
        i.device,
        i.host,
        i.sample_rate,
        i.channels,
        i.format,
        i.requested_buffer,
        i.buffer_frames.map_or("unknown".into(), |b| b.to_string())
    ));
    let end = Instant::now() + Duration::from_secs_f64(seconds);
    let mut b = 0usize;
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(30));
        b += 1;
        let note = 72 + (b % 12) as u8;
        tx.ui.send(Command::NoteOff { note: if note == 72 { 83 } else { note - 1 } });
        tx.ui.send(Command::NoteOn { note, velocity: 0.7 });
    }
    let tm = out.status.timing();
    say(format!(
        "{} callbacks, {} late, {} stream errors, longest {:.2} ms, priority {}",
        tm.callbacks,
        tm.late,
        tm.stream_errors,
        tm.longest_ms,
        tm.priority.text()
    ));
    Ok(())
}

/// What the command line asked for.
#[derive(Debug, PartialEq)]
pub enum Job {
    Engine { rate: u32, seconds: f64, blocks: Vec<usize> },
    Measure { seconds: f64 },
    List,
    Device { opts: OutputOptions, seconds: f64 },
    Icons(std::path::PathBuf),
    Listen(std::path::PathBuf),
    Help,
}

pub fn parse(args: &[String]) -> Result<Job, String> {
    let mut it = args.iter();
    let cmd = it.next().map(String::as_str).unwrap_or("help");
    if cmd == "icons" || cmd == "listen" {
        return match (it.next(), it.next()) {
            (Some(dir), None) if cmd == "icons" => Ok(Job::Icons(dir.into())),
            (Some(dir), None) => Ok(Job::Listen(dir.into())),
            _ => Err(format!("{cmd} needs one folder")),
        };
    }
    let (mut rate, mut seconds, mut blocks, mut guard) = (48_000u32, None, Vec::new(), false);
    let mut opts = OutputOptions::default();
    while let Some(a) = it.next() {
        let mut val = |name: &str| it.next().cloned().ok_or(format!("{name} needs a value"));
        let num = |v: String, name: &str| v.parse::<f64>().map_err(|_| format!("{name}: not a number: {v}"));
        match a.as_str() {
            "--rate" => rate = num(val("--rate")?, "--rate")? as u32,
            "--seconds" => seconds = Some(num(val("--seconds")?, "--seconds")?),
            "--block" => blocks.push(num(val("--block")?, "--block")? as usize),
            "--output" => opts.device = Some(val("--output")?),
            "--buffer" => {
                let v = num(val("--buffer")?, "--buffer")?;
                let ok = crate::panel::settings_page::BUFFERS.contains(&Some(v as u32)) && v.fract() == 0.0;
                opts.buffer_frames = Some(if ok {
                    v as u32
                } else {
                    return Err(format!("--buffer {v}: use 64, 128, 256, 512, 1024 or 2048"));
                });
            }
            GUARD => guard = true,
            other => return Err(format!("unknown option {other}")),
        }
    }
    if !(8_000..=192_000).contains(&rate) || blocks.iter().any(|&b| !(16..=4096).contains(&b)) {
        return Err("--rate must be 8000 to 192000 and --block 16 to 4096".into());
    }
    if seconds.is_some_and(|s| !(s > 0.0 && s <= 3600.0)) {
        return Err("--seconds must be above 0 and at most 3600".into());
    }
    let needs_guard = matches!(cmd, "list" | "device");
    if needs_guard && !guard {
        return Err(format!("{cmd} opens real audio devices: run it at the machine with {GUARD}"));
    }
    Ok(match cmd {
        "engine" => {
            if blocks.is_empty() {
                blocks = vec![64, 128, 256, 512];
            }
            Job::Engine { rate, seconds: seconds.unwrap_or(10.0), blocks }
        }
        "measure" => Job::Measure { seconds: seconds.unwrap_or(30.0) },
        "list" => Job::List,
        "device" => Job::Device { opts, seconds: seconds.unwrap_or(30.0) },
        "help" | "-h" | "--help" => Job::Help,
        other => return Err(format!("unknown command {other}")),
    })
}
