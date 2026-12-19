use reel_core::preset::{parse, to_text};
use reel_core::{Bank, EffectKind, HIT_ENV, ModKind, PresetError, Presets, SLOTS, Sound, Sounds, Stamp};
use reel_dsp::measure::demo_settings;
use reel_dsp::{Event, Kind, PlayMode, SR, render};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!("reelsynth-core-{tag}-{}-{n}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const NOON: Stamp = Stamp { year: 2026, month: 12, day: 12, hour: 12, minute: 0, second: 5 };

fn files(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> =
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

fn dressed() -> Sound {
    let mut s = Bank::synth().sound().clone();
    s.effect.kind = EffectKind::Reverb;
    s.effect.on = true;
    s.effect.params = [0.1, 0.2, 0.3, 0.4];
    s.modulator.kind = ModKind::Tremolo;
    s.modulator.params = [0.9, 0.0, 1.0, 1.0 / 3.0];
    s.play.mode = PlayMode::Legato;
    s.play.portamento = 0.123_456_7;
    s.play.bend_range = 7.0;
    s.play.volume = 0.8;
    s.params = [0.1, 1e-7, 0.999_999_9, 0.3];
    s
}

#[test]
fn selecting_a_slot_plays_its_sound() {
    let mut bank = Bank::synth();
    assert_eq!(bank.slots().len(), SLOTS);
    let ev = [Event::on(0, 57, 0.8), Event::off(10_000, 57)];
    for i in 0..SLOTS {
        let s = bank.select(i).clone();
        let a = render(s.engine, s.params, s.env, &ev, 20_000, SR);
        let mut synth = bank.sound().synth(SR);
        assert_eq!(synth.kind(), s.engine);
        let mut b = vec![0.0; 20_000 + synth.latency()];
        synth.note_on(57, 0.8);
        synth.render(&mut b[..10_000]);
        synth.note_off(57);
        synth.render(&mut b[10_000..]);
        assert!(a[..] == b[synth.latency()..], "slot {i}");
    }
    let names: Vec<&str> = bank.slots().iter().map(|s| s.sound.name.as_str()).collect();
    assert_eq!(names[0], "soft sine");
    let s = Sounds::default();
    assert_eq!(s.drum.slots().len(), SLOTS);
    let all: Vec<&String> = s.synth.slots().iter().chain(s.drum.slots()).map(|s| &s.sound.name).collect();
    for (i, n) in all.iter().enumerate() {
        assert!(!all[..i].contains(n), "two starting sounds are called {n}");
    }
    let fm = demo_settings(Kind::Fm);
    assert_eq!(bank.slot(1).sound.params, fm[1].params);
}

#[test]
fn swapping_the_engine_keeps_envelope_effect_modulator_and_play() {
    let mut bank = Bank::synth();
    bank.load(2, dressed(), None).unwrap();
    let before = bank.slot(2).sound.clone();
    bank.swap_engine(2, Kind::String).unwrap();
    let after = &bank.slot(2).sound;
    assert_eq!(after.engine, Kind::String);
    assert_eq!(after.params, reel_core::default_params(Kind::String));
    assert_eq!(
        (after.env, after.effect, after.modulator, after.play),
        (before.env, before.effect, before.modulator, before.play)
    );
    assert_eq!(after.name, before.name);
    assert!(bank.slot(2).changed());
}

#[test]
fn drums_with_a_sound_per_key_ring_out_and_the_old_envelope_comes_back_after_them() {
    let mut bank = Bank::synth();
    bank.load(2, dressed(), None).unwrap();
    let own = bank.slot(2).sound.env;
    let mut swap = |k: Kind| {
        bank.swap_engine(2, k).unwrap();
        bank.slot(2).sound.env
    };
    assert_ne!(own, HIT_ENV);
    assert_eq!(swap(Kind::TwoTone), HIT_ENV);
    assert_eq!(swap(Kind::Drums), HIT_ENV);
    assert_eq!(swap(Kind::TwoTone), HIT_ENV);
    assert_eq!(swap(Kind::Phase), own, "by way of both drum engines");
    assert_eq!(swap(Kind::Drums), own, "the drum sampler does not use it");
    assert_eq!(swap(Kind::TwoTone), HIT_ENV);
    bank.select(2);
    bank.edit(|s| s.env.release = 0.4);
    let mut swap = |k: Kind| {
        bank.swap_engine(2, k).unwrap();
        bank.slot(2).sound.env
    };
    assert_eq!(swap(Kind::Fm).release, 0.4, "an envelope set by hand is kept");
    bank.load(2, Sound { env: HIT_ENV, ..dressed().with_engine(Kind::TwoTone) }, None).unwrap();
    bank.swap_engine(2, Kind::Fm).unwrap();
    assert!(bank.slot(2).sound.env.release < 1.0, "a saved kit's ringing does not stay on a synth");
}

#[test]
fn revert_restores_the_last_save_and_load() {
    let dir = TempDir::new("revert");
    let presets = Presets::open(dir.path()).unwrap();
    let mut bank = Bank::synth();
    bank.select(4);
    let start = bank.sound().clone();
    bank.edit(|s| s.params[0] = 0.01);
    bank.revert(4).unwrap();
    assert_eq!(bank.sound(), &start);
    bank.edit(|s| s.params = [0.3, 0.3, 0.3, 0.3]);
    bank.save(4, &presets, Some("mine"), NOON).unwrap();
    let saved = bank.sound().clone();
    bank.randomise(4, 9).unwrap();
    bank.swap_engine(4, Kind::Phase).unwrap();
    bank.edit(|s| s.env.attack = 2.0);
    assert!(bank.slot(4).changed());
    bank.revert(4).unwrap();
    assert_eq!(bank.sound(), &saved);
    assert!(!bank.slot(4).changed());
    bank.load(4, dressed(), None).unwrap();
    bank.edit(|s| s.params[1] = 0.5);
    bank.revert(4).unwrap();
    assert_eq!(bank.sound(), &dressed());
}

#[test]
fn save_and_load_round_trip_exactly() {
    let dir = TempDir::new("roundtrip");
    let presets = Presets::open(dir.path()).unwrap();
    let s = dressed();
    assert_eq!(parse(&to_text(&s)).unwrap(), s);
    let path = presets.save_new(&s).unwrap();
    let back = presets.load(&path).unwrap();
    assert_eq!(back, s);
    assert_eq!(fs::read_to_string(&path).unwrap(), to_text(&s));
    let ev = [Event::on(0, 60, 1.0), Event::off(5000, 60)];
    assert!(
        render(back.engine, back.params, back.env, &ev, 8000, SR) == render(s.engine, s.params, s.env, &ev, 8000, SR)
    );
    let (ok, bad) = presets.list().unwrap();
    assert_eq!((ok.len(), bad.len()), (1, 0));
    assert_eq!(ok[0].1, s);
}

#[test]
fn whatever_a_slot_holds_saves_to_a_file_that_loads_back() {
    let dir = TempDir::new("clamp");
    let presets = Presets::open(dir.path()).unwrap();
    let mut bank = Bank::synth();
    bank.edit(|s| {
        s.params = [1.5, -0.2, f32::NAN, f32::INFINITY];
        s.env.attack = 100.0;
        s.env.sustain = 2.0;
        s.env.release = -1.0;
        s.effect.params[0] = 7.0;
        s.modulator.params[3] = -3.0;
        s.play.volume = 3.0;
        s.play.portamento = -1.0;
        s.play.bend_range = f32::NAN;
        s.name = "\n".into();
    });
    let path = bank.save(0, &presets, Some("wild"), NOON).unwrap();
    let back = presets.load(&path).unwrap();
    assert_eq!(&back, bank.sound());
    assert!(!bank.slot(0).changed());
    assert_eq!(back.params, [1.0, 0.0, 0.0, 0.0]);
    assert_eq!((back.env.attack, back.env.sustain, back.env.release), (reel_core::MAX_TIME, 1.0, 0.0));
    let mut odd = bank.sound().clone();
    odd.name = " ".into();
    odd.params[0] = 9.0;
    let p = presets.save_new(&odd).unwrap();
    assert_eq!(presets.load(&p).unwrap().name, "untitled");
}

#[test]
fn unknown_lines_are_kept_when_the_file_is_written_again() {
    let dir = TempDir::new("unknown");
    let presets = Presets::open(dir.path()).unwrap();
    let text = to_text(&dressed()).replace("end\n", "colour teal\nmacro 1 0.5 tremolo\nend\n");
    let path = dir.path().join("future.sound");
    fs::write(&path, &text).unwrap();
    let mut bank = Bank::synth();
    bank.load(0, presets.load(&path).unwrap(), Some(path.clone())).unwrap();
    bank.edit(|s| s.params[0] = 0.75);
    let name = bank.sound().name.clone();
    let again = bank.save(0, &presets, Some(&name), NOON).unwrap();
    assert_eq!(again, path, "saving under the slot's own name replaces its file");
    let written = fs::read_to_string(&path).unwrap();
    assert!(written.contains("colour teal\nmacro 1 0.5 tremolo\nend\n"), "{written}");
    assert!(written.contains("params 0.75 "));
    assert_eq!(files(dir.path()), ["future.sound"]);
}

#[test]
fn files_this_version_cannot_read_are_reported_and_left_alone() {
    let dir = TempDir::new("newer");
    let presets = Presets::open(dir.path()).unwrap();
    let good = to_text(&dressed());
    let cases = [
        ("newer.sound", good.replace("version 1", "version 2")),
        ("engine.sound", good.replace("engine fm", "engine granular")),
        ("effect.sound", good.replace("effect reverb", "effect shimmer")),
        ("range.sound", good.replace("params 0.1 ", "params 1.5 ")),
        ("twice.sound", good.replace("end\n", "name again\nend\n")),
        ("missing.sound", good.replace("envelope", "#envelope")),
        ("cut.sound", good.replace("end\n", "")),
        ("other.sound", "hello\n".into()),
        ("after.sound", format!("{good}lost line\n")),
    ];
    for (f, t) in &cases {
        fs::write(dir.path().join(f), t).unwrap();
    }
    let (ok, bad) = presets.list().unwrap();
    assert!(ok.is_empty());
    assert_eq!(bad.len(), cases.len());
    for (f, t) in &cases {
        let path = dir.path().join(f);
        match presets.load(&path) {
            Err(PresetError::Unreadable { reason, .. }) => assert!(!reason.is_empty()),
            other => panic!("{f}: {other:?}"),
        }
        assert_eq!(&fs::read_to_string(&path).unwrap(), t, "{f} was changed");
    }
    let newer = presets.load(&dir.path().join("newer.sound")).unwrap_err().to_string();
    assert!(newer.contains("newer version"), "{newer}");
    let mut names = files(dir.path());
    names.sort();
    assert_eq!(names.len(), cases.len(), "a file was moved or added: {names:?}");
    assert!(parse(&format!("{good}\n  \n")).is_ok(), "blank lines after `end` are harmless");
}

#[test]
fn a_file_cut_anywhere_never_panics() {
    let text = to_text(&dressed());
    for n in 0..text.len() {
        if text.is_char_boundary(n) {
            let _ = parse(&text[..n]);
        }
    }
    assert!(parse(&text[..text.len() - 4]).is_err());
}

#[test]
fn a_save_without_a_name_is_named_from_the_date_and_time() {
    let dir = TempDir::new("stamp");
    let presets = Presets::open(dir.path()).unwrap();
    let mut bank = Bank::synth();
    let p1 = bank.save(0, &presets, None, NOON).unwrap();
    assert_eq!(bank.slot(0).sound.name, "2026-12-12 12:00:05");
    assert_eq!(presets.load(&p1).unwrap().name, "2026-12-12 12:00:05");
    bank.edit(|s| s.params[0] = 0.9);
    let p2 = bank.save(0, &presets, None, NOON).unwrap();
    assert_ne!(p1, p2, "two saves in the same second share a file");
    assert_eq!(presets.load(&p1).unwrap().params[0], Bank::synth().sound().params[0]);
    assert_eq!(presets.load(&p2).unwrap().params[0], 0.9);
    assert_eq!(files(dir.path()).len(), 2);
}

#[test]
fn file_names_stay_in_the_folder_and_never_collide() {
    let dir = TempDir::new("names");
    let presets = Presets::open(dir.path()).unwrap();
    let mut bank = Bank::synth();
    for name in ["Lead", "lead", "LEAD", "../up", "a/b:c", "...", "  spaced  out  "] {
        bank.save(1, &presets, Some(name), NOON).unwrap();
    }
    let f = files(dir.path());
    assert_eq!(
        f,
        ["LEAD-3.sound", "Lead.sound", "a-b-c.sound", "lead-2.sound", "sound.sound", "spaced-out.sound", "up.sound"]
            .map(String::from)
    );
    let (ok, _) = presets.list().unwrap();
    let mut names: Vec<String> = ok.into_iter().map(|(_, s)| s.name).collect();
    names.sort();
    assert_eq!(names, ["...", "../up", "LEAD", "Lead", "a/b:c", "lead", "spaced  out"]);
    assert!(matches!(bank.save(1, &presets, Some(" \n\t "), NOON), Err(PresetError::BadName)));
    assert!(matches!(bank.rename(1, ""), Err(PresetError::BadName)));
    let before = bank.clone();
    assert!(matches!(bank.rename(8, "x"), Err(PresetError::NoSuchSlot(8))));
    assert!(matches!(bank.swap_engine(9, Kind::Phase), Err(PresetError::NoSuchSlot(9))));
    assert!(
        bank.load(8, Bank::drum().sound().clone(), None).is_err()
            && bank.revert(8).is_err()
            && bank.randomise(8, 1).is_err()
    );
    assert!(matches!(bank.save(8, &presets, None, NOON), Err(PresetError::NoSuchSlot(8))));
    assert_eq!(bank, before, "a bad slot number changed a slot");
    bank.rename(1, &"x".repeat(100)).unwrap();
    assert_eq!(bank.slot(1).sound.name.chars().count(), reel_core::NAME_LIMIT);
}

#[cfg(unix)]
#[test]
fn a_failed_save_leaves_the_slot_as_it_was() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("readonly");
    let presets = Presets::open(dir.path()).unwrap();
    let mut bank = Bank::synth();
    bank.edit(|s| s.params[0] = 0.66);
    let before = bank.slot(0).clone();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).unwrap();
    let r = bank.save(0, &presets, Some("blocked"), NOON);
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(r, Err(PresetError::Io { .. })), "{r:?}");
    assert_eq!(bank.slot(0), &before);
    assert!(files(dir.path()).is_empty());
}

#[test]
fn randomise_stays_in_range_and_keeps_envelope_and_play() {
    let mut bank = Bank::synth();
    bank.load(0, dressed(), None).unwrap();
    let base = bank.slot(0).sound.clone();
    bank.randomise(0, 1).unwrap();
    let a = bank.slot(0).sound.clone();
    bank.revert(0).unwrap();
    bank.randomise(0, 1).unwrap();
    assert_eq!(bank.slot(0).sound, a, "the same seed gives the same sound");
    bank.revert(0).unwrap();
    bank.randomise(0, 2).unwrap();
    assert_ne!(bank.slot(0).sound, a);
    for s in [&a, &bank.slot(0).sound] {
        let all = s.params.iter().chain(&s.effect.params).chain(&s.modulator.params);
        assert!(all.clone().all(|v| (0.0..=1.0).contains(v)));
        assert_eq!(
            (s.engine, s.env, s.play, s.effect.kind, s.effect.on, s.modulator.kind),
            (base.engine, base.env, base.play, base.effect.kind, base.effect.on, base.modulator.kind)
        );
        assert_ne!(s.params, base.params);
    }
    let mut spread = [0usize; 4];
    for seed in 0..400 {
        let s = base.randomised(seed);
        spread[(s.params[0] * 4.0).min(3.0) as usize] += 1;
    }
    assert!(spread.iter().all(|&n| n > 60), "{spread:?}");
}

#[test]
fn dates_come_out_right() {
    let cases = [
        (0, "1970-01-01 00:00:00"),
        (951_782_400, "2000-02-29 00:00:00"),
        (1_798_986_845, "2027-01-03 14:34:05"),
        (4_107_542_400, "2100-03-01 00:00:00"),
        (-1, "1969-12-31 23:59:59"),
    ];
    for (secs, want) in cases {
        assert_eq!(Stamp::from_unix(secs).name(), want, "{secs}");
    }
    let now = Stamp::now_utc();
    assert!(now.year >= 2026 && (1..=12).contains(&now.month) && (1..=31).contains(&now.day));
}
