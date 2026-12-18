mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{
    Action, Chooser, Cmd, Control, Mode, Model, Overlay, SAVE_HOLD, SOFTEST, Source, View, coach_line, menu_entries,
    run_cmd,
};
use reel_app::ui::{Layout, MIN_TARGET};

fn model(tmp: &TempDir) -> Model {
    open(tmp, &FakeHost::with(lists())).model
}

fn names(m: &Model) -> Vec<String> {
    View::of(m).encoders.iter().map(|e| e.name.clone()).collect()
}

#[test]
fn each_screen_names_its_four_encoders() {
    let tmp = TempDir::new("names");
    let mut m = model(&tmp);
    assert_eq!(names(&m), ["amount", "frequency", "topology", "detune"]);
    press(&mut m, Control::T(1));
    assert_eq!(names(&m), ["attack", "decay", "sustain", "release"]);
    press(&mut m, Control::Shift);
    assert_eq!(names(&m), ["play mode", "portamento", "bend range", "volume"]);
    press(&mut m, Control::Shift);
    assert_eq!(names(&m), ["attack", "decay", "sustain", "release"]);
    press(&mut m, Control::T(2));
    assert_eq!(View::of(&m).encoders.iter().filter(|e| !e.dead).count(), 4);
    press(&mut m, Control::Mode(Mode::Tape));
    assert_eq!(names(&m), ["scrub", "loop out", "speed", "record level"]);
    press(&mut m, Control::Shift);
    assert_eq!(names(&m), ["slide take", "loop in", "speed steps", "record level"]);
    press(&mut m, Control::Shift);
    press(&mut m, Control::Mode(Mode::Mixer));
    assert_eq!(names(&m), ["track 1", "track 2", "track 3", "track 4"]);
    press(&mut m, Control::Shift);
    assert_eq!(names(&m), ["pan 1", "pan 2", "pan 3", "pan 4"]);
    press(&mut m, Control::Shift);
    press(&mut m, Control::T(1));
    assert_eq!(names(&m), ["low", "mid", "high", "amount"]);
    press(&mut m, Control::T(2));
    assert_eq!(names(&m), ["tone", "size", "damping", "mix"]);
    press(&mut m, Control::T(3));
    assert_eq!(names(&m), ["left", "right", "drive", "release"]);
    press(&mut m, Control::Shift);
    assert_eq!(names(&m), ["both", "-", "-", "link"]);
    m.act(Action::Turn { encoder: 1, steps: 1 });
    assert!(m.status.contains("Nothing on this encoder"), "an unused encoder says so: {}", m.status);
}

#[test]
fn shift_works_held_and_as_tap_then_tap() {
    let tmp = TempDir::new("shift");
    let mut m = model(&tmp);
    m.act(Action::Press(Control::Shift));
    press(&mut m, Control::T(0));
    m.act(Action::Release(Control::Shift));
    assert_eq!(m.overlay, Some(Overlay::Choose { what: Chooser::Engine, sel: 0 }));
    assert!(!m.shift_latched, "a used held SHIFT does not latch");
    press(&mut m, Control::Back);
    press(&mut m, Control::Shift);
    assert!(m.shift_latched);
    m.act(Action::Turn { encoder: 0, steps: 1 });
    assert!(m.shift_latched, "a turn keeps the latch");
    press(&mut m, Control::T(0));
    assert!(matches!(m.overlay, Some(Overlay::Choose { what: Chooser::Engine, .. })));
    assert!(!m.shift_latched, "the next control uses the latch up");
    press(&mut m, Control::Back);
    press(&mut m, Control::Shift);
    press(&mut m, Control::Shift);
    assert!(!m.shift_latched, "a second SHIFT tap ends the latch");
}

#[test]
fn turning_past_a_limit_says_so_and_stepped_values_move_one_state() {
    let tmp = TempDir::new("limits");
    let mut m = model(&tmp);
    m.act(Action::Turn { encoder: 2, steps: 1 });
    assert_eq!(View::of(&m).encoders[2].value, "stack");
    m.act(Action::Turn { encoder: 2, steps: 1 });
    assert_eq!(View::of(&m).encoders[2].value, "branch");
    m.act(Action::Turn { encoder: 0, steps: -1000 });
    let at = m.sound().params[0];
    m.act(Action::Turn { encoder: 0, steps: -1 });
    assert_eq!(m.sound().params[0], at);
    assert!(m.status.contains("lowest") || m.status.contains("limit"), "{}", m.status);
    let before = m.sound().params[3];
    press(&mut m, Control::Shift);
    m.act(Action::Turn { encoder: 3, steps: 1 });
    let fine = m.sound().params[3] - before;
    press(&mut m, Control::Shift);
    m.act(Action::Turn { encoder: 3, steps: 1 });
    let coarse = m.sound().params[3] - before - fine;
    assert!(fine > 0.0 && coarse > fine * 5.0, "SHIFT turns in fine steps: {fine} vs {coarse}");
}

#[test]
fn every_key_tap_sounds_at_full_velocity_by_default() {
    let tmp = TempDir::new("vel");
    let mut m = model(&tmp);
    for (i, pos) in [None, Some(0.0), Some(0.5), Some(1.0), Some(f32::NAN)].into_iter().enumerate() {
        m.act(Action::KeyDown { key: i as i32, source: Source::Touch(i as u64), position: pos });
        assert_eq!(m.last_note.unwrap().1, 1.0, "touch at {pos:?}");
        m.act(Action::KeyUp { source: Source::Touch(i as u64) });
    }
    m.act(Action::KeyDown { key: 0, source: Source::Key(0), position: None });
    assert_eq!(m.last_note.unwrap().1, 1.0, "computer keys default to 100");
}

#[test]
fn position_velocity_is_loud_at_the_top_and_never_silent_at_the_bottom() {
    let tmp = TempDir::new("pos");
    let mut m = model(&tmp);
    m.settings.set("touch.velocity", Some("position"));
    let mut last = 2.0;
    for p in [0.0, 0.25, 0.5, 0.75, 1.0, 5.0] {
        m.act(Action::KeyDown { key: 0, source: Source::Mouse, position: Some(p) });
        let v = m.last_note.unwrap().1;
        m.act(Action::KeyUp { source: Source::Mouse });
        assert!(v <= last && v >= SOFTEST, "position {p}: velocity {v}");
        last = v;
    }
    assert_eq!(last, SOFTEST);
}

#[test]
fn a_note_without_an_output_says_why() {
    let tmp = TempDir::new("noout");
    let host = FakeHost::with(Default::default());
    let mut m = open(&tmp, &host).model;
    assert!(m.audio.is_err());
    assert!(coach_line(&m).contains("Settings"));
    m.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
    assert!(m.status.starts_with("No sound:") && m.status.contains("Settings"), "{}", m.status);
}

#[test]
fn holding_a_sound_key_saves_and_revert_returns_to_the_save() {
    let tmp = TempDir::new("save");
    let mut m = model(&tmp);
    m.act(Action::Turn { encoder: 0, steps: 10 });
    let edited = m.sound().params[0];
    m.act(Action::Press(Control::Sound(0)));
    m.act(Action::Tick(m.now + SAVE_HOLD + 0.1));
    m.act(Action::Release(Control::Sound(0)));
    assert!(m.status.to_lowercase().contains("saved"), "{}", m.status);
    m.act(Action::Turn { encoder: 0, steps: 10 });
    run_cmd(&mut m, Cmd::Revert);
    assert_eq!(m.sound().params[0], edited, "revert returns to the saved sound");
    assert!(tmp.files().iter().any(|f| f.starts_with("data/sounds/")), "{:?}", tmp.files());
}

#[test]
fn every_command_is_in_a_menu_sheet_with_a_way_to_do_it() {
    let tmp = TempDir::new("menu");
    let mut m = model(&tmp);
    let mut seen = Vec::new();
    let mut look = |m: &Model| {
        for (cmd, row) in menu_entries(m) {
            if row.heading {
                continue;
            }
            assert!(!row.detail.is_empty(), "{} has no key, button or touch named", row.label);
            seen.push(cmd);
        }
    };
    for mode in Mode::ALL {
        press(&mut m, Control::Mode(mode));
        look(&m);
    }
    look(&with_engine(&TempDir::new("menu-input"), &FakeHost::default(), reel_dsp::Kind::Vocoder).model);
    for cmd in Cmd::all() {
        assert!(seen.contains(&cmd), "{cmd:?} is in no MENU sheet");
    }
}

#[test]
fn every_menu_task_runs_and_leaves_a_status() {
    for cmd in Cmd::all() {
        let tmp = TempDir::new("run");
        let mut m = model(&tmp);
        m.status.clear();
        run_cmd(&mut m, cmd);
        assert!(!m.status.is_empty() || m.overlay.is_some() || m.help, "{cmd:?} said nothing");
    }
}

#[test]
fn menu_rows_fit_and_are_tall_enough_at_every_size() {
    let tmp = TempDir::new("menufit");
    let host = FakeHost::with(lists());
    for mode in [Mode::Synth, Mode::Tape] {
        for (name, size) in SIZES {
            let mut p = open(&tmp, &host);
            press(&mut p.model, Control::Mode(mode));
            press(&mut p.model, Control::Menu);
            let rows = View::of(&p.model).list.unwrap().rows.len();
            for i in 0..rows {
                if let Some(Overlay::Menu { sel }) = &mut p.model.overlay {
                    *sel = i;
                }
                let (texts, l) = shot(&mut p, size, vec![], None, "");
                assert_fits(&texts, &format!("MENU row {i} at {name}"));
                assert!(l.row_height() >= MIN_TARGET);
            }
        }
    }
    let _ = Layout::new;
}

#[test]
fn the_play_mode_row_changes_play_mode_glide_bend_and_volume() {
    let tmp = TempDir::new("play");
    let host = FakeHost::with(lists());
    let mut m = open(&tmp, &host).model;
    press(&mut m, Control::T(1));
    press(&mut m, Control::Shift);
    let before = m.sound().play;
    m.act(Action::Turn { encoder: 0, steps: 1 });
    assert_eq!(View::of(&m).encoders[0].value, "mono");
    m.act(Action::Turn { encoder: 1, steps: 20 });
    m.act(Action::Turn { encoder: 2, steps: 3 });
    m.act(Action::Turn { encoder: 3, steps: -10 });
    let after = m.sound().play;
    assert_ne!(after.mode, before.mode);
    assert!(
        after.portamento > before.portamento && after.bend_range > before.bend_range && after.volume < before.volume
    );
    let last = host.0.borrow().sent.iter().rev().find_map(|c| match c {
        reel_core::Command::Sound(v) => Some(v.play),
        _ => None,
    });
    assert_eq!(last, Some(after), "the instrument gets the new play settings");
    assert!(m.shift_latched, "turning keeps the play-mode row");
}

#[test]
fn the_sound_chooser_loads_a_whole_sound_into_the_key() {
    let tmp = TempDir::new("chooser");
    let mut m = model(&tmp);
    press(&mut m, Control::Shift);
    press(&mut m, Control::Sound(0));
    assert!(matches!(m.overlay, Some(Overlay::Choose { what: Chooser::Sound { slot: 0 }, .. })));
    let rows = |m: &Model| View::of(m).list.unwrap().rows;
    m.act(Action::Turn { encoder: 0, steps: -50 });
    while !rows(&m)[0].detail.starts_with("String") {
        m.act(Action::Turn { encoder: 0, steps: 1 });
    }
    let i = rows(&m).iter().position(|r| r.label == "bright pluck").unwrap();
    m.act(Action::Row(reel_app::panel::RowAction::Tap(i)));
    assert_eq!(m.sound().name, "soft sine", "the first tap only highlights");
    m.act(Action::Row(reel_app::panel::RowAction::Tap(i)));
    assert!(m.overlay.is_none());
    assert_eq!(m.sound().name, "bright pluck");
    assert_eq!(m.sound().engine, reel_dsp::Kind::String, "engine, envelope and all come with it");
    assert_eq!(m.bank().selected(), 0);
}
