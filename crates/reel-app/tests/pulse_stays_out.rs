//! Whatever keeps the sound (a mixdown, a track resampled from the output, a WAV export, the
//! samplers' recording of the main out, a take) holds the same samples with click sync on as
//! without it, while the output itself is split; and the same again however many channels go out,
//! while the tracks are on pairs of their own.

mod bench;
mod common;
use bench::*;
use common::device;
use reel_app::panel::mixdown::{self, Item};
use reel_app::panel::{Action, Source};
use reel_app::panel::{Cmd, Control, Mode, Sync, export, run_cmd};
use reel_app::panel::{outs, settings_page};
use reel_core::outs::Layout;

const LEVEL: f32 = reel_core::click_sync::PULSE_LEVEL;

fn turn(b: &mut Bench, encoder: usize, steps: i32) {
    b.m.act(Action::Turn { encoder, steps });
}

/// A tape with something on every track, and the tempo tied to the tape either way, so the only
/// difference is the split.
fn prepared(tag: &str, click: bool) -> Bench {
    prepared_on(tape_bench(tag), click)
}

/// As without click sync, with `layout` chosen on an output of ten channels.
fn laid_out(tag: &str, layout: Layout) -> Bench {
    let mut b = tape_bench(tag);
    b.host.0.borrow_mut().lists.outputs.push(device("fake:desk", "Ten-out interface", "", 10));
    for (k, v) in [
        ("output.device", "fake:desk"),
        ("output.channels_on", "fake:desk"),
        ("output.channels", &layout.channels().to_string()),
    ] {
        b.m.settings.set(k, Some(v));
    }
    settings_page::apply_output(&mut b.m);
    b.pull(0.05);
    assert_eq!(outs::laid(&b.m), layout, "{}", b.m.status);
    prepared_on(b, false)
}

fn prepared_on(mut b: Bench, click: bool) -> Bench {
    for t in 0..4 {
        b.press(Control::ToStart);
        b.pull(0.05);
        b.record(t, 0.5 + 0.1 * t as f64);
    }
    b.press(Control::ToStart);
    b.pull(0.05);
    b.press(Control::Tempo);
    turn(&mut b, 1, if click { 3 } else { 1 });
    if click {
        b.press(Control::Encoder(1));
    }
    assert_eq!(b.m.tempo.sync, if click { Sync::Click } else { Sync::Beat }, "{}", b.m.status);
    b.press(Control::Back);
    b.press(Control::Mode(Mode::Tape));
    b.pull(0.1);
    b
}

fn pulses(out: &[[f32; 2]]) -> usize {
    out.windows(2).filter(|w| w[0][0] != LEVEL && w[1][0] == LEVEL).count()
}

/// Runs `take` without and with click sync: what it keeps must be the same and not silent, and
/// the output it returns must have carried pulses only with it.
fn same<T: PartialEq>(tag: &str, take: impl Fn(&mut Bench) -> (Vec<[f32; 2]>, T)) -> T {
    let mut plain = prepared(&format!("{tag}-whole"), false);
    let (heard, kept) = take(&mut plain);
    assert_eq!(pulses(&heard), 0);
    let mut split = prepared(&format!("{tag}-split"), true);
    let (heard, with) = take(&mut split);
    assert!(pulses(&heard) >= 2, "{tag}: the output was split while it was kept");
    assert!(kept == with, "{tag}: click sync changed what was kept");
    kept
}

/// Runs `take` with two channels out, eight and ten: what it keeps must be the same, and not
/// what went out.
fn unchanged<T: PartialEq>(tag: &str, take: impl Fn(&mut Bench) -> (Vec<[f32; 2]>, T)) {
    let (main, kept) = take(&mut prepared(&format!("{tag}-2"), false));
    for layout in [Layout::Tracks, Layout::MainAndTracks] {
        let (heard, with) = take(&mut laid_out(&format!("{tag}-{}", layout.channels()), layout));
        assert_eq!(heard == main, layout == Layout::MainAndTracks, "{tag}: the first pair with {layout:?}");
        assert!(kept == with, "{tag}: {layout:?} changed what was kept");
    }
}

fn record_mixdown(b: &mut Bench) -> Vec<[f32; 2]> {
    mixdown::open(&mut b.m);
    mixdown::run(&mut b.m, Item::Record);
    b.press(Control::Play);
    let heard = b.pull(1.0);
    mixdown::run(&mut b.m, Item::Stop);
    b.settle();
    assert!(b.m.status.contains("stored"), "{}", b.m.status);
    heard
}

fn loud(wav: &[u8]) -> bool {
    wav[44..].iter().any(|x| *x != 0)
}

fn mixdown_kept(b: &mut Bench) -> (Vec<[f32; 2]>, Vec<u8>) {
    let heard = record_mixdown(b);
    (heard, std::fs::read(mixdown::path(&b.m, 0).unwrap()).unwrap())
}

fn export_kept(b: &mut Bench) -> (Vec<[f32; 2]>, Vec<Vec<u8>>) {
    let heard = record_mixdown(b);
    let folder = b.tmp.0.join("exports");
    std::fs::create_dir_all(&folder).unwrap();
    let mut files = Vec::new();
    for what in [export::What::Mixdown(mixdown::path(&b.m, 0).unwrap()), export::What::Bounce, export::What::Tracks] {
        export::open(&mut b.m, what);
        b.m.export.as_mut().unwrap().folder = folder.clone();
        export::run(&mut b.m, export::Item::Here);
        let done = b.m.export.as_ref().unwrap().done.clone();
        assert!(!done.is_empty(), "{}", b.m.status);
        files.extend(done.iter().map(|p| std::fs::read(p).unwrap()));
    }
    (heard, files)
}

fn resample_kept(b: &mut Bench) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
    b.press(Control::T(3));
    run_cmd(&mut b.m, Cmd::Resample);
    b.pull(0.02);
    b.press(Control::Play);
    let heard = b.pull(1.0);
    b.press(Control::Stop);
    b.settle();
    assert!(b.m.status.contains("Resampled"), "{}", b.m.status);
    let (from, to) = b.takes(3)[0];
    (heard, (from..to).map(|p| b.m.tape.tape.frame_at(3, p)).collect::<Vec<_>>())
}

fn take_kept(b: &mut Bench) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
    b.press(Control::T(2));
    b.press(Control::Rec);
    b.pull(0.02);
    b.press(Control::Play);
    b.note(true);
    let heard = b.pull(1.0);
    b.note(false);
    b.press(Control::Stop);
    b.settle();
    (heard, (0..40_000).map(|p| b.m.tape.tape.frame_at(2, p)).collect::<Vec<_>>())
}

fn sampler_kept(b: &mut Bench) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
    b.press(Control::Mode(Mode::Drum));
    b.press(Control::Sample);
    assert!(b.m.sampling.is_some(), "{}", b.m.status);
    for _ in 0..4 {
        if b.m.sampling.as_ref().unwrap().source == 1 {
            break;
        }
        turn(b, 0, 1);
    }
    assert_eq!(b.m.sampling.as_ref().unwrap().source, 1, "{}", b.m.status);
    b.press(Control::Play);
    b.m.act(Action::KeyDown { key: 0, source: Source::Mouse, position: None });
    let heard = b.pull(1.0);
    b.m.act(Action::KeyUp { source: Source::Mouse });
    b.pull(0.1);
    let sample = b.host.sample().expect("a recording reached the sampler");
    (heard, sample.frames.clone())
}

#[test]
fn mixdowns_exports_resampling_takes_and_the_sampler_keep_the_same_however_many_channels_go_out() {
    unchanged("outs-mixdown", mixdown_kept);
    unchanged("outs-export", export_kept);
    unchanged("outs-resample", resample_kept);
    unchanged("outs-take", take_kept);
    unchanged("outs-sampler", sampler_kept);
}

#[test]
fn a_mixdown_holds_no_pulse_and_both_sides() {
    let kept = same("pulse-mixdown", mixdown_kept);
    assert!(loud(&kept));
}

#[test]
fn a_mixdown_file_exported_and_the_tape_bounced_hold_no_pulse() {
    let kept = same("pulse-export", export_kept);
    assert_eq!(kept.len(), 6, "a mixdown, the whole tape and four tracks");
    assert!(kept.iter().all(|f| loud(f)));
}

#[test]
fn a_track_resampled_from_the_output_holds_no_pulse() {
    let kept = same("pulse-resample", resample_kept);
    assert!(kept.len() > 30_000 && peak(&kept) > 0.01);
}

#[test]
fn a_take_played_on_the_keys_holds_no_pulse() {
    let kept = same("pulse-take", take_kept);
    assert!(peak(&kept) > 0.01);
}

#[test]
fn the_samplers_recording_of_the_main_out_holds_no_pulse() {
    let kept = same("pulse-sampler", sampler_kept);
    assert!(kept.len() > 30_000 && peak(&kept) > 0.01, "{}", kept.len());
}
