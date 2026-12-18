//! The dynamic low-pass's and the coil reverb's screens: each encoder moves the part of the
//! picture in its own colour, and every value is named and fits at the three window sizes.

#![cfg(not(feature = "release"))]

mod common;
use common::*;
mod effect_screens;
use effect_screens::*;
use reel_app::host::FakeHost;
use reel_app::panel::Action;
use reel_core::EffectKind;

#[test]
fn the_dynamic_low_pass_screen_moves_a_cutoff_an_opening_a_corner_and_a_wave() {
    let names = ["frequency", "punch", "rounds", "power"];
    each_encoder_moves_its_colour(On::Sound, EffectKind::DynamicLowPass, names);
}

#[test]
fn the_coil_reverb_screen_moves_a_bar_a_coil_a_tail_and_a_mix_meter() {
    let names = ["tone", "turns", "damping", "mix"];
    each_encoder_moves_its_colour(On::Sound, EffectKind::CoilReverb, names);
}

#[test]
fn every_frequency_is_named_on_one_line() {
    let tmp = TempDir::new("frequency-line");
    let host = FakeHost::default();
    let mut p = open(&tmp, &host);
    choose(&mut p, EffectKind::DynamicLowPass);
    p.model.act(Action::Turn { encoder: 0, steps: -200 });
    for _ in 0..=25 {
        for size in SIZES {
            let (texts, _) = shot(&mut p, size.1, vec![], None, "");
            let label = texts.iter().rfind(|t| t.text.starts_with("frequency ")).expect("the frequency is named");
            assert_eq!(label.rows, 1, "{}: {label:?}", size.0);
        }
        p.model.act(Action::Turn { encoder: 0, steps: 4 });
    }
}
