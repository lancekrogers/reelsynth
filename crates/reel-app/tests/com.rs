//! The screen behind SHIFT and the output key: its pages, the controller that sends and never
//! sounds, the devices, the filters and the monitor, over the fake devices.

mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::com::{Page, controlling, devices, shown};
use reel_app::panel::{
    Action, Cmd, Control, Item, Kind, Light, Mode, Model, Overlay, Skin, Source, View, menu_entries, run_cmd,
    settings_page as page,
};
use reel_app::ui::Panel;
use reel_audio::MidiEvent;

struct Desk {
    tmp: TempDir,
    host: FakeHost,
    p: Panel,
    now: f64,
}

impl Desk {
    fn new(tag: &str) -> Desk {
        let (tmp, host) = (TempDir::new(tag), FakeHost::with(lists()));
        let p = open(&tmp, &host);
        Desk { tmp, host, p, now: 0.0 }
    }

    /// As `new`, with the sound module chosen for MIDI out and the keyboard for MIDI in.
    fn wired(tag: &str) -> Desk {
        let mut d = Desk::new(tag);
        let m = d.m();
        for (k, v) in [
            ("midi.input", "fake-midi-1"),
            ("midi.label", "Keys 25"),
            ("midi.output", "fake-midi-out-1"),
            ("midi.output_label", "Sound module"),
        ] {
            m.settings.set(k, Some(v));
        }
        page::apply_midi(m);
        page::apply_midi_out(m);
        d.run(512);
        d
    }

    fn m(&mut self) -> &mut Model {
        &mut self.p.model
    }

    fn run(&mut self, frames: usize) -> f32 {
        let out = self.host.render(frames);
        self.host.settle();
        self.now += frames as f64 / 48_000.0;
        let now = self.now;
        self.m().act(Action::Tick(now));
        out.iter().fold(0.0, |a, x| a.max(x.abs()))
    }

    fn com(&mut self) {
        self.shift(Control::Output);
    }

    fn shift(&mut self, c: Control) {
        self.m().act(Action::Press(Control::Shift));
        press(self.m(), c);
        self.m().act(Action::Release(Control::Shift));
    }

    fn controller(&mut self) {
        self.com();
        press(self.m(), Control::T(1));
        assert!(controlling(self.m()), "{}", self.m().status);
    }

    fn turn(&mut self, encoder: usize, steps: i32) {
        self.m().act(Action::Turn { encoder, steps });
    }

    fn shift_turn(&mut self, encoder: usize, steps: i32) {
        self.m().act(Action::Press(Control::Shift));
        self.turn(encoder, steps);
        self.m().act(Action::Release(Control::Shift));
    }

    fn down(&mut self, key: i32) {
        self.m().act(Action::KeyDown { key, source: Source::Key(key as u32), position: None });
    }

    fn up(&mut self, key: i32) {
        self.m().act(Action::KeyUp { source: Source::Key(key as u32) });
    }

    /// What has reached the MIDI output since the last look.
    fn sent(&mut self) -> Vec<[u8; 3]> {
        self.run(512);
        std::mem::take(&mut self.host.0.borrow_mut().midi_sent)
    }
}

#[test]
fn shift_and_the_output_key_open_the_system_screen_with_its_pages_on_the_t_keys() {
    let mut d = Desk::new("com-pages");
    d.com();
    assert_eq!(shown(d.m()), Some(Page::Home));
    for (t, to) in [(0, Page::System), (1, Page::Control), (2, Page::Devices)] {
        press(d.m(), Control::T(t));
        assert_eq!(shown(d.m()), Some(to));
        let v = View::of(d.m());
        assert_eq!(v.light(Control::T(t)), Light::Lit);
        for other in (0..3).filter(|o| *o != t) {
            assert_eq!(v.light(Control::T(other)), Light::Off, "T{} works and is not drawn grey", other + 1);
        }
        assert_eq!(v.light(Control::T(3)), Light::Dim);
        press(d.m(), Control::T(t));
        assert_eq!(shown(d.m()), Some(Page::Home), "the same key goes back");
    }
    press(d.m(), Control::T(3));
    assert!(shown(d.m()) == Some(Page::Home) && d.m().status.contains("No file transfer"), "{}", d.p.model.status);
    press(d.m(), Control::T(2));
    d.com();
    assert_eq!(shown(d.m()), Some(Page::Home), "so do SHIFT and the output key");
    d.com();
    assert_eq!(shown(d.m()), None);
    d.com();
    press(d.m(), Control::T(0));
    press(d.m(), Control::Back);
    press(d.m(), Control::Back);
    assert_eq!(shown(d.m()), None, "and BACK");
    for c in [Control::Mode(Mode::Tape), Control::Tempo, Control::Sample, Control::Mode(Mode::Synth)] {
        d.com();
        assert!(shown(d.m()).is_some());
        press(d.m(), c);
        assert_eq!(shown(d.m()), None, "{c:?} goes where it always goes");
    }
}

#[test]
fn every_setting_is_still_reached_from_menu_and_from_the_system_screen() {
    let mut d = Desk::new("com-reach");
    let has = |d: &mut Desk, c: Cmd| menu_entries(d.m()).iter().any(|(k, _)| *k == c);
    for skin in Skin::ALL {
        d.m().settings.set("panel.skin", Some(skin.id()));
        for c in [Cmd::Settings, Cmd::Com(Page::System), Cmd::Com(Page::Control), Cmd::Com(Page::Devices)] {
            assert!(has(&mut d, c), "{c:?}");
        }
    }
    run_cmd(d.m(), Cmd::Settings);
    assert!(matches!(d.m().overlay, Some(Overlay::Settings { .. })));
    press(d.m(), Control::Menu);
    d.com();
    press(d.m(), Control::T(0));
    d.turn(0, 9);
    press(d.m(), Control::Encoder(3));
    assert!(matches!(d.m().overlay, Some(Overlay::Settings { .. })), "{}", d.p.model.status);
    press(d.m(), Control::Back);
    assert_eq!(shown(d.m()), Some(Page::System));
    run_cmd(d.m(), Cmd::Com(Page::Control));
    assert!(controlling(d.m()));
    run_cmd(d.m(), Cmd::Page(2));
    assert!(
        shown(d.m()).is_none() && d.m().page() == 2,
        "a task of MENU is not taken by the screen it was opened over"
    );
}

#[test]
fn as_a_controller_the_keys_are_sent_and_play_nothing_here() {
    let mut d = Desk::wired("com-control");
    d.down(0);
    assert!(d.run(4_800) > 0.02, "heard before");
    d.up(0);
    d.run(96_000);
    d.sent();
    d.controller();
    let v = View::of(d.m());
    assert!(v.coach.contains("not the sounds here") && v.coach.contains("BACK ends it"), "{}", v.coach);
    d.down(0);
    d.down(4);
    assert!(d.m().status.contains("Sent E4") && d.m().status.contains("not heard here"), "{}", d.p.model.status);
    assert_eq!(d.run(48_000), 0.0);
    d.up(0);
    d.up(4);
    assert_eq!(d.sent(), vec![[0x90, 60, 127], [0x90, 64, 127], [0x80, 60, 0], [0x80, 64, 0]]);
    press(d.m(), Control::Back);
    d.down(0);
    assert!(d.run(4_800) > 0.02, "heard again after");
    d.up(0);
}

#[test]
fn the_encoders_send_four_controllers_where_they_stand_or_how_far_they_turn() {
    let mut d = Desk::wired("com-encoders");
    let before = d.m().sound().clone();
    d.controller();
    for i in 0..4 {
        d.turn(i, 3 + i as i32);
    }
    d.turn(1, 500);
    d.turn(1, 1);
    d.turn(1, -2);
    assert_eq!(
        d.sent(),
        vec![[0xB0, 1, 3], [0xB0, 2, 4], [0xB0, 3, 5], [0xB0, 4, 6], [0xB0, 2, 127], [0xB0, 2, 125]],
        "nothing is sent for a turn past the end"
    );
    d.shift_turn(1, -1);
    d.turn(0, 1);
    d.turn(0, -1);
    d.turn(3, -5);
    assert_eq!(d.sent(), vec![[0xB0, 1, 1], [0xB0, 1, 127], [0xB0, 4, 123]]);
    d.shift_turn(0, 9);
    d.turn(0, 2);
    assert_eq!(d.sent(), vec![[0xB9, 1, 2]], "blue with SHIFT set channel 10");
    d.shift_turn(0, 50);
    assert_eq!(Item::OutChannel.text(d.m()), "16");
    assert_eq!(*d.m().sound(), before, "the sound here is untouched");
}

/// Presses a key, does `change`, lets the key go, and returns what was sent before the key was
/// let go and after.
fn held_through(tag: &str, inside: bool, change: impl Fn(&mut Desk)) -> (Vec<[u8; 3]>, Vec<[u8; 3]>) {
    let mut d = Desk::wired(tag);
    if inside {
        d.controller();
    }
    d.down(0);
    d.host.midi_in(MidiEvent::NoteOn { channel: 6, note: 40, velocity: 99 });
    let on = d.sent();
    assert!(on.contains(&[0x90, 60, 127]) && on.contains(&[0x90, 40, 99]), "{on:?}");
    change(&mut d);
    let before = d.sent();
    d.up(0);
    d.host.midi_in(MidiEvent::NoteOff { channel: 6, note: 40 });
    let after = d.sent();
    d.run(144_000);
    assert!(d.run(4_800) < 1e-4, "{tag}: something sounds on here");
    (before, after)
}

#[test]
fn a_key_held_through_any_change_is_let_go_once_on_its_own_channel() {
    let both = |v: &[[u8; 3]]| {
        let mut n: Vec<_> = v.iter().filter(|m| m[0] & 0xF0 == 0x80).copied().collect();
        n.sort();
        n
    };
    let gone = vec![[0x80, 40, 0], [0x80, 60, 0]];
    type Case = (&'static str, bool, fn(&mut Desk));
    let cases: [Case; 8] = [
        ("enter", false, |d| d.controller()),
        ("leave", true, |d| press(d.m(), Control::T(1))),
        ("leave-by-menu", true, |d| press(d.m(), Control::Menu)),
        ("leave-by-mode", true, |d| press(d.m(), Control::Mode(Mode::Drum))),
        ("channel", true, |d| d.shift_turn(0, 4)),
        ("filter", true, |d| {
            Item::Filter(Kind::Notes).turn(d.m(), -3);
        }),
        ("device-filter", false, |d| {
            d.com();
            press(d.m(), Control::T(2));
            d.turn(0, 1);
            d.turn(1, 2);
            d.turn(3, -2);
            assert!(d.m().status.contains("Sound module: notes in"), "{}", d.p.model.status);
        }),
        ("output-off", true, |d| {
            let rows = page::rows(d.m());
            let off = rows.iter().position(|(r, _)| matches!(r, page::Row::MidiOut(None))).unwrap();
            page::activate(d.m(), off);
        }),
    ];
    for (tag, inside, change) in cases {
        let (before, after) = held_through(&format!("held-{tag}"), inside, change);
        assert_eq!(both(&before), gone, "{tag}: let go by the change itself");
        assert_eq!(both(&after), Vec::<[u8; 3]>::new(), "{tag}: and not again by the keys");
    }
    let (before, after) = held_through("held-octave", true, |d| {
        d.shift_turn(2, 1);
        press(d.m(), Control::OctaveUp);
        assert_eq!(d.m().octave, 2);
    });
    assert!(before.is_empty(), "{before:?}");
    assert_eq!(both(&after), gone, "a key moved by two octaves still ends the note it started");
    let (before, after) = held_through("held-input-channel", false, |d| Item::InChannel.turn(d.m(), 3));
    assert_eq!(before, vec![[0x80, 40, 0]], "the MIDI keyboard's note ends when it is listened to elsewhere");
    assert_eq!(after, vec![[0x80, 60, 0]]);
}

#[test]
fn another_output_is_played_only_after_the_last_one_is_let_go() {
    let mut d = Desk::wired("com-swap");
    d.host.0.borrow_mut().lists.midi_outputs.push(device("fake-midi-out-2", "Drum box", "", 0));
    d.down(0);
    d.sent();
    d.com();
    press(d.m(), Control::T(2));
    d.turn(0, 2);
    d.turn(3, 1);
    assert_eq!(d.host.0.borrow().midi_out_open.as_deref(), Some("fake-midi-out-2"), "{}", d.p.model.status);
    let sent = d.sent();
    assert_eq!(sent[..2], [[0x80, 60, 0], [0xB0, 123, 0]], "the first is let go as it closes");
    d.up(0);
    assert!(d.sent().iter().all(|m| m[0] & 0xF0 != 0x90));
}

#[test]
fn a_restart_is_never_a_controller() {
    let mut d = Desk::wired("com-restart");
    d.controller();
    d.shift_turn(1, -1);
    d.m().save_now();
    let host = FakeHost::with(lists());
    let mut p = open(&d.tmp, &host);
    assert!(!controlling(&p.model) && shown(&p.model).is_none());
    p.model.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
    let out = host.render(4_800);
    assert!(out.iter().any(|x| x.abs() > 0.02));
    assert_eq!(p.model.settings.get("control.encoders"), Some("relative"), "how it was set up is kept");
}

#[test]
fn looking_round_writes_no_setting_and_an_older_file_means_what_it_did() {
    let mut d = Desk::wired("com-older");
    let before = d.m().settings.to_text();
    let told = |host: &FakeHost| {
        let mut p = host.0.borrow_mut();
        std::mem::take(&mut p.midi_sent)
    };
    for t in [0, 1, 2] {
        d.com();
        press(d.m(), Control::T(t));
        for e in 0..3 {
            if t != 1 {
                d.turn(e, 1);
            }
        }
        press(d.m(), Control::Back);
        press(d.m(), Control::Back);
    }
    assert_eq!(d.m().settings.to_text(), before);
    assert!(Item::LISTED.iter().all(|i| ["1", "both", "tape", "0"].contains(&i.text(&d.p.model).as_str())));
    d.run(512);
    told(&d.host);
    d.down(0);
    d.up(0);
    assert_eq!(d.sent(), vec![[0x90, 60, 127], [0x80, 60, 0]], "channel 1, as it always was");
}

#[test]
fn the_devices_are_listed_by_name_with_what_each_does() {
    let mut l = lists();
    l.midi.push(device("in-2", "Groove desk 20:0", "", 0));
    l.midi_outputs.push(device("out-2", "Groove desk 20:1", "", 0));
    let mut d = Desk::new("com-devices");
    d.host.0.borrow_mut().lists = l;
    d.com();
    press(d.m(), Control::T(2));
    let names: Vec<String> = devices(d.m()).into_iter().map(|d| d.name).collect();
    assert_eq!(names, ["Keys 25", "Groove desk", "Sound module"], "a device's two ports are one device");
    assert!(d.host.0.borrow().midi_open.is_none(), "looking opens nothing");
    d.turn(3, 1);
    assert_eq!(d.host.0.borrow().midi_open.as_deref(), Some("fake-midi-1"));
    d.turn(3, 1);
    assert!(d.m().status.contains("no port for more"), "{}", d.p.model.status);
    d.turn(0, 1);
    d.turn(3, 3);
    {
        let f = d.host.0.borrow();
        assert_eq!((f.midi_open.as_deref(), f.midi_out_open.as_deref()), (Some("in-2"), Some("out-2")));
    }
    d.turn(1, 1);
    d.turn(3, -2);
    assert!(d.m().status.contains("Groove desk: clock in"), "{}", d.p.model.status);
    d.m().save_now();
    let text = d.m().settings.to_text();
    assert!(text.contains("midi.device.1 = Groove desk") && text.contains("midi.device.1.clock = in"), "{text}");
    d.host.0.borrow_mut().lists.midi.clear();
    d.host.0.borrow_mut().lists.midi_outputs.clear();
    d.run(48_000 + 512);
    let gone = devices(d.m());
    assert!(gone.iter().all(|d| d.missing) && gone.iter().any(|d| d.name == "Groove desk"), "{gone:?}");
    assert!(d.host.0.borrow().midi_open.is_none() && d.host.0.borrow().midi_out_open.is_none());
    let v = View::of(d.m());
    assert!(v.encoders[3].value.contains("missing") || format!("{:?}", v.com).contains("missing"));
    d.host.0.borrow_mut().lists.midi = vec![device("in-9", "Groove desk 28:0", "", 0)];
    d.host.0.borrow_mut().lists.midi_outputs =
        vec![device("out-9", "Groove desk 28:1", "", 0), device("x", "Other", "", 0)];
    d.run(48_000 + 512);
    let f = d.host.0.borrow();
    assert_eq!(
        (f.midi_open.as_deref(), f.midi_out_open.as_deref()),
        (Some("in-9"), Some("out-9")),
        "found again by name"
    );
}

#[test]
fn a_devices_filter_and_the_filter_for_all_both_have_to_let_a_message_by() {
    let mut d = Desk::wired("com-filters");
    let heard = |d: &mut Desk| {
        d.run(96_000);
        d.sent();
        d.host.midi_in(MidiEvent::NoteOn { channel: 0, note: 50, velocity: 80 });
        let sent = d.sent();
        let loud = d.run(4_800) > 1e-3;
        d.host.midi_in(MidiEvent::NoteOff { channel: 0, note: 50 });
        (sent.contains(&[0x90, 50, 80]), loud)
    };
    assert_eq!(heard(&mut d), (true, true));
    Item::Filter(Kind::Notes).turn(d.m(), -1);
    assert_eq!(d.m().settings.get("midi.notes"), Some("out"));
    assert_eq!(heard(&mut d), (false, false), "not let in, so nothing to send");
    Item::Filter(Kind::Notes).turn(d.m(), -1);
    assert_eq!(heard(&mut d), (false, true), "let in and kept");
    Item::Filter(Kind::Notes).turn(d.m(), 2);
    assert_eq!(d.m().settings.get("midi.notes"), None, "as it starts out, nothing is written");
    d.com();
    press(d.m(), Control::T(2));
    d.turn(1, 2);
    d.turn(3, -1);
    assert!(d.m().status.contains("Keys 25: notes out"), "{}", d.p.model.status);
    assert_eq!(heard(&mut d), (false, false), "kept out by the keyboard's own filter");
}

#[test]
fn the_song_origin_the_channels_and_the_detune_change_what_is_sent_and_heard() {
    let mut d = Desk::wired("com-midi-settings");
    d.com();
    press(d.m(), Control::T(0));
    d.turn(0, 1);
    d.turn(3, 2);
    d.down(0);
    d.up(0);
    assert_eq!(d.sent(), vec![[0x92, 60, 127], [0x82, 60, 0]], "channel 3");
    d.turn(1, 5);
    d.turn(3, 1);
    assert_eq!(d.p.model.settings.get("midi.origin"), Some("loop"), "{}", d.p.model.status);
    d.turn(0, -1);
    d.turn(1, 3);
    d.turn(3, 12);
    assert_eq!(d.m().settings.get("detune.notes"), Some("12"));
    let pitch = |d: &mut Desk, key: i32| {
        d.run(96_000);
        d.down(key);
        d.host.render(9_600);
        let out = d.host.render(48_000);
        d.up(key);
        let x: Vec<f32> = out.iter().step_by(2).copied().collect();
        // The lag at which the sound repeats best, in frames.
        (40..400).max_by_key(|lag| {
            (1e3 * x.windows(lag + 1).take(8_000).map(|w| (w[0] * w[*lag]) as f64).sum::<f64>()) as i64
        })
    };
    let up = pitch(&mut d, 0);
    d.turn(3, -12);
    assert_eq!(d.m().settings.get("detune.notes"), None);
    assert_eq!(up, pitch(&mut d, 12), "twelve notes of detune is an octave");
}

#[test]
fn the_monitor_lists_what_arrives_and_stays_readable_in_a_stream() {
    let mut d = Desk::wired("com-monitor");
    d.m().settings.set("midi.channel", Some("1"));
    page::apply_midi(d.m());
    let lines = |d: &mut Desk| match View::of(d.m()).com {
        Some(reel_app::panel::com::ComView::Monitor { monitor, .. }) => monitor,
        v => panic!("{v:?}"),
    };
    d.com();
    press(d.m(), Control::T(0));
    d.turn(0, 2);
    assert!(lines(&mut d).lines.is_empty());
    d.host.midi_in(MidiEvent::NoteOn { channel: 0, note: 50, velocity: 83 });
    for v in 0..500u16 {
        d.host.midi_in(MidiEvent::PitchBend { channel: 0, value: 8192 - v });
        d.host.midi_in(MidiEvent::Clock);
    }
    d.host.midi_in(MidiEvent::NoteOff { channel: 0, note: 50 });
    d.host.midi_in(MidiEvent::NoteOn { channel: 4, note: 51, velocity: 9 });
    d.run(512);
    let v = lines(&mut d);
    let said: Vec<_> =
        v.lines.iter().map(|l| (l.what.as_str(), l.channel.as_str(), l.value.as_str(), l.kept_out)).collect();
    assert_eq!(
        said,
        vec![
            ("note on", "01", "D3 83", false),
            ("bend x500", "01", "-499", false),
            ("note off", "01", "D3", false),
            ("note on", "05", "D#3 9", true),
        ],
        "a wheel takes one line, and what the channel keeps out is shown too"
    );
    assert!(v.foot.contains("500 clocks"), "{}", v.foot);
    d.turn(3, 1);
    d.host.midi_in(MidiEvent::Start);
    d.run(512);
    assert!(lines(&mut d).foot.contains("Held; 1 more") && lines(&mut d).lines.len() == 4);
    d.turn(3, -1);
    for k in 0..200 {
        d.host.midi_in_at(k * 1_500, MidiEvent::NoteOn { channel: 0, note: 60, velocity: 1 });
    }
    d.run(512);
    assert_eq!(lines(&mut d).lines.len(), 64, "the newest are kept");
    assert!(lines(&mut d).lines.iter().all(|l| l.time.is_empty()));
    press(d.m(), Control::T(2));
    d.turn(1, 4);
    d.turn(3, 1);
    press(d.m(), Control::T(0));
    assert_eq!(lines(&mut d).lines.last().unwrap().time, "0.298", "with the device's timestamp on");
}

#[test]
fn beat_match_sends_a_clock_only_once_an_output_is_chosen() {
    let mut d = Desk::new("com-clock");
    d.m().settings.set("tempo.sync", Some("tape"));
    press(d.m(), Control::Tempo);
    d.turn(1, 1);
    press(d.m(), Control::Play);
    d.run(48_000);
    assert!(d.host.0.borrow().midi_sent.is_empty());
    d.m().settings.set("midi.output", Some("fake-midi-out-1"));
    d.m().settings.set("midi.output_label", Some("Sound module"));
    page::apply_midi_out(d.m());
    d.host.render(96_000);
    let sent = d.sent();
    let clocks = sent.iter().filter(|m| m[0] == 0xF8).count();
    assert!((91..=98).contains(&clocks), "{clocks} clocks in two seconds at 120");
    assert_eq!((sent[0][0], sent[1][0]), (0xF2, 0xFB), "it joins the tape where it is");
    press(d.m(), Control::Stop);
    assert_eq!(d.sent().last(), Some(&[0xFC, 0, 0]));
    press(d.m(), Control::Play);
    d.run(12_000);
    d.sent();
    d.m().settings.set("midi.output", Some("off"));
    page::apply_midi_out(d.m());
    let left = std::mem::take(&mut d.host.0.borrow_mut().midi_sent);
    assert_eq!(left[0], [0xFC, 0, 0], "what follows is stopped as the output closes: {left:?}");
}

#[test]
fn the_screens_fit_at_every_size_in_both_looks() {
    for &skin in Skin::ALL {
        let dir = png_dir(&format!("com-{}", skin.id()));
        let mut d = Desk::wired(&format!("com-shots-{}", skin.id()));
        d.host.0.borrow_mut().lists.midi.push(device("long", "A controller with a very long name indeed 20:0", "", 0));
        d.m().settings.set("panel.skin", Some(skin.id()));
        let look = |d: &mut Desk, name: &str| {
            for (size_name, size) in SIZES {
                let (texts, _) = shot(&mut d.p, size, vec![], dir.as_deref(), &format!("{name}-{size_name}"));
                assert_fits(&texts, &format!("{} {name} at {size_name}", skin.id()));
            }
        };
        d.com();
        look(&mut d, "01-home");
        press(d.m(), Control::T(0));
        look(&mut d, "02-keyboard");
        d.turn(0, 1);
        d.turn(1, 5);
        look(&mut d, "03-midi");
        d.turn(0, 1);
        look(&mut d, "04-monitor-empty");
        for k in 0..20 {
            d.host.midi_in_at(k * 250_000, MidiEvent::NoteOn { channel: 0, note: 50 + k as u8, velocity: 83 });
            d.host.midi_in_at(k * 250_000, MidiEvent::PitchBend { channel: 9, value: 20 });
            d.host.midi_in_at(k * 250_000, MidiEvent::NoteOff { channel: 0, note: 50 + k as u8 });
        }
        d.run(512);
        look(&mut d, "05-monitor");
        d.turn(0, 1);
        look(&mut d, "06-system");
        press(d.m(), Control::T(2));
        look(&mut d, "07-devices");
        d.turn(0, 1);
        d.turn(1, 4);
        look(&mut d, "08-devices-other");
        d.turn(0, -9);
        d.turn(3, 1);
        press(d.m(), Control::T(0));
        d.turn(0, -1);
        look(&mut d, "09-monitor-stamped");
        for (size_name, size) in SIZES {
            let (texts, _) = shot(&mut d.p, size, vec![], None, "");
            for s in ["4.750", "note on", "note off", "01", "A4 83"] {
                assert!(texts.iter().any(|t| t.text == s), "{} at {size_name} says {s}", skin.id());
            }
        }
        press(d.m(), Control::T(1));
        look(&mut d, "10-controller");
        d.down(0);
        look(&mut d, "11-controller-key");
        d.up(0);
        press(d.m(), Control::Shift);
        look(&mut d, "12-controller-shift");
        press(d.m(), Control::Shift);
        d.host.0.borrow_mut().lists.midi_outputs.clear();
        d.run(48_000 + 512);
        look(&mut d, "13-controller-unplugged");
        press(d.m(), Control::Help);
        look(&mut d, "14-controller-help");
        press(d.m(), Control::Help);
        press(d.m(), Control::T(2));
        look(&mut d, "15-devices-missing");
        press(d.m(), Control::Back);
        press(d.m(), Control::Back);
        press(d.m(), Control::Mode(Mode::Tape));
        d.com();
        press(d.m(), Control::T(1));
        look(&mut d, "16-controller-from-tape");
        run_cmd(d.m(), Cmd::Settings);
        look(&mut d, "17-settings");
        let rows = page::rows(d.m());
        for (r, name) in [
            (page::Row::Item(Item::Filter(Kind::Notes)), "20-settings-midi"),
            (page::Row::Item(Item::Semitones), "21-settings-detune"),
        ] {
            let at = rows.iter().position(|(k, _)| *k == r).unwrap();
            d.m().overlay = Some(Overlay::Settings { sel: at });
            look(&mut d, name);
        }
        let at = rows.iter().position(|(k, _)| *k == page::Row::Bluetooth).unwrap();
        page::activate(d.m(), at);
        assert!(d.m().status.contains("pair it in"), "{}", d.p.model.status);
        d.m().overlay = None;
        press(d.m(), Control::Menu);
        look(&mut d, "18-menu");
    }
}

#[test]
fn click_sync_is_said_on_the_system_screen_too() {
    for &skin in Skin::ALL {
        let mut d = Desk::wired(&format!("com-click-{}", skin.id()));
        d.m().settings.set("panel.skin", Some(skin.id()));
        press(d.m(), Control::Tempo);
        d.turn(1, 3);
        press(d.m(), Control::Encoder(1));
        assert!(d.m().tempo.click(), "{}", d.p.model.status);
        d.controller();
        for (size_name, size) in SIZES {
            let dir = png_dir(&format!("com-{}", skin.id()));
            let (texts, _) = shot(&mut d.p, size, vec![], dir.as_deref(), &format!("19-controller-click-{size_name}"));
            assert_fits(&texts, &format!("{} at {size_name}", skin.id()));
            let says = |s: &str| texts.iter().any(|t| t.text.contains(s));
            assert!(says("CLICK SYNC") && says("KEYS PLAY NO SOUND HERE"), "{} {size_name}: {texts:?}", skin.id());
        }
    }
}

/// Turns a filter or a device's own from both to in, with `what` said of it.
fn shut_out(d: &mut Desk, kind: Kind, of_device: bool) {
    if of_device {
        run_cmd(d.m(), Cmd::Com(Page::Devices));
        d.turn(0, 9);
        d.turn(1, -9);
        d.turn(1, 1 + Kind::ALL.iter().position(|k| *k == kind).unwrap() as i32);
        d.turn(3, -2);
        assert!(d.m().status == format!("Sound module: {} in", kind.name()), "{}", d.p.model.status);
    } else {
        Item::Filter(kind).turn(d.m(), -2);
    }
}

#[test]
fn the_clock_and_controller_filters_keep_them_in_for_all_and_for_one_device() {
    for of_device in [false, true] {
        let mut d = Desk::wired(&format!("com-keep-in-{of_device}"));
        d.m().settings.set("tempo.sync", Some("tape"));
        press(d.m(), Control::Tempo);
        d.turn(1, 1);
        press(d.m(), Control::Play);
        d.host.render(48_000);
        assert!(d.sent().iter().any(|m| m[0] == 0xF8));
        shut_out(&mut d, Kind::Clock, of_device);
        let sent = d.sent();
        assert_eq!(sent.last(), Some(&[0xFC, 0, 0]), "what follows is stopped: {sent:?}");
        d.host.render(48_000);
        assert!(d.sent().is_empty());
        shut_out(&mut d, Kind::Other, of_device);
        run_cmd(d.m(), Cmd::Com(Page::Control));
        d.turn(0, 5);
        assert!(d.m().status.contains("controllers are kept in"), "{}", d.p.model.status);
        assert!(d.sent().is_empty());
        d.down(0);
        assert_eq!(d.sent(), vec![[0x90, 60, 127]], "notes still go");
        d.up(0);
    }
}

#[test]
fn the_display_says_the_keys_are_silent_and_how_to_end_it_whatever_the_line_above_says() {
    for &skin in Skin::ALL {
        let mut d = Desk::wired(&format!("com-leave-{}", skin.id()));
        let dir = png_dir(&format!("com-{}", skin.id()));
        d.m().settings.set("panel.skin", Some(skin.id()));
        let look = |d: &mut Desk, name: &str| {
            for (size_name, size) in SIZES {
                let (texts, _) = shot(&mut d.p, size, vec![], dir.as_deref(), &format!("{name}-{size_name}"));
                assert_fits(&texts, &format!("{} {name} at {size_name}", skin.id()));
                for s in ["KEYS PLAY NO SOUND HERE", "T2 or BACK ends it"] {
                    assert!(texts.iter().any(|t| t.text == s), "{} {name} at {size_name} says {s}", skin.id());
                }
            }
        };
        d.controller();
        press(d.m(), Control::Shift);
        look(&mut d, "22-controller-shift");
        press(d.m(), Control::Shift);
        reel_app::panel::learn::start(d.m(), 0);
        d.run(512);
        run_cmd(d.m(), Cmd::Com(Page::Control));
        assert!(controlling(d.m()) && View::of(d.m()).coach.starts_with("1/"), "{}", View::of(d.m()).coach);
        look(&mut d, "23-controller-lesson");
    }
}
