//! The tempo screen's sync modes: what each ties together, that the output is never split by
//! accident or after a restart, and the nudge.

mod bench;
mod common;
use bench::*;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Cmd, Control, Light, Mode, Skin, Sync, VOLUME, View, menu_entries, run_cmd};
use reel_core::click_sync::PULSE_LEVEL;
use std::sync::atomic::Ordering;

fn turn(b: &mut Bench, encoder: usize, steps: i32) {
    b.m.act(Action::Turn { encoder, steps });
}

fn shift_turn(b: &mut Bench, encoder: usize, steps: i32) {
    b.m.act(Action::Press(Control::Shift));
    turn(b, encoder, steps);
    b.m.act(Action::Release(Control::Shift));
}

fn pulses(out: &[[f32; 2]]) -> usize {
    (0..out.len()).filter(|i| out[*i][0] == PULSE_LEVEL && (*i == 0 || out[i - 1][0] != PULSE_LEVEL)).count()
}

fn bpm(b: &Bench) -> f64 {
    b.m.seq.shared.as_ref().unwrap().bpm()
}

/// What the tape runs at now, whoever sets it.
fn tape_speed(b: &Bench) -> f64 {
    reel_app::host::Host::tape(&b.host).unwrap().status.speed()
}

/// The tempo screen with click sync on, the tape stopped at its start.
fn splitting(tag: &str) -> Bench {
    let mut b = tape_bench(tag);
    b.press(Control::Tempo);
    turn(&mut b, 1, 3);
    b.press(Control::Encoder(1));
    assert!(b.m.tempo.click(), "{}", b.m.status);
    b
}

fn rolling(b: &mut Bench) -> usize {
    b.press(Control::Play);
    let n = pulses(&b.pull(1.0));
    b.press(Control::Stop);
    b.pull(0.2);
    n
}

#[test]
fn the_green_encoder_goes_through_the_modes_and_each_does_what_it_says() {
    let mut b = tape_bench("ts-modes");
    b.press(Control::Tempo);
    turn(&mut b, 2, 20);
    let speed = b.m.tape.speed;
    assert!(speed > 1.05, "the violet encoder is the tape's speed here too: {speed}");
    b.pull(0.1);
    assert_eq!(bpm(&b), 120.0, "free: the tempo stays");
    turn(&mut b, 1, 1);
    b.pull(0.1);
    assert_eq!(b.m.tempo.sync, Sync::Beat);
    assert!((bpm(&b) - 120.0 * speed).abs() < 1e-6, "beat match: the tempo is tied to the speed");
    turn(&mut b, 1, 1);
    assert_eq!(b.m.tempo.sync, Sync::Midi);
    assert!(b.m.status.contains("Settings"), "with no keyboard chosen it says where: {}", b.m.status);
    turn(&mut b, 1, -5);
    assert_eq!(b.m.tempo.sync, Sync::Free);
}

#[test]
fn spinning_never_splits_the_output_and_only_a_tap_on_the_offer_does() {
    let mut b = tape_bench("ts-spin");
    b.press(Control::Tempo);
    for steps in [3, 200, 1, 1, 50] {
        turn(&mut b, 1, steps);
        assert!(b.m.tempo.offer && !b.m.tempo.click());
    }
    assert!(b.m.status.contains("LOUD") && b.m.status.contains("Tap"), "{}", b.m.status);
    assert!(View::of(&b.m).coach.contains("Headphones off?"));
    assert_eq!(rolling(&mut b), 0);
    b.press(Control::Back);
    b.press(Control::Tempo);
    assert!(!b.m.tempo.offer, "leaving the screen lets the offer go");
    b.press(Control::Encoder(1));
    assert!(!b.m.tempo.click(), "a tap without the offer only explains: {}", b.m.status);
    turn(&mut b, 1, 3);
    turn(&mut b, 1, -1);
    b.press(Control::Encoder(1));
    assert!(!b.m.tempo.click(), "turned back, the offer is gone");
    turn(&mut b, 1, 1);
    b.press(Control::Encoder(1));
    assert!(b.m.tempo.click());
    assert_eq!(rolling(&mut b), 4, "two to the beat at 120 BPM");
}

#[test]
fn click_sync_is_left_by_a_tap_a_turn_back_or_the_menu_and_the_sound_is_whole_again() {
    for way in 0..3 {
        let mut b = splitting(&format!("ts-leave-{way}"));
        turn(&mut b, 1, 40);
        assert!(b.m.tempo.click(), "turning on does not leave it: {}", b.m.status);
        match way {
            0 => b.press(Control::Encoder(1)),
            1 => turn(&mut b, 1, -1),
            _ => {
                b.press(Control::Back);
                assert!(menu_entries(&b.m).iter().any(|(c, r)| *c == Cmd::ClickOff && r.label.contains("both sides")));
                run_cmd(&mut b.m, Cmd::ClickOff);
            }
        }
        assert_eq!(b.m.tempo.sync, Sync::Beat, "{}", b.m.status);
        assert!(b.m.status.contains("both sides"), "{}", b.m.status);
        assert!(menu_entries(&b.m).iter().all(|(c, _)| *c != Cmd::ClickOff));
        assert_eq!(rolling(&mut b), 0);
    }
}

#[test]
fn while_the_output_is_split_every_screen_says_so() {
    let mut b = splitting("ts-sign");
    for c in
        [Control::Mode(Mode::Synth), Control::Mode(Mode::Drum), Control::Mode(Mode::Mixer), Control::Mode(Mode::Tape)]
    {
        b.press(c);
        let v = View::of(&b.m);
        assert!(v.readout.starts_with("CLICK SYNC"), "{}", v.readout);
        assert_eq!(v.light(Control::Tempo), Light::Armed);
        if b.m.skin() == Skin::Studio {
            assert!(v.split);
            continue;
        }
        let banner = v.banner.expect("large words on the hardware's display");
        assert!(banner.title.contains("CLICK SYNC") && banner.sub.contains("to end it"), "{banner:?}");
    }
    run_cmd(&mut b.m, Cmd::ClickOff);
    let v = View::of(&b.m);
    assert!(!v.readout.contains("CLICK SYNC") && v.banner.is_none_or(|x| !x.title.contains("CLICK")));
}

#[test]
fn shift_and_green_switch_the_pulse_to_sixteenths_and_only_in_click_sync() {
    let mut b = tape_bench("ts-double");
    b.press(Control::Tempo);
    shift_turn(&mut b, 1, 1);
    assert!(!b.m.tempo.sixteenths && b.m.status.contains("click sync is off"), "{}", b.m.status);
    assert_eq!(b.m.tempo.sync, Sync::Free);
    turn(&mut b, 1, 3);
    b.press(Control::Encoder(1));
    assert_eq!(rolling(&mut b), 4);
    shift_turn(&mut b, 1, 1);
    assert!(b.m.status.contains("1/16") && View::of(&b.m).encoders[1].value.contains("1/16"));
    assert_eq!(rolling(&mut b), 8, "four to the beat at 120 BPM");
    shift_turn(&mut b, 1, -1);
    assert_eq!(rolling(&mut b), 4);
}

#[test]
fn neither_the_volume_nor_a_mode_change_weakens_the_pulse() {
    let mut b = splitting("ts-volume");
    turn(&mut b, VOLUME, -300);
    b.press(Control::Mode(Mode::Synth));
    assert_eq!(rolling(&mut b), 4, "still at full level with the volume at nothing");
}

fn saved(b: &mut Bench) -> String {
    b.m.save_now();
    std::fs::read_to_string(b.tmp.dirs().settings_file()).unwrap()
}

#[test]
fn a_restart_never_opens_with_the_output_split() {
    let mut b = splitting("ts-restart");
    shift_turn(&mut b, 1, 1);
    let s = saved(&mut b);
    assert!(s.contains("tempo.sync = tape") && s.contains("tempo.clock = internal"), "{s}");
    let host = FakeHost::with(lists());
    let mut m = open(&b.tmp, &host).model;
    assert_eq!(m.tempo.sync, Sync::Beat, "the tempo goes on as it was");
    assert!(m.tempo.sixteenths, "the pulse chosen is kept for the next time");
    let notes = format!("{} {:?}", m.status, View::of(&m).banner);
    assert!(notes.contains("Click sync is off after a restart"), "{notes}");
    press(&mut m, Control::Play);
    let out = host.render(48_000);
    assert_eq!(pulses(out.as_chunks::<2>().0), 0);
    m.save_now();
    let m = open(&b.tmp, &FakeHost::with(lists())).model;
    assert!(!m.status.contains("Click sync"), "said once: {}", m.status);
}

/// Before there were modes, the tape could be tied with a MIDI clock chosen: until the first
/// clock the tempo then followed the tape.
#[test]
fn a_saved_tie_to_the_tape_holds_until_the_midi_clock_arrives() {
    let tmp = TempDir::new("ts-tied");
    let file = tmp.dirs().settings_file();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text = "reelsynth settings\nversion 1\nmidi.input = fake-midi-1\ntempo.bpm = 100.0\ntempo.clock = midi\ntempo.sync = tape\n";
    std::fs::write(&file, text).unwrap();
    let host = FakeHost::with(lists());
    host.0.borrow_mut().rate = SR as u32;
    let m = open(&tmp, &host).model;
    let mut b = Bench { m, host, tmp, now: 0.0 };
    b.press(Control::Tempo);
    turn(&mut b, 2, 20);
    let speed = b.m.tape.speed;
    b.pull(0.1);
    assert!(speed > 1.05 && (bpm(&b) - 100.0 * speed).abs() < 1e-6, "{} at {speed}", bpm(&b));
    clocks(&mut b, 80.0, 2.0);
    assert!((bpm(&b) - 80.0).abs() < 3.0, "then the clock's: {}", bpm(&b));
    assert_eq!(tape_speed(&b), speed);
}

#[test]
fn another_output_is_never_split() {
    let mut b = splitting("ts-output");
    reel_app::panel::settings_page::apply_output(&mut b.m);
    assert!(b.m.tempo.click(), "the same output opened again stays split");
    b.pull(0.1);
    assert_eq!(rolling(&mut b), 4);
    b.m.settings.set("output.device", Some("fake:usb-out"));
    reel_app::panel::settings_page::apply_output(&mut b.m);
    assert_eq!(b.m.audio.as_ref().unwrap().id, "fake:usb-out");
    assert_eq!(b.m.tempo.sync, Sync::Beat);
    let banner = View::of(&b.m).banner.expect("large words");
    assert!(banner.title.contains("CLICK SYNC OFF"), "{banner:?}");
    b.pull(0.1);
    assert_eq!(rolling(&mut b), 0);
}

#[test]
fn an_output_of_one_channel_or_none_is_refused_in_words() {
    let mut b = tape_bench("ts-mono");
    b.press(Control::Tempo);
    b.m.audio.as_mut().unwrap().channels = 1;
    turn(&mut b, 1, 3);
    assert!(!b.m.tempo.offer && b.m.status.contains("one channel"), "{}", b.m.status);
    b.press(Control::Encoder(1));
    assert!(!b.m.tempo.click());
    b.m.audio = Err("unplugged".into());
    turn(&mut b, 1, 1);
    b.press(Control::Encoder(1));
    assert!(!b.m.tempo.click() && !b.m.tempo.offer);
}

#[test]
fn settings_saved_before_there_were_modes_keep_their_meaning() {
    for (sync, clock, want) in [
        ("free", "internal", Sync::Free),
        ("tape", "internal", Sync::Beat),
        ("free", "midi", Sync::Midi),
        ("tape", "midi", Sync::Midi),
    ] {
        let tmp = TempDir::new(&format!("ts-old-{sync}-{clock}"));
        let file = tmp.dirs().settings_file();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let text = format!(
            "reelsynth settings\nversion 1\ntempo.bpm = 97.0\ntempo.clock = {clock}\ntempo.metronome = 40\ntempo.sync = {sync}\n"
        );
        std::fs::write(&file, &text).unwrap();
        let mut m = open(&tmp, &FakeHost::with(lists())).model;
        assert_eq!((m.tempo.sync, m.tempo.linked, m.tempo.bpm), (want, false, 97.0), "{sync} {clock}");
        press(&mut m, Control::Tempo);
        m.act(Action::Turn { encoder: 0, steps: 1 });
        m.act(Action::Turn { encoder: 3, steps: 1 });
        m.save_now();
        let now = std::fs::read_to_string(&file).unwrap();
        for line in [format!("tempo.clock = {clock}"), format!("tempo.sync = {sync}")] {
            assert!(now.contains(&line), "{line} is kept as it was: {now}");
        }
        for new in ["tempo.link", "tempo.pulse", "tempo.split"] {
            assert!(!now.contains(new), "{new} is written only once used: {now}");
        }
    }
}

#[test]
fn the_arrows_nudge_the_beat_on_the_tempo_screen_and_only_there() {
    let mut b = tape_bench("ts-nudge");
    b.press(Control::Tempo);
    b.press(Control::OctaveUp);
    assert!(b.m.status.contains("Nothing plays yet"), "{}", b.m.status);
    b.press(Control::Play);
    b.pull(0.5);
    let at = b.head();
    b.press(Control::OctaveUp);
    assert!(b.m.status.contains("21 ms ahead") && b.m.status.contains("still 120.0 BPM"), "{}", b.m.status);
    b.pull(0.5);
    let moved = b.head() - at - (0.5 * SR).floor();
    assert!((moved - 0.5 * SR / 24.0).abs() < 2.0, "the tape is one clock ahead: {moved}");
    let at = b.head();
    b.m.act(Action::Press(Control::Shift));
    b.press(Control::OctaveDown);
    b.m.act(Action::Release(Control::Shift));
    assert!(b.m.status.contains("5 ms back"), "{}", b.m.status);
    b.pull(0.5);
    let moved = b.head() - at - (0.5 * SR).floor();
    assert!((moved + 0.5 * SR / 96.0).abs() < 2.0, "a quarter of a clock back: {moved}");
    assert_eq!((b.m.tempo.bpm, b.m.tape.speed), (120.0, 1.0));
    b.press(Control::Back);
    b.press(Control::Mode(Mode::Synth));
    let octave = View::of(&b.m).octave_label;
    b.press(Control::OctaveUp);
    assert_ne!(octave, View::of(&b.m).octave_label, "elsewhere the arrows do what they did");
}

#[test]
fn a_nudge_waits_while_the_tape_records() {
    let mut b = tape_bench("ts-nudge-rec");
    b.press(Control::Rec);
    b.pull(0.02);
    b.press(Control::Play);
    b.pull(0.3);
    b.press(Control::Tempo);
    let at = b.head();
    b.press(Control::OctaveUp);
    assert!(b.m.status.contains("waits until the recording stops"), "{}", b.m.status);
    b.pull(0.5);
    assert!((b.head() - at - (0.5 * SR).floor()).abs() < 1.0);
}

fn clocks(b: &mut Bench, bpm: f64, secs: f64) -> Vec<[f32; 2]> {
    let every = 60.0 / bpm / 24.0;
    let mut out = Vec::new();
    let (mut due, mut t) = (0.0, 0.0);
    while t < secs {
        while due <= t {
            b.host.midi_in(reel_audio::MidiEvent::Clock);
            due += every;
        }
        out.extend(b.pull(0.004));
        t += 0.004;
    }
    out
}

fn with_keyboard(tag: &str) -> Bench {
    let mut b = tape_bench(tag);
    b.m.settings.set("midi.input", Some("fake-midi-1"));
    reel_app::panel::settings_page::apply_midi(&mut b.m);
    b
}

#[test]
fn midi_clock_moves_the_tapes_speed_once_linked_and_gives_it_back() {
    let mut b = with_keyboard("ts-link");
    b.press(Control::Tempo);
    turn(&mut b, 1, 2);
    assert!(b.m.status.contains("Keys 25"), "{}", b.m.status);
    b.press(Control::Play);
    clocks(&mut b, 132.0, 4.0);
    assert_eq!(tape_speed(&b), 1.0, "unlinked, the tape runs as set");
    b.press(Control::Encoder(2));
    assert!(b.m.tempo.linked && b.m.status.contains("follows"), "{}", b.m.status);
    clocks(&mut b, 132.0, 8.0);
    let speed = tape_speed(&b);
    assert!((speed - 1.1).abs() < 0.02, "132 BPM over the 120 set: {speed}");
    let shown = View::of(&b.m).encoders[2].value.clone();
    assert!(shown.starts_with("110") || shown.starts_with("109") || shown.starts_with("111"), "{shown}");
    turn(&mut b, 2, 5);
    assert!(b.m.status.contains("follows the MIDI clock"), "{}", b.m.status);
    assert_eq!(b.m.tape.speed, 1.0);
    b.press(Control::Back);
    turn(&mut b, 2, 5);
    assert!(b.m.status.contains("TEMPO, then tap"), "on the tape screen it says where: {}", b.m.status);
    b.press(Control::Tempo);
    b.press(Control::Encoder(2));
    b.pull(0.1);
    assert_eq!(tape_speed(&b), 1.0, "the speed set by hand is back");
    assert!(saved(&mut b).contains("tempo.clock = midi"));
}

#[test]
fn click_sync_can_keep_the_beat_of_a_midi_clock() {
    let mut b = with_keyboard("ts-ext");
    b.press(Control::Tempo);
    turn(&mut b, 1, 3);
    b.press(Control::Encoder(1));
    b.press(Control::Encoder(2));
    assert!(b.m.tempo.midi_clock() && b.m.status.contains("MIDI clock"), "{}", b.m.status);
    b.press(Control::Play);
    let out = clocks(&mut b, 120.0, 2.0);
    let n = pulses(&out);
    assert!((7..=9).contains(&n), "two to the beat of the clock: {n}");
    b.press(Control::Encoder(1));
    assert_eq!(b.m.tempo.sync, Sync::Midi, "leaving keeps the clock followed");
}

#[test]
fn a_tap_on_orange_turns_the_metronome_off_and_on_again() {
    let mut b = tape_bench("ts-metronome");
    b.press(Control::Tempo);
    turn(&mut b, 3, 6);
    let level = b.m.tempo.metronome;
    b.press(Control::Encoder(3));
    assert_eq!(b.m.tempo.metronome, 0.0);
    b.press(Control::Encoder(3));
    assert_eq!(b.m.tempo.metronome, level);
}

#[test]
fn sequences_shift_with_a_nudge_too() {
    let mut b = tape_bench("ts-nudge-seq");
    b.press(Control::Tempo);
    b.press(Control::Play);
    b.pull(0.49);
    let beats = |b: &Bench| b.m.seq.shared.as_ref().unwrap().beats.load(Ordering::Relaxed);
    let was = beats(&b);
    for _ in 0..3 {
        b.press(Control::OctaveUp);
    }
    b.pull(0.02);
    assert!(beats(&b) > was, "the next beat came sooner");
}

const SIZES: [[f32; 2]; 3] = [[1280.0, 800.0], [800.0, 480.0], [400.0, 800.0]];

type Go = fn(&mut reel_app::panel::Model);

/// Every state of the tempo screen in both looks at every size: each text in its place, none
/// over another, and the arrows drawn as keys that work.
#[test]
fn the_tempo_screen_reads_well_in_both_looks_at_three_sizes() {
    for &skin in Skin::ALL {
        let tag = format!("{skin:?}").to_lowercase();
        let tmp = TempDir::new(&format!("ts-screens-{tag}"));
        let host = FakeHost::with(lists());
        let mut p = open(&tmp, &host);
        p.model.settings.set("panel.skin", Some(skin.id()));
        press(&mut p.model, Control::Tempo);
        let steps: [(&str, Go); 9] = [
            ("free", |_| ()),
            ("beat", |m| m.act(Action::Turn { encoder: 1, steps: 1 })),
            ("midi", |m| m.act(Action::Turn { encoder: 1, steps: 1 })),
            ("linked", |m| press(m, Control::Encoder(2))),
            ("offer", |m| m.act(Action::Turn { encoder: 1, steps: 1 })),
            ("click", |m| press(m, Control::Encoder(1))),
            ("sixteenths", |m| {
                m.act(Action::Press(Control::Shift));
                m.act(Action::Turn { encoder: 1, steps: 1 });
                m.act(Action::Release(Control::Shift));
            }),
            ("elsewhere", |m| {
                press(m, Control::Back);
                press(m, Control::Mode(Mode::Synth));
            }),
            ("elsewhere-looping", |m| {
                m.tape.live.looping = true;
                press(m, Control::Mode(Mode::Tape));
                m.tape.live.state = reel_tape::live::PLAYING;
            }),
        ];
        for (state, go) in steps {
            go(&mut p.model);
            for size in SIZES {
                let name = format!("{tag}-{state}-{}x{}", size[0], size[1]);
                let (texts, layout) = shot(&mut p, size, vec![], png_dir("tempo-sync").as_deref(), &name);
                assert_fits(&texts, &name);
                let notice = View::of(&p.model).banner.map_or([String::new(), String::new()], |b| [b.title, b.sub]);
                let mut drawn = texts_in(&shapes_of(&mut p, size));
                if state.starts_with("elsewhere") {
                    let says = |w: &str| drawn.iter().any(|t| t.0.contains("TEMPO") && t.0.contains(w));
                    assert!(says("ends it") || says("to end it"), "{name}: the way out is on screen: {drawn:?}");
                }
                drawn.retain(|t| !notice.contains(&t.0));
                for (i, (a, ra)) in drawn.iter().enumerate() {
                    for (b, rb) in &drawn[i + 1..] {
                        let over = ra.shrink(1.0).intersect(rb.shrink(1.0));
                        assert!(over.width() <= 0.0 || over.height() <= 0.0 || a == b, "{name}: {a:?} over {b:?}");
                    }
                }
                if state.starts_with("elsewhere") {
                    assert!(drawn.iter().any(|t| t.0.contains("CLICK SYNC")), "{name}: {drawn:?}");
                    continue;
                }
                let view = View::of(&p.model);
                for c in [Control::OctaveDown, Control::OctaveUp, Control::Tempo] {
                    assert_ne!(view.light(c), Light::Dim, "{name}");
                }
                assert!(
                    drawn.iter().any(|t| t.0.starts_with(if skin == Skin::Studio { "BEAT <" } else { "NUDGE" })),
                    "{name}: {drawn:?}"
                );
                let picture = layout.display;
                let inside = |s: &str| drawn.iter().any(|t| t.0.contains(s) && picture.expand(2.0).contains_rect(t.1));
                assert!(inside("120.0") && inside("tape 1"), "{name}: {drawn:?}");
                assert!(!matches!(state, "free" | "beat" | "midi" | "linked") || inside("click off"), "{name}");
                if matches!(state, "click" | "sixteenths" | "offer") {
                    assert!(inside("LEFT") && inside("RIGHT") && inside("pulse"), "{name}: {drawn:?}");
                }
            }
        }
    }
}
