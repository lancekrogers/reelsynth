//! A short film of the opening of Beethoven's Moonlight Sonata built on the tape, one track at a time: arpeggio, bass, pad,
//! then the melody. No window and no sound device: the panel is driven through the window's glue,
//! painted offscreen, with the engine's own sound. `just media tune <dir>` runs it.

mod common;
mod glue;

use egui::{Event, Key, Pos2, TouchPhase, vec2};
use glue::{Film, Glue, finger};
use reel_app::panel::{Control, Mode};
use reel_core::{EffectKind, Module, Sound};
use reel_dsp::{Env, Kind};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// At 75 BPM a beat is 48 frames of the window and a triplet eighth is 16.
const BPM: f64 = 75.0;
const BEAT: usize = 48;
const BAR: usize = 4 * BEAT;
const BARS: usize = 9;
/// The whole device in a wide window, filmed at 3840x2160 so its screen can be enlarged.
const SIZE: [f32; 2] = [1280.0, 720.0];
const PPP: f32 = 3.0;
const JOIN: usize = 480;
/// What the strip over the panel says, and the bar of the film it comes in at.
const CAPTIONS: [(usize, &str, &str); 5] = [
    (0, "Hold a chord.", "The arpeggiator rolls it in triplets."),
    (4, "Track 2: bass", "Recorded over track 1, like a tape machine."),
    (8, "Track 3: pad", "Through the phaser."),
    (12, "Track 4: the melody", "Recording the fourth track."),
    (17, "reelsynth", "Beethoven's Moonlight, made in the app."),
];

/// The rolled chords: first beat, beats held, keys.
const CHORDS: [(usize, usize, [u8; 3]); 15] = [
    (0, 4, [56, 61, 64]),
    (4, 4, [56, 61, 64]),
    (8, 2, [57, 61, 64]),
    (10, 2, [57, 62, 66]),
    (12, 1, [56, 60, 66]),
    (13, 1, [56, 61, 64]),
    (14, 1, [56, 61, 63]),
    (15, 1, [54, 60, 63]),
    (16, 4, [56, 61, 64]),
    (20, 4, [56, 63, 66]),
    (24, 2, [56, 61, 64]),
    (26, 2, [57, 61, 66]),
    (28, 2, [56, 59, 64]),
    (30, 2, [57, 59, 63]),
    (32, 4, [56, 59, 64]),
];
/// The bass: first beat, beats, note. The engine's second layer sounds the octave under it.
const BASS: [(usize, usize, u8); 12] = [
    (0, 4, 49),
    (4, 4, 47),
    (8, 2, 45),
    (10, 2, 42),
    (12, 2, 44),
    (14, 2, 44),
    (16, 4, 49),
    (20, 4, 48),
    (24, 2, 49),
    (26, 2, 42),
    (28, 4, 47),
    (32, 4, 52),
];
/// The melody: first quarter of a beat, quarters held, note.
const MELODY: [(usize, usize, u8); 11] = [
    (76, 3, 68),
    (79, 1, 68),
    (80, 12, 68),
    (92, 3, 68),
    (95, 1, 68),
    (96, 8, 68),
    (104, 8, 69),
    (112, 8, 68),
    (120, 4, 66),
    (124, 4, 71),
    (128, 16, 64),
];

#[derive(Clone, Copy)]
enum Do {
    Down(u8),
    Up(u8),
    Press(Control),
    /// Turns an encoder by dragging it, this many points a frame for this many frames.
    Turn(usize, f32, usize),
}

struct Part {
    at: Vec<(usize, Do)>,
}

impl Part {
    fn new() -> Part {
        Part { at: vec![] }
    }

    fn note(&mut self, at: usize, len: usize, note: u8) {
        self.at.push((at, Do::Down(note)));
        self.at.push((at + len, Do::Up(note)));
    }

    fn then(&mut self, at: usize, d: Do) {
        self.at.push((at, d));
    }
}

fn env(attack: f32, decay: f32, sustain: f32, release: f32) -> Env {
    Env { attack, decay, sustain, release }
}

fn effect(kind: EffectKind, params: [f32; 4], shifted: [f32; 4]) -> Module<EffectKind> {
    Module { kind, params, shifted, on: true }
}

fn sounds() -> [Sound; 4] {
    let mut arp = Sound::new("night keys", Kind::Dual, [0.67, 0.0, 0.62, 0.4], env(0.002, 0.3, 0.45, 0.25));
    arp.effect = effect(EffectKind::Delay, [0.6, 0.0, 0.4, 0.3], [1.0, 0.0, 0.0, 0.0]);
    let mut bass = Sound::new("low road", Kind::Layers, [0.45, 0.5, 0.4, 0.12], env(0.002, 0.35, 0.6, 0.08));
    bass.engine_shifted = [reel_dsp::layers::second_value(-1200.0), 0.1, 0.5, 0.62];
    let mut pad = Sound::new("long fog", Kind::PulsePair, [0.45, 0.6, 0.15, 0.6], env(0.5, 0.8, 0.8, 1.2));
    pad.effect = effect(EffectKind::Phaser, [0.5, 0.45, 0.3, 0.5], [0.0; 4]);
    pad.play.volume = 0.5;
    let mut lead = Sound::new("porch light", Kind::Dual, [0.67, 0.6, 0.6, 0.15], env(0.015, 0.4, 0.75, 0.5));
    lead.effect = effect(EffectKind::CoilReverb, [0.5, 0.5, 0.5, 0.4], [0.0; 4]);
    [arp, bass, pad, lead]
}

/// The panel under a pair of hands: every press is a finger on it, and the fingers down on each
/// filmed frame are written beside the pictures as `frame,finger,x,y`.
struct Rig {
    g: Glue,
    down: BTreeMap<u64, Pos2>,
    log: Option<std::fs::File>,
}

/// The finger that works the controls; a key's finger is numbered by its note.
const CONTROLS: u64 = 200;

impl Rig {
    fn frame(&mut self, events: Vec<Event>) {
        if let (Some(film), Some(log)) = (&self.g.film, &mut self.log)
            && film.frames.is_multiple_of(film.every)
        {
            for (id, p) in &self.down {
                writeln!(log, "{},{id},{:.1},{:.1}", film.written, p.x, p.y).unwrap();
            }
        }
        self.g.frame(events);
    }

    fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.frame(vec![]);
        }
    }

    fn start(&mut self, id: u64, p: Pos2) -> Event {
        self.down.insert(id, p);
        finger(id, TouchPhase::Start, p)
    }

    fn end(&mut self, id: u64) -> Option<Event> {
        self.down.remove(&id).map(|p| finger(id, TouchPhase::End, p))
    }

    /// Reaches for a control and taps it.
    fn tap(&mut self, c: Control) {
        self.idle(15);
        let p = self.g.control(c);
        let e = self.start(CONTROLS, p);
        self.frame(vec![e]);
        self.idle(7);
        let e = self.end(CONTROLS).unwrap();
        self.frame(vec![e]);
    }

    fn roll(&mut self, dir: Option<PathBuf>) {
        let Some(dir) = dir else { return };
        std::fs::create_dir_all(&dir).unwrap();
        self.log = Some(std::fs::File::create(dir.join("touches.csv")).unwrap());
        self.g.film = Some(Film::new(&dir, 2));
    }

    fn cut(&mut self) {
        self.g.film = None;
        self.log = None;
    }

    /// Runs `part` from the frame the tape starts at, filming bars `film` into `dir`; returns
    /// the sound of those bars with `JOIN` frames more.
    fn run(&mut self, part: &Part, octave: i32, frames: usize, film: (usize, usize), dir: Option<PathBuf>) -> Vec<f32> {
        let base = 60 + 12 * octave;
        let mut turning: Option<(f32, usize)> = None;
        let mut release = None;
        let mut from = 0;
        for f in 0..frames {
            if f == film.0 {
                from = self.g.heard.len();
                self.roll(dir.clone());
            }
            if f == film.1 {
                self.cut();
            }
            let mut events = vec![];
            if let Some((per, left)) = turning {
                let p = self.down[&CONTROLS] - vec2(0.0, per);
                self.down.insert(CONTROLS, p);
                events.push(finger(CONTROLS, TouchPhase::Move, p));
                turning = (left > 1).then_some((per, left - 1));
                if left <= 1 {
                    events.extend(self.end(CONTROLS));
                }
            }
            if release.take_if(|r| *r == f).is_some() {
                events.extend(self.end(CONTROLS));
            }
            for up in [true, false] {
                for (_, d) in part.at.iter().filter(|(at, _)| *at == f) {
                    match *d {
                        Do::Up(n) if up => events.extend(self.end(n as u64)),
                        Do::Down(n) if !up => {
                            let p = self.g.key_at(n as i32 - base);
                            events.push(self.start(n as u64, p));
                        }
                        Do::Press(c) if !up => {
                            let p = self.g.control(c);
                            events.push(self.start(CONTROLS, p));
                            release = Some(f + 8);
                        }
                        Do::Turn(i, per, n) if !up => {
                            let p = self.g.encoder(i);
                            events.push(self.start(CONTROLS, p));
                            turning = Some((per, n));
                        }
                        _ => {}
                    }
                }
            }
            self.frame(events);
        }
        self.cut();
        let to = (from + ((film.1 - film.0) * 800 + JOIN) * 2).min(self.g.heard.len());
        self.g.heard[from..to].to_vec()
    }

    /// Picks sound `s`, arms track `t`, starts the tape and waits out the count-in, pressing
    /// `during` meanwhile. Films it all into `dir`, with its sound.
    fn record(&mut self, t: usize, s: usize, octave: i32, during: Option<Control>, dir: Option<PathBuf>) {
        self.g.press(Control::Mode(Mode::Tape));
        self.g.tap_key(Key::Home);
        let from = self.g.heard.len();
        self.roll(dir.clone());
        self.tap(Control::Mode(Mode::Synth));
        self.tap(Control::Sound(s));
        while self.g.app.panel.model.octave != octave {
            let up = self.g.app.panel.model.octave < octave;
            self.tap(if up { Control::OctaveUp } else { Control::OctaveDown });
        }
        self.tap(Control::Mode(Mode::Tape));
        self.tap(Control::T(t));
        self.tap(Control::Rec);
        self.tap(Control::Play);
        if let Some(c) = during {
            self.tap(c);
        }
        let mut waited = 0;
        while self.g.app.panel.model.tape.live.recording.is_none() {
            self.idle(1);
            waited += 1;
            assert!(waited < 600, "recording never starts: {}", self.g.status());
        }
        self.cut();
        let m = &self.g.app.panel.model;
        assert_eq!(m.tempo.bpm, BPM);
        assert_eq!(m.tape.live.recording, Some(t));
        println!("track {} rolls, head {}", t + 1, m.tape.live.head);
        if let Some(d) = dir {
            write_wav(&d.join("sound.wav"), &self.g.heard[from..]);
        }
    }

    fn stop(&mut self) {
        self.g.press(Control::Stop);
        self.g.seconds(1.0);
        println!("{}", self.g.status());
    }
}

/// Puts `next` after `all`, whose last `JOIN` frames fade into it.
fn join(all: &mut Vec<f32>, next: &[f32]) {
    let n = if all.is_empty() { 0 } else { JOIN * 2 };
    let at = all.len() - n;
    for i in 0..n {
        let x = (i / 2) as f32 / JOIN as f32;
        all[at + i] = all[at + i] * (1.0 - x) + next[i] * x;
    }
    all.extend(&next[n..]);
}

/// Each caption as a strip for a tall film and one for a wide film.
fn captions(dir: &Path) {
    use egui::{Align2, Color32, FontId, Rect, pos2};
    for (shape, size, ppp, title_at, line_at, px) in [
        ("tall", [450.0, 100.0], 2.4, 36.0, 76.0, [34.0, 18.0]),
        ("wide", [1280.0, 94.0], 1.5, 32.0, 66.0, [28.0, 17.0]),
    ] {
        let dir = dir.join(shape);
        std::fs::create_dir_all(&dir).unwrap();
        for (bar, title, line) in CAPTIONS {
            let canvas = reel_app::ui::render::render(size, ppp, &[], |ui| {
                let p = ui.painter();
                p.rect_filled(Rect::from_min_size(pos2(0.0, 0.0), size.into()), 0.0, Color32::from_rgb(38, 39, 43));
                let at = |y, text: &str, px, c| {
                    let r = p.text(pos2(size[0] / 2.0, y), Align2::CENTER_CENTER, text, FontId::proportional(px), c);
                    assert!(r.width() < size[0] - 24.0, "{text:?} is {} wide", r.width());
                };
                at(title_at, title, px[0], Color32::WHITE);
                at(line_at, line, px[1], Color32::from_rgb(255, 190, 110));
            });
            canvas.write_png(&dir.join(format!("{bar:02}.png"))).unwrap();
        }
    }
}

fn write_wav(path: &Path, samples: &[f32]) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 48_000,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for s in samples {
        w.write_sample(*s).unwrap();
    }
    w.finalize().unwrap();
}

#[test]
#[ignore = "makes the tune's film: just media tune <dir>"]
fn tune() {
    let Some(out) = std::env::var("REELSYNTH_MEDIA_DIR").ok().filter(|s| !s.is_empty()) else { return };
    let out = Path::new(&out);
    let frames = out.join("tune");
    let sound_only = std::env::var("REELSYNTH_SOUND_ONLY").is_ok();
    if !sound_only {
        std::fs::create_dir(&frames).expect("a folder with no tune in it yet");
    }
    let dir = |name: &str| (!sound_only).then(|| frames.join(name));
    captions(&out.join("captions"));
    let mut g = Glue::with("media-tune", reel_app::host::FakeHost::with(common::lists()), SIZE);
    g.ppp = PPP;
    for (i, s) in sounds().into_iter().enumerate() {
        g.app.panel.model.sounds.synth.load(i, s, None).unwrap();
    }
    g.press(Control::Tempo);
    g.turn_drag(0, (BPM - 120.0) as i32);
    g.tap_key(Key::Escape);
    let end = BARS * BAR;
    let mut all = vec![];

    g.press(Control::Mode(Mode::Synth));
    g.press(Control::Seq);
    g.row("Arpeggiator");
    g.row("Arpeggiator");
    g.turn_drag(0, -1);
    g.turn_drag(1, 3);
    println!("{:?}", reel_app::panel::sequencer::phrase(&g.app.panel.model).arp);
    let mut arp = Part::new();
    for (at, len, notes) in CHORDS {
        for n in notes {
            arp.note(at * BEAT, len * BEAT - 4, n);
        }
    }
    let mut r = Rig { g, down: BTreeMap::new(), log: None };
    r.record(0, 0, 0, Some(Control::Seq), None);
    arp.then(2 * BAR - 60, Do::Press(Control::Mode(Mode::Synth)));
    arp.then(2 * BAR - 30, Do::Press(Control::T(0)));
    arp.then(2 * BAR + BEAT, Do::Turn(2, 0.67, 5 * BEAT));
    let heard = r.run(&arp, 0, end + BAR, (0, 4 * BAR), dir("1-play"));
    join(&mut all, &heard);
    r.stop();
    r.g.press(Control::Seq);
    if r.g.app.panel.model.seq.on {
        r.g.press(Control::Seq);
    }

    let mut bass = Part::new();
    for (at, len, n) in BASS {
        bass.note(at * BEAT, len * BEAT - 4, n);
    }
    r.record(1, 1, -1, None, dir("2-setup"));
    let heard = r.run(&bass, -1, end + BAR, (0, 4 * BAR), dir("2-play"));
    join(&mut all, &heard);
    r.stop();

    let mut pad = Part::new();
    for (at, len, notes) in CHORDS {
        for n in notes {
            pad.note(at * BEAT, len * BEAT - 4, n);
        }
    }
    r.record(2, 2, 0, None, dir("3-setup"));
    pad.then(30, Do::Press(Control::Mode(Mode::Synth)));
    pad.then(60, Do::Press(Control::T(2)));
    pad.then(BAR + BEAT, Do::Turn(0, 0.67, 3 * BEAT));
    let heard = r.run(&pad, 0, end + BAR, (0, 4 * BAR), dir("3-play"));
    join(&mut all, &heard);
    r.stop();

    let mut lead = Part::new();
    for (at, len, n) in MELODY {
        lead.note(at * BEAT / 4, len * BEAT / 4 - 2, n);
    }
    r.record(3, 3, 0, None, dir("4-setup"));
    lead.then(6 * BAR, Do::Press(Control::Mode(Mode::Mixer)));
    let heard = r.run(&lead, 0, end + 2 * BAR, (4 * BAR, end + BAR), dir("4-play"));
    join(&mut all, &heard);
    r.stop();

    write_wav(&out.join("tune.wav"), &all);
    let peak = all.iter().fold(0.0f32, |a, s| a.max(s.abs()));
    println!("{:.1} s, peak {peak:.3}", all.len() as f32 / 96_000.0);
    assert!(peak > 0.1, "the tune is silent");
}
