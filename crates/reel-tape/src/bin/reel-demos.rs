use reel_dsp::analysis::*;
use reel_dsp::measure::{aliasing_db, demo_settings as settings};
use reel_dsp::{self as dsp, Env, Event, Kind, Params, SR, render_with, seconds};
use reel_dsp::{Frame, left, pan, wav};
use reel_tape::interp::Interp;
use reel_tape::{CacheConfig, RATE, Style, Tape, Tapes, WriteModel};
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::time::Instant;

const SRD: f64 = SR as f64;

fn demo_events(sr: f32) -> (Vec<Event>, usize) {
    let mut ev = Vec::new();
    let step = 0.25;
    for (i, n) in [60u8, 64, 67, 72, 76, 72, 67, 64].iter().enumerate() {
        let t = i as f32 * step;
        ev.push(Event::on(seconds(t, sr), *n, 0.8));
        ev.push(Event::off(seconds(t + step * 0.8, sr), *n));
    }
    for n in [48u8, 60, 64, 67, 71] {
        ev.push(Event::on(seconds(2.1, sr), n, 0.7));
        ev.push(Event::off(seconds(3.6, sr), n));
    }
    (ev, seconds(5.0, sr))
}

fn melody(notes: &[(f32, u8, f32)], sr: f32) -> Vec<Event> {
    let mut ev = Vec::new();
    for &(t, n, d) in notes {
        ev.push(Event::on(seconds(t, sr), n, 0.85));
        ev.push(Event::off(seconds(t + d, sr), n));
    }
    ev
}

fn phrase_a() -> Vec<Frame> {
    let s = &settings(Kind::Fm)[1];
    let notes = [
        (0.0, 72, 0.2),
        (0.25, 76, 0.2),
        (0.5, 79, 0.2),
        (0.75, 84, 0.4),
        (1.25, 83, 0.2),
        (1.5, 79, 0.2),
        (1.75, 76, 0.2),
        (2.0, 74, 0.6),
        (2.75, 72, 0.8),
    ];
    pan(&dsp::render(Kind::Fm, s.params, s.env, &melody(&notes, SR), seconds(4.0, SR), SR), -0.35)
}

fn phrase_b() -> Vec<Frame> {
    let s = &settings(Kind::String)[0];
    let notes = [
        (0.0, 48, 0.4),
        (0.5, 48, 0.2),
        (0.75, 55, 0.4),
        (1.25, 53, 0.4),
        (1.75, 52, 0.2),
        (2.0, 50, 0.6),
        (2.75, 48, 1.0),
    ];
    pan(&dsp::render(Kind::String, s.params, s.env, &melody(&notes, SR), seconds(4.0, SR), SR), 0.35)
}

fn phrase_bright() -> Vec<Frame> {
    let s = &settings(Kind::Phase)[1];
    let notes = [(0.0, 84, 0.2), (0.25, 91, 0.2), (0.5, 96, 0.2), (0.75, 91, 0.2), (1.0, 88, 0.4), (1.5, 96, 0.6)];
    pan(&dsp::render(Kind::Phase, s.params, s.env, &melody(&notes, SR), seconds(2.5, SR), SR), 0.0)
}

fn write(dir: &Path, name: &str, frames: &[Frame], list: &mut Vec<String>) {
    let pk = frames.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
    wav::write(&dir.join(name), frames, RATE).expect("write wav");
    list.push(format!("{name}  ({:.2} s, peak {:.2})", frames.len() as f64 / SRD, pk));
}

fn spectral_centroid(x: &[f32]) -> f64 {
    let (mut num, mut den) = (0.0, 0.0);
    let mut f = 50.0;
    while f < 16_000.0 {
        let m = tone(x, f, SRD);
        num += f * m;
        den += m;
        f += 25.0;
    }
    num / den.max(1e-12)
}

fn time_voices(kind: Kind, p: Params, voices: usize) -> f64 {
    let env = Env { attack: 0.005, decay: 0.5, sustain: 0.8, release: 0.3 };
    let frames = seconds(10.0, SR);
    let ev: Vec<Event> = (0..voices).map(|i| Event::on(0, 48 + 3 * i as u8, 0.8)).collect();
    let t = Instant::now();
    let out = dsp::render(kind, black_box(p), env, black_box(&ev), frames, SR);
    black_box(&out);
    t.elapsed().as_secs_f64() / 10.0
}

fn multitone(secs: f64) -> Vec<Frame> {
    let freqs = [220.0, 1000.0, 3000.0, 5000.0, 7000.0];
    (0..(secs * SRD) as usize)
        .map(|i| {
            let t = i as f64 / SRD;
            let v: f64 = freqs.iter().map(|f| 0.15 * (std::f64::consts::TAU * f * t).sin()).sum();
            [v as f32, (0.5 * v) as f32]
        })
        .collect()
}

fn sine(freq: f64, secs: f64, amp: f32) -> Vec<Frame> {
    (0..(secs * SRD) as usize)
        .map(|i| {
            let v = amp * (std::f64::consts::TAU * freq * i as f64 / SRD).sin() as f32;
            [v, v]
        })
        .collect()
}

fn round_trip(model: WriteModel, speed: &dyn Fn(usize) -> f64) -> f64 {
    let x = multitone(2.0);
    let mut t = Tape::new(60 * RATE as i64);
    t.record(0, 1000.0, &x, speed, model);
    let out = t.play(1000.0, x.len(), speed);
    let (a, b) = (4000, x.len() - 4000);
    error_db(&left(&out[a..b]), &left(&x[a..b]))
}

/// Every key of a kit, a quarter of a second apart.
fn kit_in_turn(tones: &reel_dsp::two_tone::Tones) -> Vec<f32> {
    let env = Env { attack: 0.0, decay: 0.1, sustain: 1.0, release: 2.0 };
    let mut s = dsp::Synth::new(Kind::TwoTone, tones[0].main, env, SR);
    tones.iter().enumerate().for_each(|(k, t)| s.set_tone(k, *t));
    let mut out = vec![0.0; seconds(0.25 * tones.len() as f32 + 1.5, SR)];
    for (k, part) in out.chunks_mut(seconds(0.25, SR)).enumerate() {
        if k < tones.len() {
            s.note_on(60 + k as u8, 0.8);
        }
        s.render(part);
        if k < tones.len() {
            s.note_off(60 + k as u8);
        }
    }
    out
}

fn main() {
    let Some(dir) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: reel-demos <output dir>");
        std::process::exit(2);
    };
    std::fs::create_dir_all(&dir).expect("create output dir");
    let mut files = Vec::new();

    println!("== engines: demos, centroid, decay, aliasing ==");
    let (ev, len) = demo_events(SR);
    for kind in Kind::MODELLED {
        for (i, s) in settings(kind).iter().enumerate() {
            let frames = if kind.stereo() {
                dsp::render_frames(kind, s.values(), s.env, &ev, len, SR)
            } else {
                pan(&dsp::render(kind, s.values(), s.env, &ev, len, SR), 0.0)
            };
            write(&dir, &format!("{}_{}_{}.wav", kind.name(), i + 1, s.label), &frames, &mut files);
            let single = dsp::render(kind, s.values(), s.env, &[Event::on(0, 57, 0.8)], seconds(4.0, SR), SR);
            let cent = spectral_centroid(&single[seconds(0.1, SR)..seconds(0.3, SR)]);
            let decay = decay_time(&single, seconds(0.05, SR), 20.0, SRD)
                .map(|d| format!("{d:.2}s"))
                .unwrap_or_else(|| "held".into());
            let alias = if kind == Kind::String {
                "n/a (noise excitation)".to_string()
            } else {
                let a = |note, os| aliasing_db(kind, s.values(), s.env, note, os);
                format!("A3 1x {:.1} 4x {:.1} dB, C7 1x {:.1} 4x {:.1} dB", a(57, 1), a(57, 4), a(96, 1), a(96, 4))
            };
            println!(
                "{:>6} {:<15} params {:?}  centroid(A3) {:>6.0} Hz  -20dB {:>6}  aliasing {}",
                kind.name(),
                s.label,
                s.params,
                cent,
                decay,
                alias
            );
        }
    }

    for (name, tones) in reel_dsp::two_tone::KITS {
        let frames = pan(&kit_in_turn(&tones()), 0.0);
        let file = format!("{}_{}.wav", Kind::TwoTone.name(), name.to_lowercase().replace(' ', "_"));
        write(&dir, &file, &frames, &mut files);
    }

    for (kind, label) in [(Kind::Fm, "metal_branch"), (Kind::Phase, "saw_bright")] {
        let (i, s) = settings(kind).into_iter().enumerate().find(|(_, s)| s.label == label).expect("setting");
        let mono = render_with(kind, s.values(), s.env, &ev, len, SR, 1);
        write(&dir, &format!("{}_{}_{}_1x.wav", kind.name(), i + 1, s.label), &pan(&mono, 0.0), &mut files);
    }

    println!(
        "\n== CPU, single-threaded, this machine, default oversampling (FM, Phase, the wave shaper and two-layer 4x) =="
    );
    for kind in Kind::MODELLED {
        let p = settings(kind)[1].params;
        let one = time_voices(kind, p, 1);
        let eight = time_voices(kind, p, 8);
        println!(
            "{:>6}: 1 voice {:.3}% of one core, 8 voices {:.3}%  ({:.0} ns/sample/voice)",
            kind.name(),
            one * 100.0,
            eight * 100.0,
            eight / 8.0 / SRD * 1e9
        );
    }

    println!(
        "\n== tape: round trip (record and replay with the same speed curve), error vs input; tones 220 Hz to 7 kHz =="
    );
    let ramp = |n: usize| 0.5 + 1.5 * n as f64 / 88_200.0;
    let curves: [(&str, &dyn Fn(usize) -> f64); 4] =
        [("speed 1", &|_| 1.0), ("speed 0.5", &|_| 0.5), ("speed 2", &|_| 2.0), ("ramp 0.5->2", &ramp)];
    for (name, c) in curves {
        println!(
            "  {name:<12} resampled {:>6.1} dB   nearest {:>6.1} dB",
            round_trip(WriteModel::Resampled, c),
            round_trip(WriteModel::Nearest, c)
        );
    }

    println!("\n== tape: what a slow write keeps ==");
    for (model, name) in [(WriteModel::Resampled, "resampled"), (WriteModel::Nearest, "nearest")] {
        for f in [5_000.0, 8_000.0, 9_500.0, 11_000.0, 15_000.0] {
            let mut t = Tape::new(60 * RATE as i64);
            t.record(0, 0.0, &sine(f, 1.0, 0.5), |_| 0.5, model);
            let out = left(&t.play(0.0, 44_100, |_| 0.5)[4000..40_000]);
            let kept = tone(&out, f, SRD) / 0.5;
            let alias_f = (44_100.0 - 2.0 * f) / 2.0;
            let alias = if 2.0 * f > 22_050.0 {
                format!(", fold at {alias_f:.0} Hz {:.1} dB", db(tone(&out, alias_f, SRD) / 0.5))
            } else {
                String::new()
            };
            println!("  write 0.5 / read 0.5, {name:<9} {f:>6.0} Hz kept {:>6.1} dB{alias}", db(kept));
        }
    }

    println!("\n== tape: fast read (play at 2) of a 15 kHz tone, alias at 14.1 kHz ==");
    for mode in [Interp::BandLimited, Interp::Hermite] {
        let mut t = Tape::new(60 * RATE as i64);
        t.interp = mode;
        t.record(0, 0.0, &sine(15_000.0, 1.0, 0.5), |_| 1.0, WriteModel::Resampled);
        let out = left(&t.play(0.0, 20_000, |_| 2.0)[1000..19_000]);
        println!("  {mode:?}: {:.1} dB", db(tone(&out, 14_100.0, SRD) / 0.5));
    }

    println!("\n== tape: read cost, 4 tracks, per second of output ==");
    let mut t = Tape::new(60 * RATE as i64);
    let x = multitone(10.0);
    for tr in 0..4 {
        t.record(tr, 0.0, &x, |_| 1.0, WriteModel::Resampled);
    }
    let cases = [
        (Interp::Hermite, 1.0, 0.0),
        (Interp::BandLimited, 1.0, 0.0),
        (Interp::BandLimited, 1.0, 0.5),
        (Interp::BandLimited, 0.7, 0.0),
        (Interp::BandLimited, 2.0, 0.0),
        (Interp::BandLimited, 4.0, 0.0),
    ];
    for (mode, speed, head) in cases {
        t.interp = mode;
        let n = seconds(2.0, SR);
        let start = Instant::now();
        black_box(t.play(head, n, |_| speed));
        let cost = start.elapsed().as_secs_f64() / 2.0 * 100.0;
        println!("  {mode:?} at speed {speed}, head start {head}: {cost:.2}% of one core");
    }

    println!("\n== tape: memory ==");
    let mut t = Tape::default();
    let minute = multitone(60.0);
    t.record(0, 0.0, &minute, |_| 1.0, WriteModel::Resampled);
    let (live1, _) = t.memory();
    t.record(0, 0.0, &minute, |_| 1.0, WriteModel::Resampled);
    let (live2, all2) = t.memory();
    t.split(0, 1_000_000);
    t.lift(0, 10);
    t.drop_at(0, 4_000_000);
    let (live3, all3) = t.memory();
    let mb = |b: usize| b as f64 / 1e6;
    println!("  1 min stereo f32 recorded: {:.2} MB", mb(live1));
    println!("  after a full overdub: live {:.2} MB, with undo history {:.2} MB", mb(live2), mb(all2));
    println!(
        "  after split + lift + drop: live {:.2} MB, with history {:.2} MB (edits copy no audio)",
        mb(live3),
        mb(all3)
    );
    println!("  full tape, 4 tracks x 6 min: {:.0} MB live", mb(live1) * 4.0 * 6.0);

    storage(&dir);

    println!("\n== tape demos ==");
    let a = phrase_a();
    let b = phrase_b();
    let mut t = Tape::default();
    t.record(0, 0.0, &a, |_| 1.0, WriteModel::Resampled);
    let n = a.len();
    write(&dir, "tape_01_normal.wav", &t.play(0.0, n, |_| 1.0), &mut files);
    write(&dir, "tape_02_double_speed.wav", &t.play(0.0, n / 2, |_| 2.0), &mut files);
    t.interp = Interp::Hermite;
    write(&dir, "tape_02b_double_speed_hermite.wav", &t.play(0.0, n / 2, |_| 2.0), &mut files);
    t.interp = Interp::BandLimited;
    write(&dir, "tape_03_half_speed.wav", &t.play(0.0, n * 2, |_| 0.5), &mut files);
    write(&dir, "tape_04_reverse.wav", &t.play((n - 1) as f64, n, |_| -1.0), &mut files);
    let ramp_len = n as f64;
    let ramp = move |i: usize| 0.5 + 1.5 * i as f64 / ramp_len;
    let mut r = Tape::default();
    let end = r.record(0, 0.0, &a, ramp, WriteModel::Resampled);
    write(&dir, "tape_05_rec_ramp_play_1.wav", &r.play(0.0, end.ceil() as usize, |_| 1.0), &mut files);
    write(&dir, "tape_05b_rec_ramp_play_ramp.wav", &r.play(0.0, n, ramp), &mut files);
    let mut rn = Tape::default();
    rn.record(0, 0.0, &a, ramp, WriteModel::Nearest);
    write(&dir, "tape_05c_rec_ramp_nearest_play_ramp.wav", &rn.play(0.0, n, ramp), &mut files);
    let wobble = move |i: usize| 1.0 + 0.5 * (std::f64::consts::TAU * 2.0 * i as f64 / ramp_len).sin();
    write(&dir, "tape_05d_play_speed_wobble.wav", &t.play(0.0, n, wobble), &mut files);

    let mut o = Tape::default();
    o.record(0, 0.0, &a, |_| 1.0, WriteModel::Resampled);
    o.record(0, 0.0, &b, |_| 1.0, WriteModel::Resampled);
    let mix = o.play(0.0, n, |_| 1.0);
    write(&dir, "tape_06_overdub_fm_string.wav", &mix, &mut files);
    for st in Style::ALL {
        o.style = st;
        write(&dir, &format!("tape_08_style_{}.wav", st.name), &o.play(0.0, n, |_| 1.0), &mut files);
        o.style = Style::CLEAN;
    }
    o.style = Style::WORN;
    write(&dir, "tape_08e_style_worn_half_speed.wav", &o.play(0.0, 2 * n, |_| 0.5), &mut files);
    o.style = Style::CLEAN;

    let q = (n / 4) as i64;
    let mut e = Tape::default();
    e.record(0, 0.0, &a, |_| 1.0, WriteModel::Resampled);
    for k in 1..4 {
        e.split(0, k * q);
    }
    e.lift(0, 0);
    e.drop_at(0, 4 * q);
    write(&dir, "tape_07_lift_drop_rotated.wav", &e.play(q as f64, n, |_| 1.0), &mut files);

    let bright = phrase_bright();
    let m = bright.len();
    let mut slow = Tape::default();
    slow.record(0, 0.0, &bright, |_| 0.5, WriteModel::Resampled);
    let mut fast = Tape::default();
    fast.record(0, 0.0, &bright, |_| 2.0, WriteModel::Resampled);
    write(&dir, "tape_09a_bright_direct.wav", &bright, &mut files);
    write(&dir, "tape_09b_rec_half_play_half.wav", &slow.play(0.0, m, |_| 0.5), &mut files);
    write(&dir, "tape_09c_rec_double_play_double.wav", &fast.play(0.0, m, |_| 2.0), &mut files);
    let mut slow_n = Tape::default();
    slow_n.record(0, 0.0, &bright, |_| 0.5, WriteModel::Nearest);
    write(&dir, "tape_09d_rec_half_nearest_play_half.wav", &slow_n.play(0.0, m, |_| 0.5), &mut files);

    println!("\nwrote {} files to {}", files.len(), dir.display());
    for f in files {
        println!("  {f}");
    }
}

fn folder_bytes(dir: &Path) -> u64 {
    std::fs::read_dir(dir).map(|it| it.filter_map(|e| e.ok()?.metadata().ok()).map(|m| m.len()).sum()).unwrap_or(0)
}

/// Writes a full tape (4 tracks x 6 min) under `dir`, times saving, loading and reading it,
/// then removes it.
fn storage(dir: &Path) {
    println!("\n== tape: storage on disk (a full tape under the output dir, removed afterwards) ==");
    let root = dir.join("tape-bench");
    let tapes = Tapes::open(&root).expect("bench tapes folder");
    let (id, mut t) = tapes.create(Some("full")).expect("bench tape");
    let minute = multitone(60.0);
    let start = Instant::now();
    for tr in 0..4 {
        for m in 0..MINUTES_ON_TAPE {
            t.record(tr, (m * 60 * RATE as usize) as f64, &minute, |_| 1.0, WriteModel::Resampled);
        }
    }
    t.save().expect("save bench tape");
    let written = start.elapsed().as_secs_f64();
    let folder = t.folder().expect("bench folder").to_path_buf();
    let mb = folder_bytes(&folder.join("chunks")) as f64 / 1e6;
    let audio_s = (4 * MINUTES_ON_TAPE * 60) as f64;
    println!(
        "  recorded 4 x {MINUTES_ON_TAPE} min and saved in {written:.2} s ({:.2}% of real time), {mb:.0} MB on disk",
        written / audio_s * 100.0
    );
    drop(t);
    let start = Instant::now();
    let (t, report) = tapes.load(&id).expect("load bench tape");
    let load = start.elapsed().as_secs_f64() * 1e3;
    let start = Instant::now();
    let mut deck = t.deck(CacheConfig::default());
    let mut out = vec![[0.0; 2]; 1024];
    deck.read_block_loading(t.store(), 0.25, |_| 1.0, &mut out);
    let first = start.elapsed().as_secs_f64() * 1e3;
    println!(
        "  load (manifest and chunk listing): {load:.2} ms; first block of audio: {first:.2} ms; problems {}",
        report.problems.len()
    );
    for speed in [1.0, 2.0, -1.0] {
        let n = seconds(2.0, SR);
        let mut out = vec![[0.0; 2]; n];
        let mut deck = t.deck(CacheConfig::default());
        let head = if speed < 0.0 { 300.0 * RATE as f64 + 0.5 } else { 0.5 };
        let start = Instant::now();
        deck.read_block_loading(t.store(), head, |_| speed, &mut out);
        let cost = start.elapsed().as_secs_f64() / 2.0 * 100.0;
        println!("  read from disk at speed {speed}, 4 tracks, loading included: {cost:.2}% of one core");
    }
    drop(t);
    if let Err(e) = std::fs::remove_dir_all(&root) {
        eprintln!("could not remove {}: {e}", root.display());
    }
}

const MINUTES_ON_TAPE: usize = 6;
