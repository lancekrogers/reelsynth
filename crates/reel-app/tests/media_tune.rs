//! A short film of an original tune built on the tape, one track at a time: arpeggio, bass, pad,
//! then the melody. No window and no sound device: the panel is driven through the window's glue,
//! painted offscreen, with the engine's own sound. `just media tune <dir>` runs it.

mod common;
mod glue;

use egui::{Event, Key, Modifiers, vec2};
use glue::{Film, Glue, button};
use reel_app::panel::{Control, Mode};
use reel_core::{EffectKind, Module, Sound};
use reel_dsp::{Env, Kind};
use std::path::Path;

/// At 100 BPM a sixteenth is exactly nine frames of the window.
const BPM: f64 = 100.0;
const STEP: usize = 9;
const BAR: usize = 16 * STEP;
const BARS: usize = 8;
const SIZE: [f32; 2] = [450.0, 680.0];
const JOIN: usize = 480;
/// What the strip over the panel says, and the bar of the film it comes in at.
const CAPTIONS: [(usize, &str, &str); 5] = [
    (0, "Hold a chord.", "The arpeggiator plays it as a falling run."),
    (4, "Track 2: bass", "Recorded over track 1, like a tape machine."),
    (8, "Track 3: pad", "Through the phaser."),
    (12, "Track 4: the melody", "All four tracks, recorded in the app."),
    (20, "reelsynth", "An original tune. Every sound made in the app."),
];

const NOTE_KEYS: [Key; 17] = [
    Key::A,
    Key::W,
    Key::S,
    Key::E,
    Key::D,
    Key::F,
    Key::T,
    Key::G,
    Key::Y,
    Key::H,
    Key::U,
    Key::J,
    Key::K,
    Key::O,
    Key::L,
    Key::P,
    Key::Semicolon,
];

/// D minor, B flat, G minor, A; twice, then home.
const CHORDS: [[u8; 3]; 4] = [[53, 57, 62], [53, 58, 62], [55, 58, 62], [52, 57, 61]];
const BASS: [[u8; 2]; 4] = [[38, 33], [34, 29], [31, 38], [33, 40]];
/// The bass rhythm in sixteenths: where each note starts, how long it is, and whether it is the
/// chord's other note.
const BASS_LINE: [(usize, usize, usize); 6] = [(0, 3, 0), (3, 2, 0), (6, 2, 0), (8, 2, 0), (11, 3, 0), (14, 2, 1)];
/// The melody: bar, sixteenth, length, note.
const MELODY: [(usize, usize, usize, u8); 24] = [
    (0, 0, 6, 69),
    (0, 6, 6, 74),
    (0, 12, 4, 72),
    (1, 0, 10, 70),
    (1, 10, 6, 65),
    (2, 0, 4, 67),
    (2, 4, 4, 69),
    (2, 8, 4, 70),
    (2, 12, 4, 74),
    (3, 0, 8, 73),
    (3, 8, 8, 69),
    (4, 0, 6, 76),
    (4, 6, 6, 74),
    (4, 12, 4, 69),
    (5, 0, 6, 74),
    (5, 6, 2, 72),
    (5, 8, 8, 70),
    (6, 0, 6, 67),
    (6, 6, 2, 69),
    (6, 8, 4, 70),
    (6, 12, 4, 67),
    (7, 0, 8, 64),
    (7, 8, 8, 73),
    (8, 0, 16, 74),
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

/// Runs `part` from the frame the tape starts at, filming bars `from` to `to`; returns the sound
/// of those bars with `JOIN` frames more.
fn run(g: &mut Glue, part: &Part, octave: i32, frames: usize, film: (usize, usize), dir: Option<&Path>) -> Vec<f32> {
    let base = 60 + 12 * octave;
    let mut turning: Option<(egui::Pos2, f32, usize)> = None;
    let mut release: Option<(usize, egui::Pos2)> = None;
    let mut from = 0;
    for f in 0..frames {
        if f == film.0 {
            from = g.heard.len();
            g.film = dir.map(|d| Film::new(d, 2));
            if let (Some(film), Some(d)) = (g.film.as_mut(), dir) {
                film.written = std::fs::read_dir(d).unwrap().count();
            }
        }
        if f == film.1 {
            g.film = None;
        }
        let mut events = vec![];
        if let Some((p, per, left)) = turning {
            let p = p - vec2(0.0, per);
            events.push(Event::PointerMoved(p));
            turning = (left > 1).then_some((p, per, left - 1));
            if left <= 1 {
                events.push(button(p, false, Modifiers::NONE));
            }
        }
        if let Some((_, p)) = release.take_if(|r| r.0 == f) {
            events.push(button(p, false, Modifiers::NONE));
        }
        let key = |note: u8, pressed| {
            let key = NOTE_KEYS[usize::try_from(note as i32 - base).expect("a note under the keys")];
            Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: Modifiers::NONE }
        };
        for up in [true, false] {
            for (_, d) in part.at.iter().filter(|(at, _)| *at == f) {
                match *d {
                    Do::Up(n) if up => events.push(key(n, false)),
                    Do::Down(n) if !up => events.push(key(n, true)),
                    Do::Press(c) if !up => {
                        let p = g.control(c);
                        events.extend([Event::PointerMoved(p), button(p, true, Modifiers::NONE)]);
                        release = Some((f + 5, p));
                    }
                    Do::Turn(i, per, n) if !up => {
                        let p = g.encoder(i);
                        events.extend([Event::PointerMoved(p), button(p, true, Modifiers::NONE)]);
                        turning = Some((p, per, n));
                    }
                    _ => {}
                }
            }
        }
        g.frame(events);
    }
    g.film = None;
    let to = (from + ((film.1 - film.0) * 800 + JOIN) * 2).min(g.heard.len());
    g.heard[from..to].to_vec()
}

/// Picks sound `s`, arms track `t`, starts the tape at its beginning and waits out the count-in.
fn record(g: &mut Glue, t: usize, s: usize, octave: i32) {
    g.press(Control::Mode(Mode::Synth));
    g.press(Control::Sound(s));
    while g.app.panel.model.octave != octave {
        g.press(if g.app.panel.model.octave < octave { Control::OctaveUp } else { Control::OctaveDown });
    }
    g.press(Control::Mode(Mode::Tape));
    g.press(Control::T(t));
    g.tap_key(Key::Home);
    g.press(Control::Rec);
    g.press(Control::Play);
    let mut waited = 0;
    while g.app.panel.model.tape.live.recording.is_none() {
        g.idle(1);
        waited += 1;
        assert!(waited < 600, "recording never starts: {}", g.status());
    }
    let m = &g.app.panel.model;
    assert_eq!(m.tempo.bpm, BPM);
    println!("track {} rolls after {waited} frames, head {}", t + 1, m.tape.live.head);
}

fn stop(g: &mut Glue) {
    g.press(Control::Stop);
    g.seconds(0.5);
    println!("{}", g.status());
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

/// The strip over the panel with each caption, one picture each.
fn captions(dir: &Path) {
    use egui::{Align2, Color32, FontId, Rect, pos2};
    std::fs::create_dir_all(dir).unwrap();
    for (bar, title, line) in CAPTIONS {
        let size = [SIZE[0], 800.0 - SIZE[1]];
        let canvas = reel_app::ui::render::render(size, 2.4, &[], |ui| {
            let p = ui.painter();
            p.rect_filled(Rect::from_min_size(pos2(0.0, 0.0), size.into()), 0.0, Color32::from_rgb(38, 39, 43));
            let at = |y, text: &str, px, c| {
                let r = p.text(pos2(size[0] / 2.0, y), Align2::CENTER_CENTER, text, FontId::proportional(px), c);
                assert!(r.width() < size[0] - 24.0, "{text:?} is {} wide", r.width());
            };
            at(58.0, title, 32.0, Color32::WHITE);
            at(94.0, line, 17.0, Color32::from_rgb(255, 190, 110));
        });
        canvas.write_png(&dir.join(format!("{bar:02}.png"))).unwrap();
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
    let dir = (!sound_only).then_some(frames.as_path());
    if !sound_only {
        captions(&out.join("captions"));
    }
    let mut g = Glue::with("media-tune", reel_app::host::FakeHost::with(common::lists()), SIZE);
    g.ppp = 2.4;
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
    g.turn_drag(1, 3);
    g.turn_drag(2, 1);
    g.press(Control::Shift);
    g.turn_drag(1, 1);
    g.press(Control::Shift);
    println!("{:?}", reel_app::panel::sequencer::phrase(&g.app.panel.model).arp);
    let mut arp = Part::new();
    for bar in 0..BARS {
        for n in CHORDS[bar % 4] {
            arp.note(bar * BAR, BAR, n);
        }
    }
    for n in CHORDS[0] {
        arp.note(end, 2 * STEP, n);
    }
    record(&mut g, 0, 0, -1);
    arp.then(2, Do::Press(Control::Seq));
    arp.then(2 * BAR - 40, Do::Press(Control::Mode(Mode::Synth)));
    arp.then(2 * BAR - 20, Do::Press(Control::T(0)));
    arp.then(2 * BAR, Do::Turn(2, 0.75, BAR + BAR / 2));
    let heard = run(&mut g, &arp, -1, end + BAR, (0, 4 * BAR), dir);
    join(&mut all, &heard);
    stop(&mut g);
    g.press(Control::Seq);
    if g.app.panel.model.seq.on {
        g.press(Control::Seq);
    }

    let mut bass = Part::new();
    for bar in 0..BARS {
        for (at, len, which) in BASS_LINE {
            bass.note(bar * BAR + at * STEP, len * STEP - 2, BASS[bar % 4][which]);
        }
    }
    bass.note(end, 12 * STEP, 38);
    record(&mut g, 1, 1, -3);
    let heard = run(&mut g, &bass, -3, end + BAR, (4 * BAR, 8 * BAR), dir);
    join(&mut all, &heard);
    stop(&mut g);

    let mut pad = Part::new();
    for bar in 0..BARS {
        for n in CHORDS[bar % 4] {
            pad.note(bar * BAR, BAR - 2, n);
        }
    }
    for n in CHORDS[0] {
        pad.note(end, 12 * STEP, n);
    }
    record(&mut g, 2, 2, -1);
    pad.then(6, Do::Press(Control::Mode(Mode::Synth)));
    pad.then(20, Do::Press(Control::T(2)));
    pad.then(BAR, Do::Turn(0, 0.5, BAR));
    let heard = run(&mut g, &pad, -1, end + BAR, (0, 4 * BAR), dir);
    join(&mut all, &heard);
    stop(&mut g);

    let mut lead = Part::new();
    for (bar, at, len, n) in MELODY {
        lead.note(bar * BAR + at * STEP, len * STEP - 1, n);
    }
    record(&mut g, 3, 3, 0);
    lead.then(4 * BAR, Do::Press(Control::Mode(Mode::Mixer)));
    let heard = run(&mut g, &lead, 0, end + 2 * BAR, (0, end + BAR + BAR / 2), dir);
    join(&mut all, &heard);
    stop(&mut g);

    write_wav(&out.join("tune.wav"), &all);
    let peak = all.iter().fold(0.0f32, |a, s| a.max(s.abs()));
    println!("{:.1} s, peak {peak:.3}", all.len() as f32 / 96_000.0);
    assert!(peak > 0.1, "the tune is silent");
}
