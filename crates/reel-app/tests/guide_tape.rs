//! The tape chapter of the hardware's guide, press by press, through the window in the
//! hardware layout. Each test is one procedure as the guide words it; PARITY.md names them.

mod common;
mod glue;

use glue::*;
use reel_app::panel::{Control, Mode, tape};

fn g(tag: &str) -> Glue {
    let mut g = Glue::new(tag);
    g.press(Control::Mode(Mode::Tape));
    g
}

/// A take of `secs` on the current track, from the head, the tape stopped after it.
fn take(g: &mut Glue, secs: f64) {
    g.press(Control::Rec);
    g.press(Control::Play);
    g.seconds(2.2);
    let at = g.key_at(0);
    g.mouse_down(at);
    g.seconds(secs);
    g.mouse_up(at);
    g.press(Control::Stop);
    g.seconds(0.3);
}

fn head(g: &Glue) -> f64 {
    g.app.panel.model.tape.live.head
}

fn shifted(g: &mut Glue, c: Control) {
    g.press(Control::Shift);
    g.press(c);
}

#[test]
fn tape_t_keys_pick_the_track() {
    let mut g = g("gt-tracks");
    for t in [2, 0, 3] {
        g.press(Control::T(t));
        assert_eq!(tape::track(&g.app.panel.model), t);
    }
    g.press(Control::Rec);
    assert_eq!(g.app.panel.model.tape.live.armed.map(|a| a.0), Some(3), "REC arms the track picked");
}

#[test]
fn tape_orange_sets_the_record_level() {
    let mut g = g("gt-level");
    let before = g.app.panel.model.tape.level;
    g.turn_drag(3, -10);
    let after = g.app.panel.model.tape.level;
    assert!(after != before, "{before} {after}");
}

#[test]
fn tape_blue_scrubs_and_with_shift_slides_the_take() {
    let mut g = g("gt-blue");
    g.turn_drag(0, 8);
    g.seconds(0.4);
    assert!(head(&g) != 0.0, "blue moves the tape");
    g.press(Control::Stop);
    g.press(Control::OctaveDown);
    take(&mut g, 0.6);
    g.press(Control::Stop);
    g.press(Control::OctaveDown);
    g.seconds(0.2);
    let start = g.app.panel.model.tape.tape.tracks[0].takes[0].start;
    g.press(Control::Shift);
    g.turn_drag(0, 6);
    let moved = g.app.panel.model.tape.tape.tracks[0].takes[0].start;
    assert!(moved != start, "SHIFT and blue slide the take: {}", g.status());
}

#[test]
fn tape_ochre_moves_loop_out_and_with_shift_loop_in() {
    let mut g = g("gt-ochre");
    g.turn_drag(1, 10);
    g.seconds(0.1);
    let out = g.app.panel.model.tape.live.loop_out.expect("ochre sets the loop out point");
    assert!(out > 0, "{}", g.status());
    assert!(g.status().contains("loop out"), "{}", g.status());
    g.press(Control::Shift);
    g.turn_drag(1, 4);
    g.seconds(0.1);
    assert!(g.app.panel.model.tape.live.loop_in.is_some(), "SHIFT and ochre set the loop in point");
    assert!(!g.app.panel.model.tape.live.looping, "moving a point leaves the loop off");
    g.press(Control::Sound(2));
    g.seconds(0.1);
    assert!(g.app.panel.model.tape.live.looping, "key 3 turns the loop on");
}

#[test]
fn tape_gray_changes_the_speed_and_with_shift_steps_it() {
    let mut g = g("gt-gray");
    g.turn_drag(2, -6);
    let s = g.app.panel.model.tape.speed;
    assert!(s < 1.0, "{s}");
    g.press(Control::Shift);
    g.turn_drag(2, -1);
    assert!(g.app.panel.model.tape.speed < s, "SHIFT and gray step down");
}

#[test]
fn tape_rec_play_stop_record_play_and_stop() {
    let mut g = g("gt-transport");
    take(&mut g, 0.5);
    assert_eq!(g.app.panel.model.tape.tape.tracks[0].takes.len(), 1, "{}", g.status());
    g.press(Control::Stop);
    g.press(Control::OctaveDown);
    g.press(Control::Play);
    let heard = g.listen(0.5);
    assert!(rms(&heard) > 0.005, "PLAY plays it");
    g.press(Control::Stop);
    let at = head(&g);
    g.seconds(0.3);
    assert!((head(&g) - at).abs() < 1.0, "STOP stops");
}

#[test]
fn tape_arrows_rewind_and_wind_and_change_octaves_elsewhere() {
    let mut g = g("gt-arrows");
    g.press(Control::OctaveUp);
    g.seconds(0.5);
    let ahead = head(&g);
    assert!(ahead > 0.0, ">> winds forward");
    g.press(Control::OctaveUp);
    g.press(Control::OctaveDown);
    g.seconds(0.2);
    assert!(head(&g) < ahead, "<< rewinds");
    g.press(Control::OctaveDown);
    g.press(Control::Mode(Mode::Synth));
    g.press(Control::OctaveUp);
    assert_eq!(g.app.panel.model.octave, 1, "on the synth screen the arrows are octaves");
}

#[test]
fn tape_lift_drop_split_and_their_shift_presses() {
    let mut g = g("gt-edits");
    take(&mut g, 1.0);
    g.press(Control::Stop);
    g.press(Control::OctaveDown);
    g.seconds(0.1);
    g.turn_drag(0, 2);
    g.seconds(0.4);
    g.press(Control::Split);
    let takes = |g: &Glue| g.app.panel.model.tape.tape.tracks[0].takes.len();
    assert_eq!(takes(&g), 2, "SPLIT cuts the take at the head: {}", g.status());
    shifted(&mut g, Control::Split);
    assert_eq!(takes(&g), 1, "SHIFT and SPLIT join: {}", g.status());
    g.press(Control::Lift);
    assert_eq!(takes(&g), 0, "LIFT takes it off: {}", g.status());
    g.press(Control::Drop);
    assert_eq!(takes(&g), 1, "DROP puts it at the head: {}", g.status());
    g.press(Control::T(1));
    take(&mut g, 0.4);
    g.press(Control::Stop);
    g.press(Control::OctaveDown);
    g.press(Control::Sound(0));
    g.press(Control::Stop);
    g.press(Control::OctaveUp);
    g.press(Control::Sound(1));
    g.press(Control::Sound(2));
    g.seconds(0.1);
    shifted(&mut g, Control::Lift);
    let all: usize = (0..4).map(|t| g.app.panel.model.tape.tape.tracks[t].takes.len()).sum();
    assert_eq!(all, 0, "SHIFT and LIFT lift every track within the loop: {}", g.status());
}

#[test]
fn tape_key_and_the_arrows_undo_and_redo() {
    let mut g = g("gt-undo");
    take(&mut g, 0.4);
    g.press(Control::Mode(Mode::Tape));
    g.press(Control::OctaveDown);
    assert!(g.app.panel.model.tape.tape.tracks[0].takes.is_empty(), "TAPE then << undoes: {}", g.status());
    g.press(Control::OctaveUp);
    assert_eq!(g.app.panel.model.tape.tape.tracks[0].takes.len(), 1, "then >> redoes: {}", g.status());
}

#[test]
fn tape_keys_1_2_3_and_5_loop_and_reverse() {
    let mut g = g("gt-tricks");
    take(&mut g, 2.0);
    g.press(Control::Stop);
    g.press(Control::OctaveDown);
    g.press(Control::Play);
    g.seconds(0.3);
    g.press(Control::Sound(0));
    g.seconds(0.6);
    g.press(Control::Sound(1));
    g.seconds(0.1);
    let l = g.app.panel.model.tape.live;
    assert!(l.loop_in.is_some() && l.loop_out.is_some(), "keys 1 and 2 set the loop points");
    g.press(Control::Sound(2));
    g.seconds(1.0);
    let l = g.app.panel.model.tape.live;
    assert!(l.looping && head(&g) >= l.loop_in.unwrap() as f64 - 1.0, "key 3 loops");
    g.press(Control::Sound(2));
    g.press(Control::Sound(4));
    let b = head(&g);
    g.seconds(0.3);
    assert!(head(&g) < b, "key 5 runs the tape backwards");
    g.press(Control::Sound(4));
    g.press(Control::Stop);
}

#[test]
fn tape_shift_and_rec_arm_then_play_counts_in() {
    let mut g = g("gt-arm");
    shifted(&mut g, Control::Rec);
    assert_eq!(g.app.panel.model.tape.live.armed, Some((0, false)), "{}", g.status());
    g.press(Control::Play);
    g.seconds(0.2);
    assert_eq!(g.app.panel.model.tape.live.recording, None, "a count-in first");
    g.seconds(2.2);
    assert_eq!(g.app.panel.model.tape.live.recording, Some(0));
    g.press(Control::Stop);
}

#[test]
fn tape_shift_and_play_plays_backwards() {
    let mut g = g("gt-reverse");
    take(&mut g, 1.0);
    shifted(&mut g, Control::Play);
    let a = head(&g);
    g.seconds(0.3);
    assert!(head(&g) < a, "{}", g.status());
    g.press(Control::Stop);
}

#[test]
fn tape_shift_and_a_mode_key_reverts_the_sound() {
    let mut g = Glue::new("gt-revert");
    let saved = g.app.panel.model.sound().clone();
    g.turn_drag(0, 12);
    assert_ne!(&saved, g.app.panel.model.sound());
    shifted(&mut g, Control::Mode(Mode::Synth));
    assert_eq!(&saved, g.app.panel.model.sound(), "{}", g.status());
}

#[test]
fn tape_shift_and_tape_open_the_tapes() {
    let mut g = g("gt-browser");
    shifted(&mut g, Control::Mode(Mode::Tape));
    assert!(g.status().starts_with("Tapes"), "{}", g.status());
}

fn lit(g: &Glue, key: usize) -> reel_app::panel::Light {
    g.view().light(Control::Sound(key))
}

#[test]
fn tape_key_6_chops_while_held() {
    let mut g = g("gt-chop");
    take(&mut g, 1.5);
    g.press(Control::OctaveDown);
    g.seconds(0.1);
    g.press(Control::Play);
    g.seconds(0.2);
    let at = g.control(Control::Sound(5));
    g.mouse_down(at);
    g.seconds(0.6);
    assert!(g.app.panel.model.tape.live.chop, "{}", g.status());
    g.mouse_up(at);
    g.seconds(0.1);
    assert!(!g.app.panel.model.tape.live.chop, "let go, the tape is heard again");
}

#[test]
fn tape_keys_7_and_8_memorize_encoders_turned_while_held() {
    let mut g = g("gt-memories");
    for (key, steps) in [(6, -12), (7, 12)] {
        g.press(Control::Sound(key));
        g.turn_drag(2, steps);
        g.press(Control::Sound(key));
        assert_eq!(g.app.panel.model.tape.speed, 1.0, "{}", g.status());
        assert!(g.view().banner.is_none(), "no value that is no longer heard stays up");
    }
    let at = g.control(Control::Sound(6));
    g.mouse_down(at);
    g.seconds(0.5);
    let shown = g.view().encoders[2].value.clone();
    assert_eq!(shown, "84%", "held, memory 1 is back");
    g.mouse_up(at);
    assert_eq!(g.view().encoders[2].value, "100%");
    assert_eq!(lit(&g, 6), reel_app::panel::Light::Off);
}

#[test]
fn tape_shift_and_stop_step_the_grid_and_shift_and_the_arrows_jump_on_it() {
    let mut g = g("gt-grid");
    let bar = 2.0 * reel_tape::RATE as f64;
    shifted(&mut g, Control::OctaveUp);
    g.seconds(0.1);
    assert_eq!(head(&g), bar, "{}", g.status());
    for word in ["1/2", "1/4", "1/8"] {
        shifted(&mut g, Control::Stop);
        assert!(g.status().contains(word), "{}", g.status());
    }
    shifted(&mut g, Control::OctaveUp);
    g.seconds(0.1);
    assert_eq!(head(&g), bar * 1.125);
    shifted(&mut g, Control::OctaveDown);
    g.seconds(0.1);
    assert_eq!(head(&g), bar);
    shifted(&mut g, Control::Stop);
    assert!(g.status().contains("1 bar"), "{}", g.status());
}

#[test]
fn tape_shift_and_drop_merge_onto_one_track() {
    let mut g = g("gt-merge");
    for t in [0, 1] {
        g.press(Control::T(t));
        g.press(Control::Stop);
        g.press(Control::OctaveDown);
        g.seconds(0.1);
        take(&mut g, 0.5);
    }
    g.press(Control::Stop);
    g.press(Control::OctaveDown);
    g.seconds(0.1);
    shifted(&mut g, Control::Lift);
    shifted(&mut g, Control::Drop);
    let tracks = &g.app.panel.model.tape.tape.tracks;
    assert_eq!((tracks[0].takes.len(), tracks[1].takes.len()), (0, 1), "{}", g.status());
}

/// The output key, then T4 records, T2 completes, T3 turns to the other side and T1 plays.
#[cfg(not(feature = "release"))]
#[test]
fn output_t_keys_record_complete_switch_sides_and_play() {
    let mut g = g("gt-output");
    for side in [0, 1] {
        g.press(Control::Output);
        if side == 1 {
            g.press(Control::T(2));
        }
        assert_eq!(g.app.panel.model.mixdown.slot, side);
        g.press(Control::T(3));
        assert!(g.app.panel.model.mixdown.recording, "{}", g.status());
        g.press(Control::Play);
        g.seconds(0.4);
        g.press(Control::Output);
        g.press(Control::T(1));
        g.seconds(0.3);
        assert!(g.status().contains("stored"), "{}", g.status());
        let close = g.layout().sheet_close.center();
        g.click(close);
        g.press(Control::Stop);
    }
    g.press(Control::Output);
    g.press(Control::T(0));
    g.seconds(0.1);
    assert!(g.app.panel.model.mixdown.playing, "{}", g.status());
}

/// A memory holding a value of every kind, and both at once, at each window size.
#[test]
fn a_full_memory_fits_every_window() {
    let all = |v: &str| {
        let tracks = (1..=4).flat_map(|t| [format!("track{t}.level:8{v}"), format!("track{t}.pan:-0.{v}")]);
        let rest = ["eq.low", "eq.mid", "eq.high", "eq.amount", "out.drive", "out.release", "tape.level"];
        let rest = rest.iter().map(|id| format!("{id}:0.{v}"));
        let outs = ["out.left:80", "out.right:80", "tape.speed:0.73"].map(String::from);
        tracks.chain(rest).chain(outs).collect::<Vec<_>>().join(" ")
    };
    let mut g = g("gt-full-memory");
    let m = &mut g.app.panel.model;
    m.settings.set("memory.1", Some(&all("7")));
    m.settings.set("memory.2", Some(&all("3")));
    m.memories = reel_app::panel::memories::Memories::from_settings(&m.settings);
    assert_eq!(m.memories.kept[0].values.len(), 18);
    for (key, name) in [(6, "memory-full"), (7, "memories-both")] {
        g.press(Control::Sound(key));
        let title = g.view().banner.unwrap().title;
        assert!(title.contains("speed") && title.contains("and 15 more"), "{title}");
        for (w, h) in [(1280, 800), (800, 480), (400, 800)] {
            g.picture([w as f32, h as f32], "tape-keys", &format!("{name}-{w}x{h}"));
        }
        g.idle(1);
    }
}
