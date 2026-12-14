mod common;
use common::*;
use egui::{Event, Key, Modifiers, MouseWheelUnit, Pos2, Rect, TouchDeviceId, TouchId, TouchPhase, pos2, vec2};
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Model, Source, TouchVelocity, View};
use reel_app::ui::{DRAG_STEP, Layout, PanelInput, SLOP, WHEEL_STEP};
use reel_audio::MidiEvent;
use reel_core::Command;

fn layout() -> Layout {
    Layout::new(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 480.0)), reel_app::panel::Skin::Studio)
}

struct Rig {
    _tmp: TempDir,
    host: FakeHost,
    m: Model,
    input: PanelInput,
    l: Layout,
    t: f64,
}

impl Rig {
    fn new() -> Rig {
        let tmp = TempDir::new("input");
        let host = FakeHost::with(lists());
        let m = open(&tmp, &host).model;
        Rig { _tmp: tmp, host, m, input: PanelInput::default(), l: layout(), t: 0.0 }
    }

    fn feed_with(&mut self, events: Vec<Event>, mods: Modifiers) -> Vec<Action> {
        self.t += 0.016;
        let v = View::of(&self.m);
        let actions = self.input.handle(&events, mods, self.t, &self.l, &v);
        for a in &actions {
            self.m.act(a.clone());
        }
        actions
    }

    fn feed(&mut self, events: Vec<Event>) -> Vec<Action> {
        self.feed_with(events, Modifiers::NONE)
    }

    fn turns(actions: &[Action]) -> i32 {
        actions.iter().map(|a| if let Action::Turn { steps, .. } = a { *steps } else { 0 }).sum()
    }

    fn key_rect(&self, k: i32) -> Rect {
        self.l.keys().into_iter().find(|(n, _, _)| *n == k).unwrap().1
    }
}

fn touch(id: u64, phase: TouchPhase, pos: Pos2) -> Event {
    Event::Touch { device_id: TouchDeviceId(1), id: TouchId(id), phase, pos, force: Some(0.0) }
}

fn downs(a: &[Action]) -> usize {
    a.iter().filter(|a| matches!(a, Action::KeyDown { .. })).count()
}

#[test]
fn a_vertical_drag_turns_one_step_per_eight_points_and_a_tap_confirms() {
    let mut r = Rig::new();
    let c = r.l.encoders[1].center();
    let a = r.feed(drag(c, 3.0 * DRAG_STEP + 1.0));
    assert_eq!(Rig::turns(&a), 3);
    assert!(a.iter().all(|a| matches!(a, Action::Turn { encoder: 1, .. })));
    let a = r.feed(drag(c, -(2.0 * DRAG_STEP + 1.0)));
    assert_eq!(Rig::turns(&a), -2);
    let a = r.feed(drag(c, SLOP - 1.0));
    assert_eq!(Rig::turns(&a), 0);
    assert!(a.contains(&Action::Press(Control::Encoder(1))), "a small wobble is still a tap: {a:?}");
    let a = r.feed(click(c));
    assert_eq!(a, vec![Action::Press(Control::Encoder(1)), Action::Release(Control::Encoder(1))]);
}

#[test]
fn the_wheel_turns_the_encoder_under_the_pointer() {
    let mut r = Rig::new();
    let c = r.l.encoders[2].center();
    let wheel = |unit, y| Event::MouseWheel {
        unit,
        delta: vec2(0.0, y),
        phase: TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    };
    let a = r.feed(vec![Event::PointerMoved(c), wheel(MouseWheelUnit::Point, 2.0 * WHEEL_STEP)]);
    assert_eq!(a, vec![Action::Turn { encoder: 2, steps: 2 }]);
    let a = r.feed(vec![wheel(MouseWheelUnit::Line, -1.0)]);
    assert_eq!(a, vec![Action::Turn { encoder: 2, steps: -1 }]);
    let a =
        r.feed(vec![wheel(MouseWheelUnit::Point, WHEEL_STEP * 0.4), wheel(MouseWheelUnit::Point, WHEEL_STEP * 0.7)]);
    assert_eq!(Rig::turns(&a), 1, "small scrolls add up");
    let a = r.feed(vec![Event::PointerMoved(r.l.display.center()), wheel(MouseWheelUnit::Point, 100.0)]);
    assert!(a.is_empty(), "the wheel away from an encoder turns nothing");
    let a = r.feed(vec![Event::PointerMoved(c), wheel(MouseWheelUnit::Point, WHEEL_STEP * 0.8)]);
    assert!(a.is_empty());
    let other = r.l.encoders[1].center();
    let a = r.feed(vec![Event::PointerMoved(other), wheel(MouseWheelUnit::Point, WHEEL_STEP * 0.3)]);
    assert!(a.is_empty(), "what was left over on one encoder does not turn the next: {a:?}");
}

#[test]
fn four_key_pairs_turn_the_encoders() {
    let mut r = Rig::new();
    let pairs = [(Key::C, Key::V), (Key::B, Key::N), (Key::M, Key::Comma), (Key::Period, Key::Slash)];
    for (i, (down, up)) in pairs.into_iter().enumerate() {
        assert_eq!(r.feed(key(up, Modifiers::NONE)), vec![Action::Turn { encoder: i, steps: 1 }]);
        assert_eq!(r.feed(key(down, Modifiers::NONE)), vec![Action::Turn { encoder: i, steps: -1 }]);
    }
}

#[test]
fn computer_keys_play_a_chromatic_octave_without_repeats_or_modifiers() {
    let mut r = Rig::new();
    let row = [Key::A, Key::W, Key::S, Key::E, Key::D, Key::F, Key::T, Key::G, Key::Y, Key::H, Key::U, Key::J, Key::K];
    for (semi, k) in row.into_iter().enumerate() {
        let a = r.feed(key(k, Modifiers::NONE));
        assert_eq!(a[0], Action::KeyDown { key: semi as i32, source: Source::Key(semi as u32), position: None });
        assert_eq!(r.m.last_note.unwrap().0 as i32, 60 + semi as i32);
    }
    let press = |k, repeat, modifiers| Event::Key { key: k, physical_key: None, pressed: true, repeat, modifiers };
    let a = r.feed(vec![press(Key::A, false, Modifiers::NONE), press(Key::A, true, Modifiers::NONE)]);
    assert_eq!(downs(&a), 1, "key repeat does not play again");
    r.feed(vec![Event::Key {
        key: Key::A,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    for mods in [Modifiers::CTRL, Modifiers::ALT, Modifiers::COMMAND, Modifiers::SHIFT] {
        let a = r.feed_with(vec![press(Key::S, false, mods)], mods);
        assert_eq!(downs(&a), 0, "{mods:?}+S plays nothing");
    }
    r.feed(vec![]);
    let a = r.feed(key(Key::X, Modifiers::NONE));
    assert!(a.contains(&Action::Press(Control::OctaveUp)));
    r.feed(key(Key::A, Modifiers::NONE));
    assert_eq!(r.m.last_note.unwrap().0, 72);
}

#[test]
fn shift_on_the_computer_keyboard_is_the_panel_shift() {
    let mut r = Rig::new();
    let a = r.feed_with(vec![], Modifiers::SHIFT);
    assert_eq!(a, vec![Action::Press(Control::Shift)]);
    let a = r.feed(vec![]);
    assert_eq!(a, vec![Action::Release(Control::Shift)]);
    assert!(r.m.shift_latched, "a Shift tap latches");
    r.feed_with(vec![], Modifiers::SHIFT);
    r.feed_with(key(Key::F1, Modifiers::SHIFT), Modifiers::SHIFT);
    r.feed(vec![]);
    assert!(r.m.overlay.is_some(), "Shift+F1 opens the engine chooser");
}

#[test]
fn one_note_per_finger_and_the_emulated_mouse_is_ignored() {
    let mut r = Rig::new();
    let (k0, k4) = (r.key_rect(0).center(), r.key_rect(4).center());
    let mut events = vec![touch(1, TouchPhase::Start, k0)];
    events.extend(click(k0).into_iter().take(2));
    let a = r.feed(events);
    assert_eq!(downs(&a), 1, "the finger and the mouse egui makes from it play once: {a:?}");
    let a = r.feed(vec![touch(2, TouchPhase::Start, k4)]);
    assert_eq!(downs(&a), 1);
    assert_eq!(r.m.held_notes().len(), 2);
    r.feed(vec![touch(1, TouchPhase::End, k0)]);
    assert_eq!(r.m.held_notes(), vec![64]);
    let a = r.feed(vec![touch(2, TouchPhase::Move, r.key_rect(5).center())]);
    assert!(matches!(a[..], [Action::KeySlide { key: 5, .. }]), "sliding a finger moves the note: {a:?}");
    r.feed(vec![touch(2, TouchPhase::Cancel, k4)]);
    assert!(r.m.held_notes().is_empty());
}

#[test]
fn a_touch_without_pressure_plays_loud_and_position_mode_reads_height() {
    let mut r = Rig::new();
    let k = r.key_rect(0);
    r.feed(vec![touch(1, TouchPhase::Start, pos2(k.center().x, k.bottom() - 2.0))]);
    assert_eq!(r.m.last_note.unwrap().1, 1.0, "force 0 and the bottom of a key still play at full velocity");
    r.feed(vec![touch(1, TouchPhase::End, k.center())]);
    r.m.settings.set("touch.velocity", Some("position"));
    assert_eq!(r.m.touch_velocity(), TouchVelocity::Position);
    let mut v = Vec::new();
    for y in [k.top() + 1.0, k.center().y, k.bottom() - 1.0] {
        r.feed(vec![touch(1, TouchPhase::Start, pos2(k.center().x, y))]);
        v.push(r.m.last_note.unwrap().1);
        r.feed(vec![touch(1, TouchPhase::End, pos2(k.center().x, y))]);
    }
    assert!(v[0] > 0.95 && v[0] > v[1] && v[1] > v[2] && v[2] >= 0.25, "{v:?}");
    assert!(View::of(&r.m).velocity.unwrap().contains("vel"), "the velocity used is shown");
}

#[test]
fn a_pointer_leaving_the_window_or_focus_lost_releases_notes() {
    let mut r = Rig::new();
    let k = r.key_rect(2).center();
    r.feed(click(k).into_iter().take(2).collect());
    assert_eq!(r.m.held_notes().len(), 1);
    r.feed(vec![Event::PointerGone]);
    assert!(r.m.held_notes().is_empty(), "a mouse that leaves mid-press lets the note go");
    r.feed(key(Key::A, Modifiers::NONE).into_iter().take(1).collect());
    r.feed(vec![touch(3, TouchPhase::Start, r.key_rect(7).center())]);
    assert_eq!(r.m.held_notes().len(), 2);
    r.feed(vec![Event::WindowFocused(false)]);
    assert!(r.m.held_notes().is_empty());
}

#[test]
fn turning_while_a_note_is_held_keeps_it_sounding() {
    let mut r = Rig::new();
    r.feed(key(Key::A, Modifiers::NONE).into_iter().take(1).collect());
    r.host.render(4800);
    for _ in 0..5 {
        r.feed(key(Key::V, Modifiers::NONE));
    }
    let out = r.host.render(4800);
    let peak = out.iter().fold(0.0f32, |a, s| a.max(s.abs()));
    assert!(peak > 0.01, "the note goes on while the sound changes: peak {peak}");
}

#[test]
fn midi_is_off_until_chosen_then_plays_bends_and_moves_encoders() {
    let mut r = Rig::new();
    assert!(r.host.0.borrow().midi_open.is_none(), "no MIDI port is opened before one is chosen");
    r.host.midi_in(MidiEvent::NoteOn { channel: 0, note: 60, velocity: 100 });
    r.m.act(Action::Tick(1.0));
    assert!(!r.m.played);
    r.m.settings.set("midi.input", Some("fake-midi-1"));
    reel_app::panel::settings_page::apply_midi(&mut r.m);
    assert_eq!(r.host.0.borrow().midi_open.as_deref(), Some("fake-midi-1"));
    r.host.midi_in(MidiEvent::NoteOn { channel: 0, note: 62, velocity: 64 });
    r.host.midi_in(MidiEvent::PitchBend { channel: 0, value: 16383 });
    r.m.act(Action::Tick(1.1));
    assert_eq!(r.m.last_note.map(|n| n.0), Some(62));
    assert!(r.m.status.contains("D4"), "{}", r.m.status);
    let before = r.m.sound().params[0];
    r.host.midi_in(MidiEvent::ControlChange { channel: 0, controller: 46, value: 127 });
    r.host.midi_in(MidiEvent::ControlChange { channel: 0, controller: 46, value: 120 });
    r.m.act(Action::Tick(1.2));
    assert_ne!(r.m.sound().params[0], before, "CC 46 moves the blue encoder");
    r.host.midi_in(MidiEvent::ControlChange { channel: 0, controller: 1, value: 127 });
    r.m.act(Action::Tick(1.3));
    assert_eq!(r.m.mod_wheel, 1.0, "the mod wheel is kept for the modulator");
    let sent = &r.host.0.borrow().sent;
    assert!(
        !sent.iter().any(|c| matches!(c, Command::Bend(_))),
        "MIDI bend goes straight to the audio, not through the panel"
    );
}

#[test]
fn a_midi_note_with_no_output_says_why() {
    let tmp = TempDir::new("midinoout");
    let mut l = lists();
    l.outputs.clear();
    let host = FakeHost::with(l);
    let mut m = open(&tmp, &host).model;
    m.settings.set("midi.input", Some("fake-midi-1"));
    reel_app::panel::settings_page::apply_midi(&mut m);
    host.midi_in(MidiEvent::NoteOn { channel: 0, note: 60, velocity: 90 });
    m.act(Action::Tick(1.0));
    assert!(m.status.starts_with("No sound:"), "{}", m.status);
}

#[test]
fn a_chosen_midi_channel_ignores_the_others() {
    let mut r = Rig::new();
    r.m.settings.set("midi.input", Some("fake-midi-1"));
    reel_app::panel::settings_page::apply_midi(&mut r.m);
    r.host.midi_in(MidiEvent::NoteOn { channel: 5, note: 50, velocity: 100 });
    r.m.act(Action::Tick(1.0));
    assert_eq!(r.m.last_note.map(|n| n.0), Some(50), "every channel by default");
    reel_app::panel::settings_page::open(&mut r.m);
    let rows = reel_app::panel::settings_page::rows(&r.m);
    let ch = rows.iter().position(|(row, _)| *row == reel_app::panel::settings_page::Row::MidiChannel).unwrap();
    assert_eq!(rows[ch].1.detail, "every channel");
    reel_app::panel::settings_page::change(&mut r.m, ch, 2);
    assert_eq!(reel_app::panel::settings_page::rows(&r.m)[ch].1.detail, "2");
    r.host.midi_in(MidiEvent::NoteOn { channel: 0, note: 52, velocity: 100 });
    r.host.midi_in(MidiEvent::ControlChange { channel: 0, controller: 46, value: 0 });
    r.m.act(Action::Tick(1.1));
    assert_eq!(r.m.last_note.map(|n| n.0), Some(50), "channel 1 is ignored when 2 is chosen");
    r.host.midi_in(MidiEvent::NoteOn { channel: 1, note: 53, velocity: 100 });
    r.m.act(Action::Tick(1.2));
    assert_eq!(r.m.last_note.map(|n| n.0), Some(53));
    reel_app::panel::settings_page::change(&mut r.m, ch, -2);
    assert_eq!(reel_app::panel::settings_page::rows(&r.m)[ch].1.detail, "every channel");
}

fn row_at(m: &Model, row: reel_app::panel::settings_page::Row) -> usize {
    reel_app::panel::settings_page::rows(m).iter().position(|(r, _)| *r == row).unwrap()
}

fn choose_midi(m: &mut Model, id: &str) {
    use reel_app::panel::settings_page as sp;
    sp::open(m);
    let at = row_at(m, sp::Row::Midi(Some(id.into())));
    sp::activate(m, at);
}

#[test]
fn choosing_another_midi_keyboard_listens_on_every_channel_again() {
    use reel_app::panel::settings_page as sp;
    let mut r = Rig::new();
    r.host.0.borrow_mut().lists.midi.push(device("fake-midi-2", "Pads 8", "", 0));
    choose_midi(&mut r.m, "fake-midi-1");
    let ch = row_at(&r.m, sp::Row::MidiChannel);
    sp::change(&mut r.m, ch, 3);
    assert_eq!(sp::midi_channel(&r.m), Some(2));
    choose_midi(&mut r.m, "fake-midi-1");
    assert_eq!(sp::midi_channel(&r.m), Some(2), "choosing the same keyboard again keeps its channel");
    choose_midi(&mut r.m, "fake-midi-2");
    assert_eq!(sp::midi_channel(&r.m), None, "another keyboard is heard on every channel");
    assert!(r.m.status.contains("every channel"), "{}", r.m.status);
    r.host.midi_in(MidiEvent::NoteOn { channel: 0, note: 60, velocity: 100 });
    r.m.act(Action::Tick(1.0));
    assert_eq!(r.m.last_note.map(|n| n.0), Some(60));
}

#[test]
fn a_note_on_another_channel_says_which_and_what_is_listened_to() {
    let mut r = Rig::new();
    r.m.settings.set("midi.input", Some("fake-midi-1"));
    r.m.settings.set("midi.channel", Some("3"));
    reel_app::panel::settings_page::apply_midi(&mut r.m);
    r.host.midi_in(MidiEvent::NoteOn { channel: 0, note: 60, velocity: 100 });
    r.m.act(Action::Tick(1.0));
    assert_eq!(r.m.last_note, None, "the note is still kept out");
    assert!(r.m.status.contains("channel 1 ignored") && r.m.status.contains("listening on 3"), "{}", r.m.status);
    r.m.status.clear();
    r.host.midi_in(MidiEvent::ControlChange { channel: 0, controller: 7, value: 1 });
    r.host.midi_in(MidiEvent::NoteOff { channel: 0, note: 60 });
    r.m.act(Action::Tick(1.1));
    assert!(!r.m.status.contains("ignored"), "only notes are reported: {}", r.m.status);
    r.host.midi_in(MidiEvent::NoteOn { channel: 2, note: 62, velocity: 100 });
    r.m.act(Action::Tick(1.2));
    assert_eq!(r.m.last_note.map(|n| n.0), Some(62));
}

#[test]
fn the_chosen_midi_keyboard_is_followed_out_and_back_in_at_any_address() {
    let mut r = Rig::new();
    choose_midi(&mut r.m, "fake-midi-1");
    assert_eq!(r.host.0.borrow().midi_open.as_deref(), Some("fake-midi-1"));
    r.host.0.borrow_mut().lists.midi.clear();
    r.m.act(Action::Tick(1.0));
    assert!(r.host.0.borrow().midi_open.is_none(), "an unplugged keyboard is closed");
    assert!(r.m.status.contains("Keys 25 unplugged"), "{}", r.m.status);
    r.host.0.borrow_mut().lists.midi.push(device("fake-midi-1", "Pads 8", "", 0));
    r.m.act(Action::Tick(2.0));
    assert!(r.host.0.borrow().midi_open.is_none(), "another keyboard at its old address is not taken for it");
    r.host.0.borrow_mut().lists.midi.push(device("fake-midi-3", "Keys 25", "", 0));
    r.m.act(Action::Tick(2.5));
    assert!(r.host.0.borrow().midi_open.is_none(), "the inputs are looked at once a second");
    r.m.act(Action::Tick(3.0));
    assert_eq!(r.host.0.borrow().midi_open.as_deref(), Some("fake-midi-3"), "it is opened where it came back");
    assert_eq!(r.m.settings.get("midi.input"), Some("fake-midi-3"));
    assert!(r.m.status.contains("MIDI keyboard: Keys 25"), "{}", r.m.status);
    r.host.midi_in(MidiEvent::NoteOn { channel: 0, note: 64, velocity: 100 });
    r.m.act(Action::Tick(3.1));
    assert_eq!(r.m.last_note.map(|n| n.0), Some(64));
}

#[test]
fn a_run_of_kept_out_notes_says_so_once_and_no_keyboard_means_no_looking() {
    let mut r = Rig::new();
    for t in 1..=4 {
        r.m.act(Action::Tick(t as f64));
    }
    assert_eq!(r.host.0.borrow().midi_lists, 0, "nothing is listed while no keyboard is chosen");
    r.m.settings.set("midi.input", Some("fake-midi-1"));
    r.m.settings.set("midi.channel", Some("3"));
    reel_app::panel::settings_page::apply_midi(&mut r.m);
    r.host.midi_in(MidiEvent::NoteOn { channel: 0, note: 60, velocity: 100 });
    r.m.act(Action::Tick(10.0));
    assert!(r.m.status.contains("ignored"), "{}", r.m.status);
    r.m.status = "something else".into();
    r.host.midi_in(MidiEvent::NoteOn { channel: 0, note: 61, velocity: 100 });
    r.m.act(Action::Tick(10.1));
    assert_eq!(r.m.status, "something else", "the same channel is not said again at once");
    r.host.midi_in(MidiEvent::NoteOn { channel: 5, note: 61, velocity: 100 });
    r.m.act(Action::Tick(10.2));
    assert!(r.m.status.contains("channel 6 ignored"), "{}", r.m.status);
    r.host.midi_in(MidiEvent::NoteOn { channel: 5, note: 61, velocity: 100 });
    r.m.act(Action::Tick(16.0));
    assert!(r.m.status.contains("channel 6 ignored"), "{}", r.m.status);
    let before = r.host.0.borrow().midi_lists;
    r.m.act(Action::Tick(16.2));
    r.m.act(Action::Tick(16.4));
    assert_eq!(r.host.0.borrow().midi_lists, before, "looked at once a second at most");
}

#[test]
fn a_midi_keyboard_missing_at_start_plays_once_plugged_in() {
    let tmp = TempDir::new("midilate");
    let host = FakeHost::with(lists());
    {
        let mut m = open(&tmp, &host).model;
        choose_midi(&mut m, "fake-midi-1");
        m.save_now();
    }
    host.0.borrow_mut().lists.midi.clear();
    let mut m = open(&tmp, &host).model;
    assert!(matches!(m.midi, Some(Err(_))), "{:?}", m.midi);
    assert!(m.status.contains("MIDI:"), "the start says the keyboard is missing: {}", m.status);
    host.0.borrow_mut().lists.midi = lists().midi;
    m.act(Action::Tick(1.0));
    assert_eq!(host.0.borrow().midi_open.as_deref(), Some("fake-midi-1"));
    host.midi_in(MidiEvent::NoteOn { channel: 0, note: 60, velocity: 100 });
    m.act(Action::Tick(1.1));
    assert_eq!(m.last_note.map(|n| n.0), Some(60));
}

#[test]
fn a_midi_port_name_drops_the_address_the_system_gave_it() {
    use reel_app::panel::settings_page::port_name;
    assert_eq!(port_name("MPKmini2:MPKmini2 MIDI 1 24:0"), "MPKmini2:MPKmini2 MIDI 1");
    assert_eq!(port_name("reface CP:reface CP MIDI 1 24:0 [24:0]"), "reface CP:reface CP MIDI 1");
    assert_eq!(port_name("Keys 25"), "Keys 25");
    assert_eq!(port_name("IAC Driver Bus 1"), "IAC Driver Bus 1");
}

fn ev(k: Key, physical: Option<Key>, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key { key: k, physical_key: physical, pressed, repeat: false, modifiers }
}

#[test]
fn ctrl_alt_or_cmd_let_go_of_held_keys_and_releases_always_count() {
    let mut r = Rig::new();
    r.feed(vec![ev(Key::A, Some(Key::A), true, Modifiers::NONE)]);
    assert_eq!(r.m.held_notes().len(), 1);
    let a = r.feed_with(vec![], Modifiers::CTRL);
    assert!(a.iter().any(|a| matches!(a, Action::KeyUp { .. })), "Ctrl going down lets the note go: {a:?}");
    assert!(r.m.held_notes().is_empty());
    let a = r.feed_with(vec![ev(Key::A, Some(Key::A), false, Modifiers::CTRL)], Modifiers::CTRL);
    assert!(a.is_empty(), "no second release: {a:?}");
    r.feed(vec![]);
    r.feed(vec![ev(Key::A, Some(Key::A), true, Modifiers::NONE)]);
    assert_eq!(r.m.held_notes().len(), 1, "A plays again afterwards");
    let a = r.feed_with(vec![ev(Key::A, Some(Key::A), false, Modifiers::ALT)], Modifiers::ALT);
    assert!(a.iter().any(|a| matches!(a, Action::KeyUp { .. })));
    assert!(r.m.held_notes().is_empty(), "a release with a modifier down still counts");

    r.feed(vec![]);
    r.feed(vec![ev(Key::Num1, Some(Key::Num1), true, Modifiers::NONE)]);
    let a = r.feed_with(vec![], Modifiers::COMMAND);
    assert!(a.contains(&Action::Release(Control::Sound(0))));
    let t = r.m.now;
    r.m.act(Action::Tick(t + reel_app::panel::SAVE_HOLD + 1.0));
    assert!(!r.m.status.to_lowercase().contains("saved"), "Cmd during a hold does not save: {}", r.m.status);
}

#[test]
fn keys_are_read_by_position_so_shift_does_not_change_them() {
    let mut r = Rig::new();
    let a = r.feed_with(vec![ev(Key::Exclamationmark, Some(Key::Num1), true, Modifiers::SHIFT)], Modifiers::SHIFT);
    assert!(a.contains(&Action::Press(Control::Sound(0))), "{a:?}");
    r.feed_with(vec![ev(Key::Exclamationmark, Some(Key::Num1), false, Modifiers::SHIFT)], Modifiers::SHIFT);
    r.feed(vec![]);
    assert!(matches!(
        r.m.overlay,
        Some(reel_app::panel::Overlay::Choose { what: reel_app::panel::Chooser::Sound { slot: 0 }, .. })
    ));
    r.feed(key(Key::Escape, Modifiers::NONE));
    let before = r.m.sound().params[3];
    r.feed_with(vec![ev(Key::Questionmark, Some(Key::Slash), true, Modifiers::SHIFT)], Modifiers::SHIFT);
    r.feed(vec![]);
    let fine = r.m.sound().params[3] - before;
    assert!(fine > 0.0 && fine < 0.02, "Shift and slash turn the orange encoder a fine step: {fine}");
}

#[test]
fn list_keys_move_change_and_choose() {
    let mut r = Rig::new();
    reel_app::panel::run_cmd(&mut r.m, reel_app::panel::Cmd::Settings);
    let sel = |m: &Model| match m.overlay {
        Some(reel_app::panel::Overlay::Settings { sel }) => sel,
        _ => usize::MAX,
    };
    let start = sel(&r.m);
    r.feed(key(Key::ArrowDown, Modifiers::NONE));
    assert_eq!(sel(&r.m), start + 1);
    r.feed(key(Key::ArrowUp, Modifiers::NONE));
    assert_eq!(sel(&r.m), start);
    r.feed(key(Key::ArrowDown, Modifiers::NONE));
    r.feed(key(Key::ArrowDown, Modifiers::NONE));
    r.feed(key(Key::Enter, Modifiers::NONE));
    assert_eq!(r.m.audio.as_ref().unwrap().id, "fake:usb-out", "Enter chooses the highlighted output");
    r.feed(key(Key::ArrowDown, Modifiers::NONE));
    let buffer = sel(&r.m);
    r.feed(key(Key::ArrowRight, Modifiers::NONE));
    assert_eq!(r.m.settings.get("output.buffer"), Some("64"), "Right changes the value");
    r.feed(key(Key::ArrowLeft, Modifiers::NONE));
    assert_eq!(sel(&r.m), buffer);
    assert_eq!(r.m.settings.get("output.buffer"), Some("default"));
    r.feed(key(Key::Escape, Modifiers::NONE));
    assert!(r.m.overlay.is_none());
    r.feed(key(Key::ArrowRight, Modifiers::NONE));
    assert_eq!(r.m.octave, 1, "with no list open, Right is an octave up");
}

#[test]
fn a_typed_name_takes_capitals_without_leaving_shift_on() {
    let mut r = Rig::new();
    press(&mut r.m, Control::Mode(reel_app::panel::Mode::Tape));
    reel_app::panel::run_cmd(&mut r.m, reel_app::panel::Cmd::Tapes);
    reel_app::panel::browser::run(&mut r.m, reel_app::panel::browser::Item::Rename);
    r.feed(vec![ev(Key::Backspace, None, true, Modifiers::NONE)]);
    r.feed_with(vec![ev(Key::B, None, true, Modifiers::SHIFT), Event::Text("B".into())], Modifiers::SHIFT);
    r.feed_with(vec![ev(Key::B, None, false, Modifiers::SHIFT)], Modifiers::SHIFT);
    let a = r.feed(vec![Event::Text("ass".into()), ev(Key::A, None, true, Modifiers::NONE)]);
    assert_eq!(downs(&a), 0, "letters type instead of playing");
    r.feed(vec![ev(Key::Enter, None, true, Modifiers::NONE)]);
    assert_eq!(r.m.tape.tape.name, "Bass");
    assert!(!r.m.shift(), "SHIFT is not left on by a capital letter");
}

#[test]
fn a_click_on_a_drawn_take_moves_the_head_and_picks_its_track() {
    let mut r = Rig::new();
    press(&mut r.m, Control::Mode(reel_app::panel::Mode::Tape));
    let take = vec![[0.5f32, 0.5]; 44_100];
    r.m.tape.tape.record(2, 0.0, &take, |_| 1.0, reel_tape::WriteModel::Resampled);
    let p = r.l.picture();
    let lane_h = p.height() / 4.0;
    let at = pos2(p.left() + p.width() * 0.025, p.top() + lane_h * 2.5);
    r.feed(click(at));
    assert_eq!(reel_app::panel::tape::track(&r.m), 2, "{}", r.m.status);
    let want = 0.025 * 20.0 * 44_100.0;
    assert!((r.m.tape.live.head - want).abs() < 50.0, "{} vs {want}", r.m.tape.live.head);
    let v = View::of(&r.m).tape.unwrap();
    assert!(v.lanes[2].iter().any(|t| t.2), "the clicked take is the one under the head");
}

#[test]
fn ctrl_or_cmd_z_undoes_and_with_shift_redoes() {
    let z = |pressed, m| ev(Key::Z, Some(Key::Z), pressed, m);
    for m in [Modifiers::CTRL, Modifiers::COMMAND, Modifiers::MAC_CMD] {
        let mut r = Rig::new();
        let a = r.feed_with(vec![z(true, m)], m);
        assert!(a.contains(&Action::Press(Control::Undo)), "{m:?}: {a:?}");
        r.feed_with(vec![z(false, m)], m);
        let shifted = Modifiers { shift: true, ..m };
        let a = r.feed_with(vec![z(true, shifted)], shifted);
        assert!(a.contains(&Action::Press(Control::Redo)), "{m:?} with Shift: {a:?}");
    }
    let mut r = Rig::new();
    let a = r.feed(vec![z(true, Modifiers::NONE)]);
    assert!(
        !a.iter().any(|a| matches!(a, Action::Press(Control::Undo | Control::Redo))),
        "Z alone is an octave key: {a:?}"
    );
}

#[test]
fn the_display_names_the_last_note_and_its_velocity_with_help_held_too() {
    let mut r = Rig::new();
    r.m.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
    r.m.act(Action::KeyUp { source: Source::Mouse });
    let shown = View::of(&r.m).velocity.expect("the last note is shown");
    assert!(shown.starts_with("C4 vel "), "{shown}");
    r.m.act(Action::Press(Control::Help));
    r.m.act(Action::KeyDown { key: 7, source: Source::Mouse, position: None });
    let shown = View::of(&r.m).velocity.expect("still shown while help is held");
    assert!(shown.starts_with("G4 vel "), "{shown}");
    r.m.act(Action::KeyUp { source: Source::Mouse });
    r.m.act(Action::Release(Control::Help));
}

#[test]
fn the_strip_shows_seven_to_fifteen_white_keys_and_octaves_shift_four_each_way() {
    let whites = |w: f32| {
        let l = Layout::new(Rect::from_min_size(Pos2::ZERO, vec2(w, 800.0)), reel_app::panel::Skin::Studio);
        l.keys().iter().filter(|k| !k.2).count()
    };
    assert_eq!(whites(400.0), 7, "a narrow window keeps an octave");
    assert_eq!(whites(3000.0), 15, "a wide one stops at two octaves and a C");
    let mid = whites(1280.0);
    assert!((7..=15).contains(&mid), "{mid}");
    let mut r = Rig::new();
    for _ in 0..10 {
        r.m.act(Action::Press(Control::OctaveUp));
        r.m.act(Action::Release(Control::OctaveUp));
    }
    assert_eq!(r.m.octave, 4);
    for _ in 0..20 {
        r.m.act(Action::Press(Control::OctaveDown));
        r.m.act(Action::Release(Control::OctaveDown));
    }
    assert_eq!(r.m.octave, -4, "nine octaves in all");
}
