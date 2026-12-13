use reel_audio::NullBackend;
use reel_core::{Command, Instrument, Sounds};
use reel_dsp::analysis::{db, peak_freq, rms};
use reel_dsp::note_hz;

fn left(x: &[f32]) -> Vec<f32> {
    x.chunks(2).map(|f| f[0]).collect()
}

fn sound_cmd(s: &reel_core::Sound) -> Command {
    s.command()
}

#[test]
fn a_note_through_the_null_backend_has_the_same_pitch_and_level_at_44_1_and_48_khz() {
    let sounds = Sounds::default();
    for slot in sounds.synth.slots() {
        let measure = |rate: u32| {
            let (mut tx, mut backend) = NullBackend::new(Instrument::new(rate as f32), 2, rate);
            assert!(tx.ui.send(sound_cmd(&slot.sound)));
            assert!(tx.ui.send(Command::NoteOn { note: 69, velocity: 1.0 }));
            let out = backend.pull(rate as usize / 2, 256);
            assert!(out.chunks(2).all(|f| f[0] == f[1]), "both channels carry the same signal");
            assert!(backend.engine().status().take_peak() > 0.01);
            let l = left(&out)[rate as usize / 10..].to_vec();
            (db(rms(&l)), peak_freq(&l, 200.0, 4000.0, rate as f64))
        };
        let (level44, f44) = measure(44_100);
        let (level48, f48) = measure(48_000);
        let name = &slot.sound.name;
        assert!(level44 > -50.0 && level44 < 0.0, "{name}: {level44:.1} dB");
        assert!((level44 - level48).abs() < 1.0, "{name}: {level44:.1} against {level48:.1} dB");
        let a4 = note_hz(69.0) as f64;
        let on_harmonic = |f: f64| (1200.0 * (f / (a4 * (f / a4).round().max(1.0))).log2()).abs() < 5.0;
        let same = (1200.0 * (f48 / f44).log2()).abs() < 5.0;
        assert!(same || (on_harmonic(f44) && on_harmonic(f48)), "{name}: {f44:.1} against {f48:.1} Hz");
        if slot.sound.engine != reel_dsp::Kind::Fm || name == "soft sine" {
            assert!(on_harmonic(f44) && on_harmonic(f48), "{name}: {f44:.1} {f48:.1} Hz");
        }
    }
}

#[test]
fn note_off_releases_and_the_output_falls_silent() {
    let s = Sounds::default().synth.slot(0).sound.clone();
    let (mut tx, mut backend) = NullBackend::new(Instrument::new(44_100.0), 2, 44_100);
    tx.ui.send(sound_cmd(&s));
    tx.ui.send(Command::NoteOn { note: 60, velocity: 1.0 });
    let on = left(&backend.pull(4410, 128));
    tx.ui.send(Command::NoteOff { note: 60 });
    backend.pull(44_100 * 3, 512);
    let after = left(&backend.pull(4410, 128));
    assert!(db(rms(&on)) > -40.0);
    assert!(db(rms(&after)) < -90.0, "{}", db(rms(&after)));
    assert_eq!(backend.engine().inner().active_voices(), 0);
}

#[test]
fn velocity_scales_the_level_and_soft_is_never_silent() {
    let s = Sounds::default().synth.slot(0).sound.clone();
    let level = |v: f32| {
        let (mut tx, mut backend) = NullBackend::new(Instrument::new(44_100.0), 2, 44_100);
        tx.ui.send(sound_cmd(&s));
        tx.ui.send(Command::NoteOn { note: 60, velocity: v });
        db(rms(&left(&backend.pull(22_050, 256))[4410..]))
    };
    let (full, soft) = (level(1.0), level(0.25));
    assert!(full - soft > 4.0 && full - soft < 12.0, "full {full:.1} soft {soft:.1}");
    assert!(soft > -45.0);
}

#[test]
fn an_engine_swap_lets_the_old_note_ring_and_plays_new_notes_on_the_new_engine() {
    let sounds = Sounds::default();
    let fm = sounds.synth.slot(0).sound.clone();
    let string = sounds.synth.slot(3).sound.clone();
    let (mut tx, mut backend) = NullBackend::new(Instrument::new(44_100.0), 2, 44_100);
    tx.ui.send(sound_cmd(&fm));
    tx.ui.send(Command::NoteOn { note: 60, velocity: 1.0 });
    backend.pull(4410, 256);
    tx.ui.send(sound_cmd(&string));
    tx.ui.send(Command::NoteOn { note: 67, velocity: 1.0 });
    backend.pull(256, 256);
    assert_eq!(backend.engine().inner().engine(), reel_dsp::Kind::String);
    assert_eq!(backend.engine().inner().active_voices(), 2, "the released FM note still rings");
}

#[test]
fn a_full_queue_drops_and_counts_instead_of_blocking() {
    let (mut tx, backend) = NullBackend::new(Instrument::new(44_100.0), 2, 44_100);
    let mut sent = 0;
    for _ in 0..reel_audio::COMMAND_CAPACITY + 10 {
        if tx.ui.send(Command::Bend(0.0)) {
            sent += 1;
        }
    }
    assert_eq!(sent, reel_audio::COMMAND_CAPACITY);
    assert_eq!(backend.engine().status().dropped(), 10);
}

#[test]
fn bend_moves_the_pitch_by_the_bend_range() {
    let s = Sounds::default().synth.slot(0).sound.clone();
    let (mut tx, mut backend) = NullBackend::new(Instrument::new(44_100.0), 2, 44_100);
    tx.ui.send(sound_cmd(&s));
    tx.ui.send(Command::Bend(1.0));
    tx.ui.send(Command::NoteOn { note: 57, velocity: 1.0 });
    let l = left(&backend.pull(44_100, 256));
    let f = peak_freq(&l[4410..], 150.0, 400.0, 44_100.0);
    assert!((1200.0 * (f / note_hz(59.0) as f64).log2()).abs() < 10.0, "{f}");
}

struct Slow(u64);

impl reel_core::Render for Slow {
    type Command = ();
    fn apply(&mut self, _: ()) {}
    fn render(&mut self, out: &mut [f32], _channels: usize) {
        std::thread::sleep(std::time::Duration::from_micros(self.0));
        out.fill(0.0);
    }
}

#[test]
fn a_callback_slower_than_its_audio_counts_as_late() {
    let (_tx, mut engine) = reel_audio::engine_pair(Slow(3_000));
    engine.status().set_rate(48_000);
    let mut out = vec![0.0f32; 64 * 2];
    engine.process(&mut out, 2);
    let t = engine.status().timing();
    assert_eq!((t.callbacks, t.late), (1, 1), "3 ms for 64 frames (1.3 ms) is late");
    assert!(t.longest_ms >= 3.0);
    assert_eq!(t.priority, reel_audio::Priority::Unknown, "only a device callback asks for a priority");
    let (_tx, mut engine) = reel_audio::engine_pair(Slow(0));
    engine.status().set_rate(48_000);
    let mut out = vec![0.0f32; 4096 * 2];
    engine.process(&mut out, 2);
    assert_eq!(engine.status().late(), 0, "an 85 ms block rendered at once is on time");
}

#[test]
fn asking_for_real_time_priority_says_what_happened() {
    let p = std::thread::spawn(reel_audio::raise_priority).join().unwrap();
    if cfg!(target_os = "linux") {
        assert!(matches!(p, reel_audio::Priority::RealTime | reel_audio::Priority::Refused), "{p:?}");
    } else {
        assert_eq!(p, reel_audio::Priority::System);
    }
    assert!(!p.text().is_empty());
}
