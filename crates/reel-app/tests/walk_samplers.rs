mod common;
use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Action, Control, Mode, Overlay};
use reel_dsp::analysis::{cents, peak_freq, rms};
use reel_dsp::sampler::{DrumSlice, SliceMode};
use reel_dsp::{Frame, Kind};

fn scroll_until(w: &mut Walk, text: &str) {
    let mut n = 0;
    while !w.shows(text) {
        n += 1;
        assert!(n < 10, "scrolling never shows {text:?}");
        let at = w.layout.sheet.center();
        w.step("scroll", "", Press::Events(drag(at, 160.0)));
    }
}

fn sine(freq: f32, seconds: f32, rate: u32) -> Vec<Frame> {
    (0..(seconds * rate as f32) as usize)
        .map(|i| {
            let x = 0.5 * (std::f32::consts::TAU * freq * i as f32 / rate as f32).sin();
            [x, x]
        })
        .collect()
}

fn key_centre(w: &Walk, semis: i32) -> egui::Pos2 {
    w.layout.keys().into_iter().find(|k| k.0 == semis).unwrap().1.center()
}

fn down(at: egui::Pos2) -> Vec<egui::Event> {
    click(at).into_iter().take(2).collect()
}

fn up(at: egui::Pos2) -> Vec<egui::Event> {
    click(at).into_iter().skip(2).collect()
}

fn left(x: &[f32]) -> Vec<f32> {
    x.chunks(2).map(|f| f[0]).collect()
}

/// Holds the key `semis` above the strip's first C for `frames` frames and returns what played.
fn hold(w: &mut Walk, name: &str, hint: &str, semis: i32, frames: usize) -> Vec<f32> {
    let at = key_centre(w, semis);
    w.step(&format!("{name}-down"), hint, Press::Events(down(at)));
    let out = left(&w.host.render(frames));
    w.step(&format!("{name}-up"), "", Press::Events(up(at)));
    out
}

fn tick(w: &mut Walk) {
    let now = w.p.model.now + 0.05;
    w.p.model.act(Action::Tick(now));
}

/// MENU, Settings, and the built-in microphone as the sound input, then back.
fn choose_microphone(w: &mut Walk) {
    w.step("open-menu", "MENU, then Settings", Press::Control(Control::Menu));
    scroll_until(w, "Settings: sound output");
    w.step("open-settings", "Settings", Press::Row("Settings"));
    scroll_until(w, "Built-in microphone");
    w.step("highlight-microphone", "Built-in microphone", Press::Row("Built-in microphone"));
    w.step("choose-microphone", "Built-in microphone", Press::Row("Built-in microphone"));
    assert_eq!(w.host.0.borrow().input_open.as_deref(), Some("fake:mic"), "{}", w.p.model.status);
    w.step("close-settings", "Close", Press::Control(Control::Menu));
    assert!(w.p.model.overlay.is_none());
}

#[test]
fn sample_a_sound_and_play_it_on_keys() {
    let host = FakeHost::with(lists());
    host.0.borrow_mut().input_script = sine(440.0, 3.0, 48_000);
    host.0.borrow_mut().input_rate = 48_000;
    let mut w = Walk::new("walk-sampler", host.clone());

    w.step("press-sample", "SAMPLE", Press::Control(Control::Sample));
    assert_eq!(w.p.model.sound().engine, Kind::Sampler, "SAMPLE makes the sound a sampler");
    assert!(w.coach().contains("No sound input is chosen"), "{}", w.coach());
    choose_microphone(&mut w);
    assert!(w.coach().contains("Hold a key to record"), "{}", w.coach());

    let key = key_centre(&w, 0);
    w.step("hold-to-record", "Hold a key", Press::Events(down(key)));
    assert!(w.p.model.status.contains("Recording"), "{}", w.p.model.status);
    assert!(host.sample().is_none(), "holding the key to record does not play the empty sampler");
    host.render(24_000);
    tick(&mut w);
    w.step("recording", "let go", Press::Events(vec![]));
    host.render(24_000);
    w.step("let-go", "let go", Press::Events(up(key)));
    assert!(w.p.model.status.contains("Recorded 1.00 s"), "{}", w.p.model.status);
    assert!(w.p.model.sampling.is_none(), "the sampling screen closes with the take");
    assert!(host.0.borrow().input_open.is_none(), "the input closes with it");
    let sample = host.sample().expect("the take reaches the sampler");
    assert_eq!(sample.len(), 48_000);
    assert!(w.tmp.files().iter().any(|f| f.contains("samples/") && f.ends_with(".wav")), "{:?}", w.tmp.files());

    let c4 = hold(&mut w, "play-c4", "C4", 0, 24_000);
    let f = peak_freq(&c4[4_000..20_000], 300.0, 600.0, 48_000.0);
    assert!(cents(f, 440.0).abs() < 2.0, "C4 plays the take as recorded: {f:.2} Hz");
    let g4 = hold(&mut w, "play-g4", "C4", 7, 24_000);
    let f = peak_freq(&g4[4_000..20_000], 500.0, 800.0, 48_000.0);
    assert!(cents(f, 440.0 * 2f64.powf(7.0 / 12.0)).abs() < 2.0, "G4 plays it a fifth up: {f:.2} Hz");

    assert!(w.coach().contains("tap it to zoom"), "{}", w.coach());
    w.step("zoom-start", "tap it to zoom", Press::Events(click(w.layout.encoders[0].center())));
    assert_eq!(w.p.model.zoom, Some(0));
    w.step("trim-start", "start", Press::Encoder(0, 5));
    let start = w.p.model.sound().params[0];
    assert!(start > 0.0 && start < 0.002, "zoomed in, turns move the start finely: {start}");
    w.step("zoom-out", "tap the encoder again", Press::Events(click(w.layout.encoders[0].center())));
    assert_eq!(w.p.model.zoom, None);
    w.finish();
}

/// Four hits at 44.1 kHz, each with its own shape.
fn kit() -> (Vec<Frame>, [usize; 4]) {
    let at = [2_000usize, 12_000, 22_000, 33_000];
    let mut take = vec![[0.0f32; 2]; 44_100];
    for (k, a) in at.iter().enumerate() {
        for i in 0..6_000 {
            let decay = (-(i as f32) / (300.0 + 400.0 * k as f32)).exp();
            let x = 0.8 * decay * ((i as f32) * (0.05 + 0.07 * k as f32) + 0.4).sin();
            take[a + i] = [x, -x * 0.5];
        }
    }
    (take, at)
}

/// The left channel of `x` from `a` to `b`.
fn part(x: &[Frame], a: usize, b: usize) -> Vec<f32> {
    x[a..b].iter().map(|f| f[0]).collect()
}

/// Asserts `heard` starts with `want` times one constant, then is silent.
fn exact(heard: &[f32], want: &[f32], what: &str) {
    let i = want.iter().enumerate().fold(0, |b, (i, x)| if x.abs() > want[b].abs() { i } else { b });
    let scale = heard[i] / want[i];
    assert!(scale > 0.1, "{what} plays: {scale}");
    for (n, (o, x)) in heard.iter().zip(want).enumerate() {
        assert!((o - x * scale).abs() < 1e-5, "{what}, frame {n}: {o} is not the recording times {scale} ({x})");
    }
    assert!(heard[want.len()..].iter().all(|x| x.abs() < 1e-6), "{what}: nothing after the slice's out point");
}

fn type_name(w: &mut Walk, word: &str) {
    for c in word.chars() {
        let label = if c == ' ' { "Space".to_string() } else { c.to_string() };
        let k = w.layout.type_keys(false).into_iter().find(|k| k.label == label).unwrap();
        w.step(&format!("type-{}", if c == ' ' { '_' } else { c }), &label, Press::Events(click(k.rect.center())));
    }
}

#[test]
fn make_a_drum_kit() {
    let host = FakeHost::with(lists());
    let (take, at) = kit();
    {
        let mut f = host.0.borrow_mut();
        f.rate = 44_100;
        f.input_rate = 44_100;
        f.input_script = take.clone();
    }
    let mut w = Walk::new("walk-drum-kit", host.clone());
    w.step("drum-mode", "DRUM", Press::Control(Control::Mode(Mode::Drum)));
    w.step("press-sample", "SAMPLE", Press::Control(Control::Sample));
    assert_eq!(w.p.model.sound().engine, Kind::Drums);
    assert_eq!(w.p.model.sound().name, "drum kit");
    choose_microphone(&mut w);
    w.step("threshold", "threshold", Press::Encoder(1, 10));
    assert!(w.p.model.status.contains("Threshold -49 dB"), "{}", w.p.model.status);
    w.step("gain", "gain", Press::Encoder(2, 5));
    assert!(w.p.model.status.contains("Gain +2 dB"), "{}", w.p.model.status);

    let key = key_centre(&w, 0);
    w.step("hold-to-record", "Hold a key", Press::Events(down(key)));
    assert!(w.coach().contains("Waiting for sound above the threshold"), "{}", w.coach());
    host.render(44_100);
    w.step("let-go", "let go", Press::Events(up(key)));
    assert!(w.p.model.status.contains("one hit per key, C4 to D#4"), "{}", w.p.model.status);
    let sample = host.sample().expect("the take reaches the drum sampler");
    let gain = 10f32.powf(1.8 / 20.0);
    assert_eq!(sample.len(), take.len() - at[0], "the take starts at the first sound above the threshold");
    for (n, (a, b)) in sample.frames.iter().zip(&take[at[0]..]).enumerate() {
        assert!((a[0] - b[0] * gain).abs() < 1e-6 && (a[1] - b[1] * gain).abs() < 1e-6, "frame {n}");
    }
    let rec = sample.frames.clone();
    let hits: Vec<usize> = at.iter().map(|a| a - at[0]).chain([rec.len()]).collect();
    let slices = w.p.model.sound().slices;
    for k in 0..4 {
        assert_eq!(slices[k].frames(rec.len()), (hits[k], hits[k + 1]), "hit {k} is on its own key");
    }
    assert!(!slices[4..].iter().any(|s| s.end > s.start));

    for (k, name) in ["C4", "C#4", "D4", "D#4"].into_iter().enumerate() {
        host.render(4_410);
        let hint = if k == 0 { "C4 to D#4" } else { "tap a key" };
        let len = hits[k + 1] - hits[k];
        let heard = hold(&mut w, &format!("play-{name}"), hint, k as i32, len + 2_000);
        exact(&heard, &part(&rec, hits[k], hits[k + 1]), name);
        assert!(w.coach().contains(&format!("Editing {name}")), "{}", w.coach());
    }

    w.step("pick-c#4", "tap a key", Press::Key(1));
    assert!(w.coach().contains("LIFT then DROP"), "{}", w.coach());
    w.step("lift", "LIFT", Press::Control(Control::Lift));
    assert!(w.p.model.status.contains("C#4 lifted"), "{}", w.p.model.status);
    w.step("pick-e4", "tap another key", Press::Key(4));
    assert_eq!(w.p.model.slice, 4);
    assert!(w.coach().contains("E4 has no slice: DROP puts the lifted one here"), "{}", w.coach());
    w.step("drop", "DROP", Press::Control(Control::Drop));
    assert_eq!(w.p.model.sound().slices[4], w.p.model.sound().slices[1], "the slice is copied");
    w.step("loop-it", "play mode", Press::Encoder(3, -1));
    let (two, five) = (w.p.model.sound().slices[1], w.p.model.sound().slices[4]);
    assert_eq!(five.mode, SliceMode::Loop, "{}", w.p.model.status);
    assert_eq!(DrumSlice { mode: SliceMode::Once, ..five }, two, "E4 is C#4's slice apart from its play mode");
    let len = hits[2] - hits[1];
    host.render(len + 1_000);
    let held = hold(&mut w, "hold-the-loop", "E4", 4, 3 * len);
    exact(&held[..len], &part(&rec, hits[1], hits[2]), "the loop's first pass");
    assert!(rms(&held[len + 100..len + 1_500]) > 0.05, "a looped slice starts again while held");
    assert!(rms(&held[2 * len + 100..2 * len + 1_500]) > 0.05, "and again");

    w.step("open-menu", "MENU", Press::Control(Control::Menu));
    scroll_until(&mut w, "Name and save this sound");
    w.step("name-and-save", "Name and save this sound", Press::Row("Name and save this sound"));
    for _ in 0.."drum kit".len() {
        let k = w.layout.type_keys(false).into_iter().find(|k| k.label == "Delete").unwrap();
        w.step("delete", "Delete", Press::Events(click(k.rect.center())));
    }
    type_name(&mut w, "kit one");
    let k = w.layout.type_keys(false).into_iter().find(|k| k.label == "Done").unwrap();
    w.step("done", "Done", Press::Events(click(k.rect.center())));
    assert!(w.p.model.status.contains("as kit one"), "{}", w.p.model.status);
    let file = w.tmp.dirs().sounds().join("kit-one.sound");
    let saved = reel_core::preset::parse(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(&saved, w.p.model.sound(), "the saved kit reads back as it is");

    w.p.model.save_now();
    let again = open(&w.tmp, &host).model;
    let kept = &again.sounds.drum.slot(again.sounds.drum.selected()).sound;
    assert_eq!(kept, w.p.model.sound(), "the kit comes back as it was on the next start");
    assert_eq!(host.sample().expect("reloaded").frames, rec, "and its recording is read back exactly");
    w.finish();
}

fn model_with(host: &FakeHost, tmp: &TempDir) -> reel_app::ui::Panel {
    open(tmp, host)
}

fn hold_record(m: &mut reel_app::panel::Model, host: &FakeHost, frames: usize) {
    let source = reel_app::panel::Source::Mouse;
    m.act(Action::KeyDown { key: 0, source, position: None });
    host.render(frames);
    m.act(Action::KeyUp { source });
}

#[test]
fn sampling_says_why_a_take_is_empty() {
    let tmp = TempDir::new("empty-takes");
    let host = FakeHost::with(lists());
    host.0.borrow_mut().input_script = vec![[0.0; 2]; 96_000];
    let mut p = model_with(&host, &tmp);
    let m = &mut p.model;

    press(m, Control::Sample);
    assert!(m.status.contains("No sound input is chosen"), "{}", m.status);
    hold_record(m, &host, 4_800);
    assert!(m.status.contains("No sound input is chosen"), "{}", m.status);
    assert!(host.0.borrow().inputs_opened.is_empty(), "nothing else is opened in its place");
    press(m, Control::Sample);

    m.settings.set("input.device", Some("fake:gone"));
    press(m, Control::Sample);
    assert!(m.status.contains("not connected"), "a missing device says so: {}", m.status);
    assert!(host.0.borrow().inputs_opened.is_empty());
    press(m, Control::Sample);

    m.settings.set("input.device", Some("fake:mic"));
    press(m, Control::Sample);
    hold_record(m, &host, 9_600);
    assert!(m.status.contains("level is zero"), "silence says the level is zero: {}", m.status);
    assert!(m.sound().sample.is_none());

    m.act(Action::Turn { encoder: 1, steps: 10 });
    host.0.borrow_mut().input_script = sine(440.0, 2.0, 48_000).into_iter().map(|f| [f[0] * 0.001; 2]).collect();
    press(m, Control::Sample);
    press(m, Control::Sample);
    m.act(Action::Turn { encoder: 1, steps: 30 });
    hold_record(m, &host, 9_600);
    assert!(m.status.contains("threshold"), "{}", m.status);

    m.act(Action::Turn { encoder: 1, steps: -50 });
    hold_record(m, &host, 9_600);
    assert!(m.status.starts_with("Recorded"), "{}", m.status);
}

fn pcm16(frames: &[Frame], rate: u32) -> Vec<u8> {
    let data: Vec<u8> =
        frames.iter().flat_map(|f| f.iter().flat_map(|x| ((x * 32767.0).round() as i16).to_le_bytes())).collect();
    let mut b = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + data.len() as u32).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * 4).to_le_bytes());
    b.extend(4u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend((data.len() as u32).to_le_bytes());
    b.extend(data);
    b
}

#[test]
fn a_wav_file_plays_on_one_tap_and_loads_on_the_second() {
    let host = FakeHost::with(lists());
    let mut w = Walk::new("walk-load-file", host.clone());
    let folder = w.tmp.0.join("my sounds");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("bell.wav"), pcm16(&sine(660.0, 0.5, 44_100), 44_100)).unwrap();
    std::fs::write(folder.join("notes.txt"), b"not a sound").unwrap();
    std::fs::write(folder.join("broken.wav"), b"RIFF0000WAVEjunk").unwrap();
    w.p.model.settings.set("samples.folder", Some(folder.to_str().unwrap()));

    assert!(w.coach().contains("SAMPLE") || w.shows("SAMPLE") || w.on_panel(Control::Sample));
    w.step("shift", "SHIFT", Press::Control(Control::Shift));
    w.step("shift-sample", "SAMPLE", Press::Control(Control::Sample));
    assert!(matches!(w.p.model.overlay, Some(Overlay::Files { .. })));
    assert!(!w.shows("notes.txt"), "only WAV files and folders are listed");
    w.step("broken", "broken.wav", Press::Row("broken.wav"));
    assert!(w.p.model.status.contains("cannot be played"), "{}", w.p.model.status);
    w.step("preview", "Tap a file to hear it", Press::Row("bell.wav"));
    assert!(w.p.model.status.contains("tap it again to load it"), "{}", w.p.model.status);
    let heard = left(&host.render(9_600));
    assert!(rms(&heard) > 0.05, "one tap plays the file");
    w.step("load", "again to load it", Press::Row("bell.wav"));
    assert!(w.p.model.status.contains("Loaded 0.50 s from bell.wav"), "{}", w.p.model.status);
    assert!(w.p.model.overlay.is_none() && w.p.model.sampling.is_none());
    let s = host.sample().expect("loaded");
    assert!((s.len() as i64 - 24_000).abs() <= 1, "converted to the output's rate: {}", s.len());
    let out = hold(&mut w, "play", "C4", 0, 24_000);
    let f = peak_freq(&out[4_000..20_000], 500.0, 800.0, 48_000.0);
    assert!(cents(f, 660.0).abs() < 2.0, "{f}");
    assert!(silent_after_preview(&host));
    w.finish();
}

fn silent_after_preview(host: &FakeHost) -> bool {
    host.render(48_000);
    rms(&left(&host.render(4_800))) < 1e-6
}

#[test]
fn a_drum_slice_copies_by_holding_too() {
    let tmp = TempDir::new("slice-hold");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    press(m, Control::Mode(Mode::Drum));
    let sel = m.bank().selected();
    m.sounds.drum.swap_engine(sel, Kind::Drums).unwrap();
    press(m, Control::Sound(sel));
    assert_eq!(m.sound().engine, Kind::Drums);
    let source = reel_app::panel::Source::Mouse;
    m.act(Action::KeyDown { key: 2, source, position: None });
    m.act(Action::Turn { encoder: 2, steps: 40 });
    press(m, Control::Lift);
    m.act(Action::KeyUp { source });
    let finger = reel_app::panel::Source::Touch(1);
    m.act(Action::KeyDown { key: 7, source: finger, position: None });
    press(m, Control::Drop);
    m.act(Action::KeyUp { source: finger });
    assert_eq!(m.sound().slices[7], m.sound().slices[2]);
    assert!(m.sound().slices[7].end > 0.0);
}

#[test]
fn sampling_keeps_its_footing_when_things_change_under_it() {
    let tmp = TempDir::new("sampling-changes");
    let host = FakeHost::with(lists());
    host.0.borrow_mut().input_script = sine(440.0, 4.0, 48_000);
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    m.settings.set("input.device", Some("fake:mic"));

    press(m, Control::Sample);
    press(m, Control::Shift);
    press(m, Control::Sample);
    press(m, Control::Shift);
    press(m, Control::Sample);
    assert!(matches!(m.overlay, Some(Overlay::Files { .. })), "SHIFT then SAMPLE lists files");
    press(m, Control::Sample);
    assert!(m.overlay.is_none(), "SAMPLE over the file list records instead");
    assert!(m.sampling.as_ref().is_some_and(|s| s.source == 0));

    let source = reel_app::panel::Source::Mouse;
    m.act(Action::KeyDown { key: 0, source, position: None });
    host.render(9_600);
    m.release_all();
    assert!(m.status.starts_with("Recorded 0.20 s"), "losing focus ends the take: {}", m.status);

    press(m, Control::Sample);
    m.act(Action::Turn { encoder: 0, steps: 1 });
    assert!(m.sampling.as_ref().is_some_and(|s| s.source == 1 && s.open.is_ok()));
    reel_app::panel::settings_page::apply_output(m);
    m.act(Action::KeyDown { key: 0, source, position: None });
    host.render(9_600);
    m.act(Action::KeyUp { source });
    assert!(m.status.starts_with("Recorded"), "the output is still heard after it reopens: {}", m.status);

    press(m, Control::Sample);
    press(m, Control::Sound(1));
    m.act(Action::Tick(1.0));
    assert!(m.sampling.is_none(), "{}", m.status);
    assert!(m.status.contains("not a sampler"), "{}", m.status);

    press(m, Control::Sound(0));
    host.0.borrow_mut().input_trouble = Some("the input stopped while recording".into());
    press(m, Control::Sample);
    m.act(Action::KeyDown { key: 0, source, position: None });
    host.render(9_600);
    m.act(Action::KeyUp { source });
    assert!(m.status.contains("the input stopped"), "{}", m.status);
    host.0.borrow_mut().input_trouble = None;
    press(m, Control::Sample);

    let name = m.sound().sample.clone().expect("the sound has a recording");
    m.save_now();
    std::fs::write(tmp.dirs().data.join("samples").join(&name), b"not a wav").unwrap();
    let again = open(&tmp, &host);
    assert!(
        reel_app::panel::coach_line(&again.model).contains("cannot be read"),
        "{}",
        reel_app::panel::coach_line(&again.model)
    );
}

#[test]
fn zooming_a_drum_slice_shows_the_point_its_encoder_moves() {
    let tmp = TempDir::new("drum-zoom");
    let host = FakeHost::with(lists());
    let (take, at) = kit();
    {
        let mut f = host.0.borrow_mut();
        f.input_script = take;
    }
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    m.settings.set("input.device", Some("fake:mic"));
    press(m, Control::Mode(Mode::Drum));
    press(m, Control::Sample);
    hold_record(m, &host, 48_000);
    let len = host.sample().unwrap().len() as f32;
    press(m, Control::Encoder(1));
    let w = reel_app::panel::View::of(m).wave.unwrap();
    let in_point = at[0] as f32 / len;
    assert!(w.window.0 <= in_point && in_point <= w.window.1, "{:?} holds {in_point}", w.window);
    press(m, Control::Encoder(2));
    let w = reel_app::panel::View::of(m).wave.unwrap();
    let out_point = m.sound().slices[0].end;
    assert!(w.window.0 <= out_point && out_point <= w.window.1, "{:?} holds {out_point}", w.window);
    assert!(w.window.1 - w.window.0 < 0.2);
}

#[test]
fn a_preview_with_no_output_says_so_and_a_second_tap_still_loads() {
    let tmp = TempDir::new("preview-no-output");
    let host = FakeHost::with(lists());
    host.0.borrow_mut().broken = vec!["fake:speakers".into(), "fake:usb-out".into()];
    let folder = tmp.0.join("my sounds");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("bell.wav"), pcm16(&sine(660.0, 0.5, 44_100), 44_100)).unwrap();
    let mut p = open(&tmp, &host);
    let m = &mut p.model;
    assert!(m.audio.is_err());
    m.settings.set("samples.folder", Some(folder.to_str().unwrap()));
    press(m, Control::Shift);
    press(m, Control::Sample);
    let row =
        reel_app::panel::View::of(m).list.unwrap().rows.iter().position(|r| r.label.contains("bell.wav")).unwrap();
    m.act(Action::Row(reel_app::panel::RowAction::Tap(row)));
    assert!(m.status.contains("bell.wav cannot be heard"), "{}", m.status);
    m.act(Action::Row(reel_app::panel::RowAction::Tap(row)));
    assert!(m.status.contains("Loaded"), "{}", m.status);
    assert!(m.sound().sample.is_some(), "the file is the sound's recording now");
}
