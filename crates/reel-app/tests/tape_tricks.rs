//! Keys 6 to 8 and the beat markers: the chop, the two memories, the grid and jumping on it.

mod bench;
mod common;
use bench::*;
use common::*;
use reel_app::panel::{Action, Control, Light, Mode, Model, View, menu_entries, mixdown, tape};
use reel_core::Command;
use reel_core::mixer::Mix;
use reel_tape::{RATE, TapeCmd};

const CHOP: Control = Control::Sound(5);
const M1: Control = Control::Sound(6);
const M2: Control = Control::Sound(7);

fn seek(b: &mut Bench, pos: f64) {
    reel_app::host::Host::tape(&b.host).unwrap().seek(pos);
    b.pull(0.05);
}

fn hold(b: &mut Bench, c: Control) {
    b.m.act(Action::Press(c));
}

fn let_go(b: &mut Bench, c: Control) {
    b.m.act(Action::Release(c));
}

fn turn(m: &mut Model, encoder: usize, steps: i32) {
    m.act(Action::Turn { encoder, steps });
}

/// The mix, speed and record level the output was last told.
fn told(b: &Bench) -> (Mix, f64, f32) {
    let f = b.host.0.borrow();
    let last = |want: &dyn Fn(&Command) -> bool| f.sent.iter().rev().find(|c| want(c)).cloned();
    let Some(Command::Mix(mix)) = last(&|c| matches!(c, Command::Mix(_))) else { panic!("no mix") };
    let Some(Command::Tape(TapeCmd::Speed(s))) = last(&|c| matches!(c, Command::Tape(TapeCmd::Speed(_)))) else {
        panic!("no speed")
    };
    let Some(Command::Tape(TapeCmd::Level(l))) = last(&|c| matches!(c, Command::Tape(TapeCmd::Level(_)))) else {
        panic!("no level")
    };
    (mix, s, l)
}

fn settings(b: &Bench) -> (Mix, f64, f32) {
    (b.m.mixer.mix, b.m.tape.speed, b.m.tape.level)
}

#[test]
fn the_chop_repeats_while_held_and_a_tap_keeps_it() {
    let mut b = tape_bench("tt-chop");
    b.record(0, 2.0);
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Play);
    b.pull(0.3);
    hold(&mut b, CHOP);
    assert!(b.m.status.contains("1/16"), "{}", b.m.status);
    b.pull(0.5);
    assert!(b.m.tape.live.chop && View::of(&b.m).readout.contains("chop 1/16"), "{}", View::of(&b.m).readout);
    assert_eq!(View::of(&b.m).light(CHOP), Light::Lit);
    let_go(&mut b, CHOP);
    b.pull(0.05);
    assert!(!b.m.tape.live.chop, "{}", b.m.status);
    b.press(CHOP);
    b.pull(0.3);
    assert!(b.m.tape.live.chop && View::of(&b.m).light(CHOP) == Light::Armed, "a tap keeps it");
    b.press(CHOP);
    b.pull(0.05);
    assert!(!b.m.tape.live.chop);
    hold(&mut b, CHOP);
    b.pull(0.5);
    b.m.release_all();
    b.pull(0.05);
    assert!(!b.m.tape.live.chop, "the window lost the keys");
}

/// At 120 BPM a sixteenth is 5512.5 frames at 44.1 kHz: two repeats apart are equal to the frame.
#[test]
fn the_panels_chop_keeps_the_tempo_set_and_its_length_steps() {
    let mut b = tape_bench("tt-chop-time");
    b.record(0, 3.0);
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Play);
    b.pull(0.3);
    hold(&mut b, CHOP);
    b.pull(0.3);
    let heard = b.pull(1.0);
    let apart = |heard: &[[f32; 2]], n: usize| {
        (0..8000).map(|k| (heard[k][0] - heard[k + n][0]).abs()).filter(|d| *d < 1e-6).count()
    };
    assert!(peak(&heard) > 0.01);
    assert!(apart(&heard, 11_025) > 7500, "two repeats on: {}", apart(&heard, 11_025));
    assert!(apart(&heard, 11_000) < 1000);
    let_go(&mut b, CHOP);
    for word in ["1/32", "1/4", "1/8", "1/16"] {
        b.shifted(CHOP);
        assert!(b.m.status.contains(word), "{}", b.m.status);
    }
    b.pull(0.05);
    assert!(!b.m.tape.live.chop, "choosing a length does not start it");
}

#[test]
fn a_memory_stores_turns_and_gives_the_settings_back_exactly() {
    let mut b = tape_bench("tt-memory");
    turn(&mut b.m, 2, 5);
    let was = settings(&b);
    hold(&mut b, M1);
    assert!(b.m.status.contains("empty"), "{}", b.m.status);
    b.pull(0.5);
    turn(&mut b.m, 2, -48);
    turn(&mut b.m, 3, -20);
    b.press(Control::Mode(Mode::Mixer));
    turn(&mut b.m, 0, -50);
    b.press(Control::T(1));
    turn(&mut b.m, 0, 10);
    b.press(Control::T(2));
    turn(&mut b.m, 1, 7);
    b.press(Control::T(3));
    turn(&mut b.m, 2, 25);
    assert_eq!(settings(&b), was, "nothing turned while it is held reaches the settings");
    let held = told(&b);
    assert_eq!(held.0.tracks[0].level, was.0.tracks[0].level - 50.0);
    assert!((held.1 / was.1 - 0.5).abs() < 1e-9 && (held.2 - 0.6).abs() < 1e-6, "{held:?}");
    assert_eq!(View::of(&b.m).encoders[2].value, "50 %", "the screen shows what is heard");
    let_go(&mut b, M1);
    assert_eq!(told(&b), was);
    assert_eq!(settings(&b), was);
    hold(&mut b, M1);
    assert_eq!(told(&b), held, "held again, it is all back");
    b.pull(0.5);
    let_go(&mut b, M1);
    assert_eq!(told(&b), was);
}

/// Whatever else changes while a memory is held, letting go leaves the settings as set.
#[test]
fn a_memory_lets_go_whatever_changed_while_it_was_held() {
    type Change = (&'static str, fn(&mut Bench));
    let changes: [Change; 8] = [
        ("mode", |b| b.press(Control::Mode(Mode::Synth))),
        ("sound", |b| {
            b.press(Control::Mode(Mode::Drum));
            b.press(Control::Sound(3));
        }),
        ("page", |b| {
            b.press(Control::Mode(Mode::Mixer));
            b.press(Control::T(3));
        }),
        ("tape", |b| {
            b.press(Control::Play);
            b.pull(0.1);
            b.press(Control::Stop);
        }),
        ("list", |b| b.press(Control::Menu)),
        ("output", |b| reel_app::panel::settings_page::apply_output(&mut b.m)),
        ("save", |b| b.m.save_now()),
        ("other memory", |b| b.press(M2)),
    ];
    for (what, change) in changes {
        let mut b = tape_bench("tt-changes");
        hold(&mut b, M1);
        b.pull(0.5);
        turn(&mut b.m, 2, -24);
        turn(&mut b.m, 3, -10);
        let was = settings(&b);
        let held = told(&b);
        change(&mut b);
        b.pull(0.1);
        if what != "other memory" {
            assert_eq!(told(&b), held, "{what}: still held");
        }
        b.m.act(Action::Release(M1));
        if what == "other memory" {
            b.press(Control::Mode(Mode::Tape));
            b.press(M2);
        }
        assert_eq!(told(&b), was, "{what}");
        assert_eq!(settings(&b), was, "{what}");
    }
}

#[test]
fn a_lost_key_up_ends_a_held_memory_and_closing_the_app_keeps_the_settings() {
    let mut b = tape_bench("tt-lost");
    let was = settings(&b);
    hold(&mut b, M1);
    b.pull(0.5);
    turn(&mut b.m, 2, 30);
    b.m.release_all();
    assert_eq!(told(&b), was);
    hold(&mut b, M1);
    b.pull(0.4);
    assert_ne!(told(&b), was);
    mixdown::quit(&mut b.m);
    let host = reel_app::host::FakeHost::with(lists());
    let again = open(&b.tmp, &host).model;
    assert_eq!((again.mixer.mix, again.tape.speed), (was.0, 1.0));
    assert_eq!(again.memories.kept[0].values, b.m.memories.kept[0].values, "what it holds is kept");
    assert!(!again.memories.kept[0].held());
}

#[test]
fn both_memories_meet_halfway_and_neither_is_turned() {
    let mut b = tape_bench("tt-both");
    b.press(Control::Mode(Mode::Mixer));
    let base = b.m.mixer.mix.tracks[0].level;
    hold(&mut b, M1);
    b.pull(0.4);
    turn(&mut b.m, 0, -60);
    turn(&mut b.m, 1, -20);
    let_go(&mut b, M1);
    b.press(Control::Mode(Mode::Tape));
    hold(&mut b, M1);
    b.pull(0.4);
    turn(&mut b.m, 2, -48);
    let_go(&mut b, M1);
    hold(&mut b, M2);
    b.pull(0.4);
    turn(&mut b.m, 2, 48);
    b.press(Control::Mode(Mode::Mixer));
    turn(&mut b.m, 0, -20);
    hold(&mut b, M1);
    let (mix, speed, _) = told(&b);
    assert_eq!(mix.tracks[0].level, base - 40.0, "halfway between 60 and 20 down");
    assert_eq!(mix.tracks[1].level, base - 10.0, "held in one alone: halfway to the setting");
    assert!((speed - 1.0).abs() < 1e-9, "an octave down and one up meet at the speed set: {speed}");
    let kept = b.m.memories.kept.clone().map(|k| k.values);
    turn(&mut b.m, 0, 5);
    assert_eq!(b.m.memories.kept.clone().map(|k| k.values), kept);
    assert!(b.m.status.contains("let go of one"), "{}", b.m.status);
    b.pull(0.4);
    let_go(&mut b, M1);
    assert_eq!(told(&b).0.tracks[0].level, base - 20.0);
}

#[test]
fn the_volume_and_a_midi_controller_still_reach_the_settings_under_a_held_memory() {
    let mut b = tape_bench("tt-under");
    b.m.settings.set("midi.input", Some("fake-midi-1"));
    reel_app::panel::settings_page::apply_midi(&mut b.m);
    b.press(Control::Mode(Mode::Mixer));
    hold(&mut b, M1);
    b.pull(0.4);
    b.press(Control::T(2));
    turn(&mut b.m, 1, 8);
    let fx = b.m.mixer.mix.fx;
    let held = told(&b).0.fx.params[1];
    turn(&mut b.m, reel_app::panel::VOLUME, -7);
    b.host.midi_in(reel_audio::MidiEvent::ControlChange { channel: 0, controller: 70, value: 127 });
    b.pull(0.05);
    let mix = told(&b).0;
    assert_eq!((mix.volume, mix.fx.params[1]), (b.m.mixer.mix.volume, held));
    assert_eq!(mix.fx.params[0], b.m.mixer.mix.fx.params[0]);
    let_go(&mut b, M1);
    assert_eq!(b.m.mixer.mix.fx.params[1], fx.params[1], "the controller did not write the memory's values back");
    assert_ne!(b.m.mixer.mix.fx.params[0], fx.params[0]);
    assert_eq!(told(&b).0, b.m.mixer.mix);
}

#[test]
fn what_a_memory_holds_is_shown_and_can_be_cleared() {
    let mut b = tape_bench("tt-shown");
    assert_eq!(View::of(&b.m).light(M1), Light::Dim, "empty");
    b.press(M1);
    assert_eq!(View::of(&b.m).light(M1), Light::Armed);
    turn(&mut b.m, 2, -48);
    let banner = View::of(&b.m).banner.unwrap();
    assert!(banner.slim && banner.title == "MEMORY 1: speed 50%", "{banner:?}");
    b.press(M1);
    assert!(View::of(&b.m).banner.is_none_or(|x| !x.title.contains("MEMORY 1: ")));
    let row = |b: &Bench| menu_entries(&b.m).into_iter().find(|(_, r)| r.label.starts_with("Memory 1")).unwrap().1;
    assert_eq!(row(&b).label, "Memory 1: speed 50%");
    assert_eq!(View::of(&b.m).light(M1), Light::Off);
    b.shifted(M1);
    assert!(b.m.status.contains("cleared"), "{}", b.m.status);
    assert_eq!(row(&b).label, "Memory 1: empty");
}

#[test]
fn shift_and_stop_step_the_grid_without_stopping_the_tape() {
    let mut b = tape_bench("tt-grid");
    b.record(0, 0.5);
    b.press(Control::Play);
    b.pull(0.1);
    let far = |b: &Bench| {
        let k = tape::picture(&b.m).marks;
        (k[1].0 - k[0].0) as f64 * 20.0
    };
    for (word, secs) in [("1/2", 1.0), ("1/4", 0.5), ("1/8", 0.5), ("1 bar", 2.0)] {
        b.shifted(Control::Stop);
        assert!(b.m.status.contains(word), "{}", b.m.status);
        if word != "1/8" {
            assert!((far(&b) - secs).abs() < 1e-3, "{word}: {}", far(&b));
        }
    }
    b.pull(0.05);
    assert_eq!(b.m.tape.live.state, reel_tape::live::PLAYING);
}

#[test]
fn shift_and_the_arrows_go_from_marker_to_marker() {
    let mut b = tape_bench("tt-jump");
    let bar = 2.0 * RATE as f64;
    seek(&mut b, 2.5 * bar);
    b.press(Control::Stop);
    b.shifted(Control::OctaveUp);
    b.pull(0.05);
    assert_eq!(b.head(), 3.0 * bar, "{}", b.m.status);
    assert!(b.m.status.contains("bar 4"), "{}", b.m.status);
    for want in [2.0, 1.0, 0.0, 0.0] {
        b.shifted(Control::OctaveDown);
        b.pull(0.05);
        assert_eq!(b.head(), want * bar);
    }
    b.shifted(Control::Stop);
    b.shifted(Control::Stop);
    b.shifted(Control::OctaveUp);
    b.pull(0.05);
    assert_eq!(b.head(), bar / 4.0);
    assert!(b.m.status.contains("bar 1, beat 2"), "{}", b.m.status);
    let cap = b.m.tape.tape.capacity as f64;
    seek(&mut b, cap - 10.0);
    b.shifted(Control::OctaveUp);
    b.pull(0.05);
    assert_eq!(b.head(), cap);
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Play);
    b.pull(1.1);
    b.shifted(Control::OctaveDown);
    b.pull(0.02);
    assert!(b.head() < 0.6 * RATE as f64, "just past a marker, back goes to the one before: {}", b.head());
}

#[test]
fn markers_wait_for_a_recording_and_the_loop_still_moves_by_its_length() {
    let mut b = tape_bench("tt-wait");
    b.record(0, 1.0);
    b.press(Control::Rec);
    b.pull(0.02);
    b.press(Control::Play);
    b.pull(0.2);
    let before = b.head();
    b.shifted(Control::OctaveUp);
    b.pull(0.05);
    assert!(b.head() - before < 0.1 * RATE as f64 && b.m.status.contains("waits"), "{}", b.m.status);
    b.press(Control::Stop);
    b.settle();
    b.press(Control::ToStart);
    b.pull(0.05);
    b.shifted(Control::Sound(2));
    b.pull(0.05);
    let a = (b.m.tape.live.loop_in.unwrap(), b.m.tape.live.loop_out.unwrap());
    b.shifted(Control::OctaveUp);
    b.pull(0.05);
    assert_eq!(b.m.tape.live.loop_in.unwrap(), a.1, "{}", b.m.status);
    b.press(Control::Sound(2));
    b.m.tempo.sync = reel_app::panel::Sync::Midi;
    b.shifted(Control::OctaveUp);
    assert!(b.m.status.contains("MIDI clock"), "{}", b.m.status);
}

/// At tempos whose beats are no whole number of frames the hundredth marker is still within a
/// frame of where the tempo puts it, on a device at either rate.
#[test]
fn markers_do_not_drift_at_any_tempo() {
    for rate in [44_100, 48_000] {
        for bpm in [97.3, 133.0, 171.7] {
            let mut b = tape_bench("tt-drift");
            b.host.0.borrow_mut().rate = rate;
            b.m.tempo.bpm = bpm;
            b.shifted(Control::Stop);
            b.shifted(Control::Stop);
            let beat = 60.0 * RATE as f64 / bpm;
            for k in 1..=100 {
                b.shifted(Control::OctaveUp);
                b.pull(0.01);
                assert!((b.head() - k as f64 * beat).abs() < 1.0, "{bpm} BPM, marker {k}: {}", b.head());
            }
            b.shifted(Control::OctaveDown);
            b.pull(0.01);
            assert!((b.head() - 99.0 * beat).abs() < 1.0, "{bpm} BPM: {}", b.head());
            let p = tape::picture(&b.m);
            let apart = p.marks.windows(2).map(|w| (w[1].0 - w[0].0) as f64 * 20.0);
            assert!(p.marks.len() > 8 && apart.into_iter().all(|s| (s / (60.0 / bpm)).round() >= 1.0));
        }
    }
}
