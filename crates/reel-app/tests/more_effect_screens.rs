//! The screens of the plate, the dual filter, the voice codec, the sideband delay, the phaser and
//! the bit reducer, on a sound and as the master effect.

#![cfg(not(feature = "release"))]

mod common;
mod effect_screens;
use common::*;
use effect_screens::*;
use reel_app::host::FakeHost;
use reel_app::panel::Action;
use reel_core::EffectKind;

fn on_both(kind: EffectKind, names: [&str; 4]) {
    for on in [On::Sound, On::Master] {
        each_encoder_moves_its_colour(on, kind, names);
    }
}

#[test]
fn the_feedback_plate_screen_moves_two_sides_a_stack_and_a_mix_meter() {
    on_both(EffectKind::FeedbackPlate, ["x size", "y size", "z feedback", "mix"]);
}

#[test]
fn the_dual_filter_screen_moves_two_edges_their_peaks_and_a_lifted_band() {
    on_both(EffectKind::DualFilter, ["low", "follow", "feedback", "high"]);
}

#[test]
fn the_voice_codec_screen_moves_a_band_a_wave_its_symbols_and_the_data() {
    on_both(EffectKind::VoiceCodec, ["tone", "codec", "baud", "telemetry"]);
}

#[test]
fn the_sideband_delay_screen_moves_a_climb_its_repeats_and_their_direction() {
    on_both(EffectKind::SidebandDelay, ["frequency", "delay", "feedback", "sideband"]);
}

#[test]
fn the_phaser_screen_moves_its_notches_their_peaks_a_wave_and_a_swing() {
    on_both(EffectKind::Phaser, ["frequency", "feedback", "speed", "depth"]);
}

#[test]
fn the_bit_reducer_screen_moves_its_samples_bits_converter_and_mix_meter() {
    on_both(EffectKind::BitReducer, ["rate", "bits", "model", "mix"]);
}

#[test]
fn the_bit_reducer_steps_whole_bits_and_named_converters_on_both_pages() {
    for on in [On::Sound, On::Master] {
        let tmp = TempDir::new("reducer-steps");
        let host = FakeHost::default();
        let mut p = open(&tmp, &host);
        choose_on(&mut p, on, EffectKind::BitReducer);
        let mut walk = |encoder: usize, name: &str| -> Vec<String> {
            p.model.act(Action::Turn { encoder, steps: -20 });
            let mut seen = Vec::new();
            loop {
                let (texts, _) = shot(&mut p, SIZES[1].1, vec![], None, "");
                let label = texts.iter().rfind(|t| t.text.starts_with(&format!("{name} "))).unwrap();
                seen.push(label.text[name.len() + 1..].to_string());
                let value = effect(&p, on).params[encoder];
                p.model.act(Action::Turn { encoder, steps: 1 });
                if effect(&p, on).params[encoder] == value {
                    return seen;
                }
            }
        };
        assert_eq!(walk(1, "bits"), (1..=16).map(|b| b.to_string()).collect::<Vec<_>>(), "{on:?}");
        assert_eq!(walk(2, "model"), ["plain", "smooth", "curved", "wrapped"], "{on:?}");
    }
}

#[test]
fn every_master_effect_title_fits_beside_no_output_on_or_off() {
    let tmp = TempDir::new("master-titles");
    let host = FakeHost::default();
    let mut p = open(&tmp, &host);
    for kind in EffectKind::ALL {
        for on in [true, false] {
            p.model.mixer.mix.fx = reel_core::Module { on, ..reel_core::Module::off(kind) };
            p.model.mode = reel_app::panel::Mode::Mixer;
            p.model.pages[reel_app::panel::Mode::Mixer.index()] = 2;
            for (name, size) in SIZES {
                let (texts, _) = shot(&mut p, size, vec![], None, "");
                assert!(texts.iter().any(|t| t.text.starts_with("Master ")), "{name}: the title says it is the master");
                assert!(texts.iter().any(|t| t.text == "no output"));
                assert_fits(&texts, &format!("master {} at {name}", kind.id()));
            }
        }
    }
}
