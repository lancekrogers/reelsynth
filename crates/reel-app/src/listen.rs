//! Offline renders for listening: each effect, each modulator, both samplers and a mixdown.
//! Nothing here opens a device; every file comes from the same code the app plays through.

use reel_core::mixer::Mix;
use reel_core::{Command, EffectKind, Instrument, ModKind, Module, Render, Sound, Sounds, bounce};
use reel_dsp::sample::Sample;
use reel_dsp::sampler::{DrumSlice, FIRST_DRUM_KEY, SliceMode};
use reel_dsp::{Frame, Kind, wav};
use reel_tape::{MemStore, Tape, WriteModel};
use std::path::Path;
use std::sync::Arc;

pub const RATE: u32 = 48_000;

/// One file and what to listen for in it.
pub struct Listen {
    pub file: String,
    pub what: String,
    pub frames: Vec<Frame>,
}

pub(crate) fn synth(engine: Kind) -> Sound {
    let sounds = Sounds::default();
    let slot = sounds.synth.slots().iter().find(|s| s.sound.engine == engine).expect("a starting sound per engine");
    slot.sound.clone()
}

/// Notes as (start s, key, length s), played on `inst` for `seconds`.
fn play(inst: &mut Instrument, notes: &[(f32, u8, f32)], seconds: f32) -> Vec<Frame> {
    play_at(RATE, inst, notes, seconds)
}

fn play_at(rate: u32, inst: &mut Instrument, notes: &[(f32, u8, f32)], seconds: f32) -> Vec<Frame> {
    play_with(rate, inst, notes, &[], seconds)
}

/// As `play_at`, with MIDI controllers moved at (s, controller, value).
pub(crate) fn play_with(
    rate: u32,
    inst: &mut Instrument,
    notes: &[(f32, u8, f32)],
    moves: &[(f32, u8, u8)],
    seconds: f32,
) -> Vec<Frame> {
    let r = rate as f32;
    let n = (seconds * r) as usize;
    let mut events: Vec<(usize, Command)> =
        moves.iter().map(|&(t, number, value)| ((t * r) as usize, Command::Controller { number, value })).collect();
    for &(t, key, len) in notes {
        let velocity = if key >= 128 { 0.3 } else { 0.8 };
        let key = key & 127;
        events.push(((t * r) as usize, Command::NoteOn { note: key, velocity }));
        events.push((((t + len) * r) as usize, Command::NoteOff { note: key }));
    }
    events.sort_by_key(|e| e.0);
    let mut out = vec![0.0f32; n * 2];
    let mut at = 0;
    let mut next = events.into_iter().peekable();
    while at < n {
        while next.peek().is_some_and(|e| e.0 <= at) {
            inst.apply(next.next().unwrap().1);
        }
        let end = next.peek().map_or(n, |e| e.0.min(n)).min(at + 256).max(at + 1);
        inst.render(&mut out[at * 2..end * 2], 2);
        at = end;
    }
    out.chunks(2).map(|f| [f[0], f[1]]).collect()
}

pub(crate) fn phrase() -> Vec<(f32, u8, f32)> {
    let mut v: Vec<(f32, u8, f32)> =
        [60u8, 64, 67, 72, 67, 64].iter().enumerate().map(|(i, k)| (i as f32 * 0.3, *k, 0.2)).collect();
    v.extend([48u8, 55, 64].map(|k| (2.0, k, 1.5)));
    v
}

/// The phrase's six notes each played soft, then hard; a key of 128 or more marks a soft note.
fn soft_and_hard() -> Vec<(f32, u8, f32)> {
    [60u8, 64, 67, 72, 67, 64]
        .iter()
        .enumerate()
        .flat_map(|(i, k)| [(i as f32 * 0.6, k | 128, 0.2), (i as f32 * 0.6 + 0.3, *k, 0.2)])
        .collect()
}

pub(crate) fn with(sound: &Sound, f: impl FnOnce(&mut Sound)) -> Sound {
    let mut s = sound.clone();
    f(&mut s);
    s
}

/// Controller 1 up and down over two seconds, then controller 2 up over one and a half.
fn wheel_moves() -> Vec<(f32, u8, u8)> {
    let there_and_back = (0..=100).map(|k| (k as f32 * 0.02, 1, (127 - (k - 50i32).abs() * 127 / 50) as u8));
    there_and_back.chain((0..=75).map(|k| (2.0 + k as f32 * 0.02, 2, (k * 127 / 75) as u8))).collect()
}

fn hits() -> (Vec<Frame>, [(f32, f32); 3]) {
    let r = RATE as f32;
    let mut x = Vec::new();
    let mut parts = [(0.0, 0.0); 3];
    let mut noise = 0x1234_5678u32;
    let mut rnd = || {
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        noise as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    for (k, part) in parts.iter_mut().enumerate() {
        let start = x.len();
        for i in 0..(0.4 * r) as usize {
            let t = i as f32 / r;
            let v = match k {
                0 => {
                    (std::f32::consts::TAU * (50.0 * t + 60.0 * (1.0 - (-t * 30.0).exp()) / 30.0)).sin()
                        * (-t * 9.0).exp()
                }
                1 => {
                    0.6 * rnd() * (-t * 18.0).exp()
                        + 0.3 * (std::f32::consts::TAU * 190.0 * t).sin() * (-t * 25.0).exp()
                }
                _ => 0.4 * rnd() * (-t * 60.0).exp(),
            };
            x.push([0.4 * v, 0.4 * v]);
        }
        *part = (start as f32, x.len() as f32);
    }
    let total = x.len() as f32;
    (x, parts.map(|(a, b)| (a / total, b / total)))
}

/// Every file of the listening set, rendered in memory.
pub fn render() -> Vec<Listen> {
    let mut out = Vec::new();
    let mut add = |file: &str, what: &str, frames: Vec<Frame>| {
        out.push(Listen { file: file.into(), what: what.into(), frames });
    };
    let base = synth(Kind::Fm);
    let notes = phrase();
    add("fx_0_dry.wav", "the phrase with no effect or modulator: the reference for the files after it", {
        let s = with(&base, |s| s.effect.on = false);
        play(&mut Instrument::with_sound(RATE as f32, &s), &notes, 5.0)
    });
    for kind in EffectKind::ALL {
        let s = with(&base, |s| s.effect = Module { on: true, ..Module::off(kind) });
        let what = match kind {
            EffectKind::Delay => "echoes at the starting time, fading; the tail after the chord",
            EffectKind::Reverb => "a room around the notes and a tail of about two seconds after the chord",
            EffectKind::LowPassDrive => "darker and thicker than the dry file, with grit on the chord",
            EffectKind::GatedSpace => "a large space a little behind the notes, with a long tail after the chord",
            EffectKind::DynamicLowPass => {
                "dark between the notes, each one opening bright for a moment as it is struck"
            }
            EffectKind::CoilReverb => "a bouncing, metallic ring after each note, each return a falling chirp",
            EffectKind::FeedbackPlate => {
                "a small metallic body around each note, ringing on in a dense, pitched cluster"
            }
            EffectKind::DualFilter => "a narrow, ringing band that opens upward on loud notes, a little distorted",
            EffectKind::VoiceCodec => {
                "the phrase down a bad telephone line: thin and grainy, with data chirps under the notes"
            }
            EffectKind::SidebandDelay => "repeats that climb, each further out of tune than the last",
            EffectKind::Phaser => "hollow notches sweeping slowly up and down through the notes, left and right apart",
            EffectKind::BitReducer => "gritty, with false tones that do not follow the notes",
        };
        add(&format!("fx_{}.wav", kind.id()), what, play(&mut Instrument::with_sound(RATE as f32, &s), &notes, 5.0));
    }
    for kind in ModKind::ALL {
        let s = with(&base, |s| {
            s.effect.on = false;
            s.modulator = Module { on: true, ..Module::off(kind) };
        });
        let what = match kind {
            ModKind::Value => "the engine value it is set to move, swept slowly and evenly",
            ModKind::Tremolo => "the level pulsing, steadily, on every note",
            ModKind::Velocity => {
                "each note played soft then hard: the hard one moves the value it is set to, the soft one less"
            }
            ModKind::Follower => "each note opening bright and settling, as its envelope does",
            ModKind::Randomiser => "the engine's values jumping together, with each note and between them",
            ModKind::MidiControllers => {
                "brighter and back as controller 1 goes up and down, then controller 2 changing the colour"
            }
        };
        let notes = if kind == ModKind::Velocity { soft_and_hard() } else { notes.clone() };
        let moves = if kind == ModKind::MidiControllers { wheel_moves() } else { vec![] };
        let mut inst = Instrument::with_sound(RATE as f32, &s);
        add(&format!("mod_{}.wav", kind.id()), what, play_with(RATE, &mut inst, &notes, &moves, 5.0));
    }

    let source = play(&mut Instrument::with_sound(RATE as f32, &synth(Kind::String)), &[(0.0, 60, 1.2)], 1.5);
    let mut sampler = Sound::new("listen", Kind::Sampler, reel_core::default_params(Kind::Sampler), base.env);
    sampler.sample = Some("listen.wav".into());
    let mut inst = Instrument::with_sound(RATE as f32, &sampler);
    inst.install(Some(Arc::new(Sample::new(source.clone(), RATE as f32))));
    add("sampler_0_source.wav", "a plucked string held on C4: what the synth sampler records", source);
    add(
        "sampler_1_melody.wav",
        "the recording played on keys: in tune, C4 exactly as recorded, higher keys shorter and brighter",
        play(&mut inst, &[(0.0, 60, 0.5), (0.6, 64, 0.5), (1.2, 67, 0.5), (1.8, 72, 0.9), (3.0, 48, 1.0)], 4.5),
    );

    let (kit, parts) = hits();
    let mut drums = Sound::new("listen", Kind::Drums, reel_core::default_params(Kind::Drums), base.env);
    drums.sample = Some("listen.wav".into());
    for (i, (a, b)) in parts.iter().enumerate() {
        drums.slices[i] = DrumSlice { start: *a, end: *b, mode: SliceMode::Once, ..DrumSlice::default() };
    }
    let kit_at = |rate: u32| {
        let mut inst = Instrument::with_sound(rate as f32, &drums);
        for (i, slice) in drums.slices.iter().enumerate() {
            inst.apply(Command::Slice(i as u8, *slice));
        }
        inst.install(Some(Arc::new(Sample::new(kit.clone(), RATE as f32).at_rate(rate as f32))));
        inst
    };
    let mut inst = kit_at(RATE);
    let k = FIRST_DRUM_KEY;
    let beat: Vec<(f32, u8, f32)> = (0..16)
        .flat_map(|i| {
            let t = i as f32 * 0.125;
            let mut v = vec![(t, k + 2, 0.05)];
            if i % 4 == 0 {
                v.push((t, k, 0.1));
            }
            if i % 8 == 4 {
                v.push((t, k + 1, 0.1));
            }
            v
        })
        .collect();
    add(
        "drums_beat.wav",
        "three slices of one recording as kick, snare and hat; each starts cleanly, no clicks",
        play(&mut inst, &beat, 2.5),
    );

    let tr = reel_tape::RATE;
    let on = |sound: &Sound| Instrument::with_sound(tr as f32, sound);
    let mut kit_inst = kit_at(tr);
    let two_bars: Vec<(f32, u8, f32)> = beat
        .iter()
        .chain(beat.iter())
        .enumerate()
        .map(|(i, b)| (b.0 + if i < beat.len() { 0.0 } else { 2.0 }, b.1, b.2))
        .collect();
    let tracks = [
        play_at(tr, &mut on(&with(&base, |s| s.effect.on = false)), &notes, 5.0),
        play_at(tr, &mut on(&synth(Kind::String)), &[(0.0, 36, 1.8), (2.0, 43, 2.5)], 5.0),
        play_at(tr, &mut on(&synth(Kind::Phase)), &[(0.6, 79, 0.3), (1.8, 84, 0.3), (3.0, 76, 0.6)], 5.0),
        play_at(tr, &mut kit_inst, &two_bars, 5.0),
    ];
    let mut tape = Tape::with_store(Tape::default().capacity, Arc::new(MemStore::new()));
    for (t, x) in tracks.iter().enumerate() {
        tape.record(t, 0.0, x, |_| 1.0, WriteModel::Resampled);
    }
    let mut mix = Mix::default();
    mix.eq.values = [0.6, 0.45, 0.6];
    mix.fx = Module { on: true, ..Module::off(EffectKind::Reverb) };
    mix.out.drive = 0.4;
    add(
        "mixdown.wav",
        "four tracks (melody, bass, bell, drums) through the EQ, a master Reverb and some drive: balanced, the drive holding the peaks without pumping",
        bounce::mixdown(&tape, &mix, 120.0, RATE),
    );
    out
}

/// Writes the set into `dir` and returns one line per file.
pub fn write(dir: &Path) -> Result<Vec<String>, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut lines = Vec::new();
    for l in render()
        .into_iter()
        .chain(crate::listen_input::render())
        .chain(crate::listen_mods::render())
        .chain(crate::listen_drums::render())
        .chain(crate::listen_seq::render())
        .chain(crate::listen_tape::render())
        .chain(crate::listen_tempo::render())
        .chain(crate::listen_outs::render())
    {
        let peak = l.frames.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
        wav::write(&dir.join(&l.file), &l.frames, RATE).map_err(|e| format!("{}: {e}", l.file))?;
        lines.push(format!("{}  ({:.1} s, peak {:.2}): {}", l.file, l.frames.len() as f64 / RATE as f64, peak, l.what));
    }
    Ok(lines)
}
