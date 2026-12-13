mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::Control;
use reel_core::{EffectKind, ModKind};
use reel_dsp::analysis::{db, rms};

const RATE: usize = 48_000;

fn left(x: &[f32]) -> Vec<f32> {
    x.chunks(2).map(|f| f[0]).collect()
}

/// Holds the first key for `hold` seconds, lets go, and returns what was heard: the held part
/// and the `tail` seconds after.
fn hear(w: &mut Walk, name: &str, hold: f32, tail: f32) -> (Vec<f32>, Vec<f32>) {
    let at = w.layout.keys()[0].1.center();
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    w.host.render(RATE / 10);
    let hint = if w.p.model.played { "C4" } else { "keyboard strip" };
    w.step(&format!("{name}-hold-a-key"), hint, Press::Events(vec![egui::Event::PointerMoved(at), button(true)]));
    let held = left(&w.host.render((hold * RATE as f32) as usize));
    w.step(&format!("{name}-let-go"), "", Press::Events(vec![button(false)]));
    let after = left(&w.host.render((tail * RATE as f32) as usize));
    (held, after)
}

fn level(x: &[f32], from: f32, to: f32) -> f64 {
    db(rms(&x[(from * RATE as f32) as usize..(to * RATE as f32) as usize]))
}

/// The ratio of the quietest to the loudest 10 ms of `x`.
fn swing(x: &[f32]) -> f64 {
    let lv: Vec<f64> = x.chunks(RATE / 100).map(rms).collect();
    let (lo, hi) = lv.iter().fold((f64::MAX, 0.0f64), |(a, b), v| (a.min(*v), b.max(*v)));
    lo / hi
}

#[test]
fn add_an_effect_and_a_modulator_and_hear_them() {
    let mut w = Walk::new("walk-effects", FakeHost::with(lists()));
    assert!(w.p.model.audio.is_ok());

    let (dry_held, dry_tail) = hear(&mut w, "dry", 0.3, 1.5);
    assert!(level(&dry_held, 0.1, 0.3) > -40.0, "the note is heard");
    let dry_echo = level(&dry_tail, 0.6, 1.2);

    w.step("open-menu", "MENU", Press::Control(Control::Menu));
    while !w.shows("Choose the effect") {
        let at = w.layout.sheet.center();
        w.step("scroll-menu", "MENU", Press::Events(drag(at, 160.0)));
        assert!(w.n < 12, "scrolling the MENU never reaches the effect rows");
    }
    w.step("effect-chooser", "Choose the effect", Press::Row("Choose the effect"));
    w.step("highlight-delay", "Tap a row twice", Press::Row("Delay"));
    assert!(w.p.model.overlay.is_some(), "the first tap on the marked row only highlights it");
    w.step("choose-delay", "Tap a row twice", Press::Row("Delay"));
    assert!(w.p.model.overlay.is_none());
    assert_eq!(w.p.model.page(), 2, "choosing an effect shows its screen");
    assert_eq!(w.p.model.sound().effect.kind, EffectKind::Delay);
    assert!(w.p.model.sound().effect.on, "choosing an effect switches it on");

    let (_, wet_tail) = hear(&mut w, "delay", 0.3, 1.5);
    let wet_echo = level(&wet_tail, 0.6, 1.2);
    assert!(wet_echo > dry_echo + 30.0, "echoes after the key is let go: dry {dry_echo:.1} dB, wet {wet_echo:.1} dB");

    w.step("more-feedback", "feedback", Press::Encoder(2, 4));
    assert!(w.p.model.status.contains("feedback"), "{}", w.p.model.status);
    w.step(
        "sync-to-tempo",
        "Tap the blue encoder to follow the tempo",
        Press::Events(click(w.layout.encoders[0].center())),
    );
    assert!(w.p.model.status.contains("follows the tempo"), "{}", w.p.model.status);
    assert!(w.coach().contains("for free time"), "the coach offers the way back: {}", w.coach());

    w.step("open-modulator", "T4", Press::Control(Control::T(3)));
    assert_eq!(w.p.model.sound().modulator.kind, ModKind::Value);
    w.step("shift", "SHIFT then T4", Press::Control(Control::Shift));
    w.step("modulator-chooser", "T4", Press::Control(Control::T(3)));
    w.step("highlight-tremolo", "Tap a row twice", Press::Row("Tremolo"));
    w.step("choose-tremolo", "Tap a row twice", Press::Row("Tremolo"));
    let s = w.p.model.sound();
    assert_eq!(s.modulator.kind, ModKind::Tremolo);
    assert!(s.modulator.on, "choosing a modulator switches it on");
    assert!(w.p.model.overlay.is_none());

    let (held, _) = hear(&mut w, "tremolo", 1.5, 0.2);
    let r = swing(&held[RATE / 5..]);
    assert!(r < 0.5, "the level swings while the key is held: quietest / loudest {r:.2}");
    w.step("speed-up", "blue encoder", Press::Encoder(0, 3));
    assert!(w.p.model.status.contains("Hz"), "{}", w.p.model.status);

    w.step("tremolo-off", "T4", Press::Control(Control::T(3)));
    assert!(!w.p.model.sound().modulator.on);
    w.step("back-to-effect", "T3", Press::Control(Control::T(2)));
    w.step("delay-off", "T3 again", Press::Control(Control::T(2)));
    assert!(!w.p.model.sound().effect.on);
    let (held, _) = hear(&mut w, "all-off", 1.0, 0.2);
    let off = swing(&held[RATE / 5..]);
    assert!(off > 0.8, "off is steady again: {off:.2} (on {r:.2})");
    w.finish();
}
