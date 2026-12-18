//! The hardware guide's tempo and sync pages press by press, through the window in the hardware
//! layout.

mod common;
mod glue;

use glue::*;
use reel_app::panel::{Control, Mode, Sync};
use reel_core::click_sync::PULSE_LEVEL;

fn tempo_screen(tag: &str) -> Glue {
    let mut g = Glue::new(tag);
    g.press(Control::Mode(Mode::Tape));
    g.press(Control::Tempo);
    g
}

fn sync(g: &Glue) -> Sync {
    g.app.panel.model.tempo.sync
}

fn tap(g: &mut Glue, encoder: usize) {
    let at = g.encoder(encoder);
    g.click(at);
}

fn speed(g: &Glue) -> f64 {
    reel_app::host::Host::tape(&g.host).unwrap().status.speed()
}

fn clocks(g: &mut Glue, n: usize) {
    for _ in 0..n {
        g.host.midi_in(reel_audio::MidiEvent::Clock);
        g.idle(1);
    }
}

#[test]
fn tempo_ochre_goes_through_the_four_sync_modes() {
    let mut g = tempo_screen("gt-modes");
    let mut seen = vec![sync(&g)];
    for _ in 0..2 {
        g.turn_drag(1, 1);
        seen.push(sync(&g));
    }
    g.turn_drag(1, 1);
    tap(&mut g, 1);
    seen.push(sync(&g));
    assert_eq!(seen, Sync::ALL);
}

#[test]
fn tempo_gray_sets_the_tape_speed_and_the_link_ties_the_bpm_to_it() {
    let mut g = tempo_screen("gt-speed");
    g.turn_drag(2, 10);
    let set = speed(&g);
    let bpm = |g: &Glue| g.app.panel.model.seq.shared.as_ref().unwrap().bpm();
    assert!(set > 1.0, "{}", g.status());
    assert_eq!(bpm(&g), 120.0);
    g.turn_drag(1, 1);
    g.idle(4);
    assert!((bpm(&g) - 120.0 * set).abs() < 1e-6, "{}", bpm(&g));
}

#[test]
fn tempo_the_arrows_nudge_the_beat() {
    let mut g = tempo_screen("gt-nudge");
    g.press(Control::Play);
    g.press(Control::OctaveUp);
    assert!(g.status().contains("ahead") && g.status().contains("still 120.0 BPM"), "{}", g.status());
    g.press(Control::OctaveDown);
    assert!(g.status().contains("back"), "{}", g.status());
}

#[test]
fn tempo_shift_and_ochre_double_the_pulse_of_a_split_output() {
    let mut g = tempo_screen("gt-click");
    g.turn_drag(1, 3);
    tap(&mut g, 1);
    assert_eq!(sync(&g), Sync::Click, "{}", g.status());
    let count = |g: &mut Glue| {
        g.press(Control::Play);
        let both = g.listen(1.0);
        g.press(Control::Stop);
        g.seconds(0.3);
        both.windows(2).filter(|w| w[0] != PULSE_LEVEL / 2.0 && w[1] == PULSE_LEVEL / 2.0).count()
    };
    let eighths = count(&mut g);
    g.press(Control::Shift);
    g.turn_drag(1, 1);
    if g.app.panel.model.shift() {
        g.press(Control::Shift);
    }
    assert!(g.app.panel.model.tempo.sixteenths, "{}", g.status());
    let sixteenths = count(&mut g);
    assert!((3..=5).contains(&eighths) && (7..=9).contains(&sixteenths), "{eighths} then {sixteenths}");
}

#[test]
fn tempo_midi_sync_follows_the_clock_and_takes_the_tape_with_it_when_linked() {
    let mut g = tempo_screen("gt-midi");
    g.app.panel.model.settings.set("midi.input", Some("fake-midi-1"));
    reel_app::panel::settings_page::apply_midi(&mut g.app.panel.model);
    g.turn_drag(1, 2);
    assert_eq!(sync(&g), Sync::Midi);
    g.press(Control::Play);
    clocks(&mut g, 200);
    assert_eq!(speed(&g), 1.0);
    let clock = g.app.panel.model.seq.shared.as_ref().unwrap().bpm();
    assert!((clock - 120.0).abs() > 5.0, "the tempo is the clock's: {clock}");
    tap(&mut g, 2);
    clocks(&mut g, 600);
    assert!((speed(&g) - clock / 120.0).abs() < 0.03, "{} at {clock} BPM", speed(&g));
}
