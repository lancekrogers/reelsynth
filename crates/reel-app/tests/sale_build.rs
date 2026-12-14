//! What the build for sale holds: the studio look only, and none of the names on the list of
//! names that must stay out of the product (kept outside this repository; only digests are here).

mod common;

use common::*;
use reel_app::host::FakeHost;
use reel_app::panel::{Cmd, Control, Mode, Skin, run_cmd};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Each name: its length in bytes and the digest of it in lower case.
const AVOID: [(usize, u64); 20] = [
    (7, 0x77a3f8741dd54e36),
    (19, 0x981dbf5a4ffdbe2d),
    (4, 0x3fd852671e106b3c),
    (3, 0xb836a04d86839a19),
    (4, 0x4e9a2ce780cce3fd),
    (4, 0xaf2e3114bbd0f133),
    (3, 0xf5445b58939601ed),
    (9, 0x0fc290fd09515b2a),
    (7, 0x18f050baa4817074),
    (8, 0xe921bd16d1543b51),
    (6, 0x56320def75e5d412),
    (5, 0x5ba5115be9f6f2e4),
    (4, 0xb3f2728aa3e70735),
    (7, 0xa95f2fcc6d8574fd),
    (6, 0x722e8caf2eb5a89a),
    (7, 0xeab192c6d53ab75e),
    (3, 0x1e7e85071c7a1221),
    (5, 0xc5a46d8a16052c7c),
    (15, 0x5ab76382921a74a0),
    (7, 0x22c95242cbe9ab26),
];

const BASE: u64 = 1_000_003;

fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn digest(word: &str) -> (usize, u64) {
    let h = word.to_ascii_lowercase().bytes().fold(0u64, |h, b| h.wrapping_mul(BASE).wrapping_add(u64::from(b)));
    (word.len(), mix(h ^ word.len() as u64))
}

/// Where in `text` a listed name stands as a whole word, ignoring case.
fn found(text: &[u8], avoid: &[(usize, u64)]) -> Vec<usize> {
    let low: Vec<u8> = text.iter().map(u8::to_ascii_lowercase).collect();
    let word = |i: usize| low.get(i).is_some_and(u8::is_ascii_alphanumeric);
    let mut hits = Vec::new();
    for len in avoid.iter().map(|a| a.0).collect::<HashSet<_>>() {
        if low.len() < len {
            continue;
        }
        let want: HashSet<u64> = avoid.iter().filter(|a| a.0 == len).map(|a| a.1).collect();
        let top = (1..len).fold(1u64, |p, _| p.wrapping_mul(BASE));
        let mut h = low[..len].iter().fold(0u64, |h, b| h.wrapping_mul(BASE).wrapping_add(u64::from(*b)));
        for i in 0..=low.len() - len {
            if i > 0 {
                h = h.wrapping_sub(u64::from(low[i - 1]).wrapping_mul(top));
                h = h.wrapping_mul(BASE).wrapping_add(u64::from(low[i + len - 1]));
            }
            let edges = (i == 0 || !word(i - 1)) && !word(i + len);
            if edges && want.contains(&mix(h ^ len as u64)) && (len > SHORT || text_like(&low, i, len)) {
                hits.push(i);
            }
        }
    }
    hits
}

/// Names this long or shorter are only counted in a line that reads as text.
const SHORT: usize = 4;

/// The line around `at`: the name alone, or with a space, or with at least six letters and
/// spaces. Machine code spells short names among symbols; words do not.
fn text_like(low: &[u8], at: usize, len: usize) -> bool {
    let start = low[..at].iter().rposition(|b| *b == b'\n').map_or(0, |p| p + 1);
    let end = low[at..].iter().position(|b| *b == b'\n').map_or(low.len(), |p| at + p);
    let line = &low[start..end];
    let letters = line.iter().filter(|b| b.is_ascii_alphabetic() || **b == b' ').count();
    line.len() == len || line.contains(&b' ') || letters >= 6
}

fn context(text: &[u8], at: usize) -> String {
    let a = at.saturating_sub(12);
    String::from_utf8_lossy(&text[a..(at + 24).min(text.len())]).into_owned()
}

fn assert_clean(what: &str, text: &[u8]) {
    let hits = found(text, &AVOID);
    let shown: Vec<String> = hits.iter().take(5).map(|i| context(text, *i)).collect();
    assert!(hits.is_empty(), "{what}: {} listed names, near {shown:?}", hits.len());
}

#[test]
fn the_digest_search_finds_a_planted_name_as_a_whole_word_in_any_case() {
    let planted = [digest("tape synth"), digest("reel")];
    assert_eq!(found(b"a Tape Synth, here", &planted), vec![2]);
    assert_eq!(found(b"REEL", &planted), vec![0]);
    assert!(found(b"reeling tape synthesizer", &planted).is_empty(), "inside a longer word it is not a name");
    assert_eq!(digest("chordbloom"), (10, 0x0d04_ec62_2174_ce33), "the digests in AVOID were made this way");
    for (len, _) in AVOID {
        assert!((3..=22).contains(&len));
    }
}

#[test]
fn a_short_name_counts_alone_or_in_words_but_not_among_machine_code() {
    let planted = [digest("qvx")];
    assert!(found(b"tP=\\qvX\n", &planted).is_empty(), "symbols round a short name are machine code");
    assert_eq!(found(b"ab\nQVX\ncd", &planted), vec![3], "a short name as its own string");
    assert_eq!(found(b"made for the qvx look\n", &planted), vec![13], "a short name in a sentence");
    assert!(found(b"x=qvx;y\n", &planted).is_empty(), "a short name between symbols");
    let long = [digest("qvxwz")];
    assert_eq!(found(b"tP=\\qvxwz\n", &long), vec![4], "longer names match anywhere as words");
}

fn source_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if ![".git", "target", ".build-private"].contains(&name.as_str()) {
                source_files(&p, out);
            }
            continue;
        }
        let ext = p.extension().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
        let text = ["rs", "md", "toml", "just", "txt", "svg", "lock", "sh", "yml", "json", "plist", "desktop"];
        if (text.contains(&ext.as_str()) || ext.is_empty()) && !names_the_hardware(dir, &name) {
            out.push(p);
        }
    }
}

/// The pages for people that may name the hardware and link its guide: the README, the
/// parity table and docs/. Nothing built from the repository reads them.
fn names_the_hardware(dir: &Path, name: &str) -> bool {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let at_root = dir.canonicalize().ok() == root.canonicalize().ok();
    at_root && (name == "README.md" || name == "PARITY.md") || dir.ends_with("docs") && name.ends_with(".md")
}

#[test]
fn no_listed_name_is_in_any_file_of_the_repository() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    source_files(&root, &mut files);
    assert!(files.len() > 100, "{} files", files.len());
    for f in files {
        let rel = f.strip_prefix(&root).unwrap_or(&f).display().to_string();
        assert_clean(&rel, rel.as_bytes());
        assert_clean(&rel, &std::fs::read(&f).unwrap());
    }
}

type Setup = fn(&mut reel_app::panel::Model);

#[test]
fn no_listed_name_is_in_any_text_the_app_draws() {
    let setups: [(&str, Setup); 9] = [
        ("idle", |_| {}),
        ("help", |m| press(m, Control::Help)),
        ("menu", |m| run_cmd(m, Cmd::Settings)),
        ("tape", |m| press(m, Control::Mode(Mode::Tape))),
        ("tape menu", |m| {
            press(m, Control::Mode(Mode::Tape));
            press(m, Control::Menu);
        }),
        ("mixer", |m| press(m, Control::Mode(Mode::Mixer))),
        ("drum", |m| press(m, Control::Mode(Mode::Drum))),
        ("mixdowns", |m| run_cmd(m, Cmd::Mixdowns)),
        ("tapes", |m| run_cmd(m, Cmd::Tapes)),
    ];
    let mut all = String::new();
    for skin in Skin::ALL {
        for (name, setup) in setups {
            let tmp = TempDir::new("sale-text");
            let mut p = open(&tmp, &FakeHost::with(lists()));
            p.model.settings.set("panel.skin", Some(skin.id()));
            setup(&mut p.model);
            for (_, size) in SIZES {
                let (texts, _) = shot(&mut p, size, vec![], None, "");
                assert!(!texts.is_empty(), "{name}: something is drawn");
                for t in texts {
                    all += "\n";
                    all += &t.text;
                }
            }
        }
    }
    assert!(all.contains("Sound output") && all.contains("Tape mode"), "the texts were gathered");
    assert_clean("drawn text", all.as_bytes());
}

/// Runs of printable text in a binary, at least `min` long and mostly letters, each on a line.
fn strings(bytes: &[u8], min: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for run in bytes.split(|b| !(b.is_ascii_graphic() || *b == b' ')) {
        let letters = run.iter().filter(|b| b.is_ascii_alphabetic() || **b == b' ').count();
        if run.len() >= min && letters * 10 >= run.len() * 7 {
            out.extend_from_slice(run);
            out.push(b'\n');
        }
    }
    out
}

fn binary() -> Vec<u8> {
    std::fs::read(env!("CARGO_BIN_EXE_reelsynth")).expect("the app's binary")
}

#[test]
fn no_listed_name_is_in_the_app_s_binary() {
    let text = strings(&binary(), 4);
    assert!(text.windows(14).any(|w| w == b"Close settings"), "the binary's own words are read");
    assert_clean("the binary", &text);
}

/// Words only the hardware look uses.
const DEVICE_WORDS: [&str; 2] = ["white keys on a grid", "ochre"];

#[cfg(feature = "release")]
#[test]
fn the_sale_build_has_the_studio_look_only() {
    for s in Skin::ALL {
        match s {
            Skin::Studio => {}
        }
    }
    assert_eq!((Skin::ALL, Skin::DEFAULT), (&[Skin::Studio][..], Skin::Studio));
    assert!(!Skin::choice());
    assert_eq!(Skin::from_id("hardware"), None);
    let text = strings(&binary(), 4);
    for w in DEVICE_WORDS {
        assert!(!text.windows(w.len()).any(|x| x == w.as_bytes()), "{w} is in the sale build");
    }
}

#[cfg(feature = "release")]
#[test]
fn a_settings_file_from_the_private_build_opens_in_the_studio_look_with_no_choice_of_look() {
    let tmp = TempDir::new("sale-settings");
    let file = tmp.dirs().settings_file();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "reelsynth settings\nversion 1\npanel.skin = hardware\n").unwrap();
    let mut p = open(&tmp, &FakeHost::with(lists()));
    assert_eq!(p.model.skin(), Skin::Studio);
    run_cmd(&mut p.model, Cmd::Settings);
    let rows = reel_app::panel::View::of(&p.model).list.expect("settings").rows;
    assert!(rows.iter().all(|r| !r.label.contains("Panel look")), "no look to choose");
}

#[cfg(not(feature = "release"))]
#[test]
fn the_private_build_keeps_the_hardware_look_and_its_words() {
    assert_eq!(Skin::ALL.len(), 2);
    assert_eq!(Skin::DEFAULT, Skin::Device);
    let text = strings(&binary(), 4);
    for w in DEVICE_WORDS {
        assert!(text.windows(w.len()).any(|x| x == w.as_bytes()), "{w}: the search would see it");
    }
}

#[cfg(not(feature = "release"))]
#[test]
fn the_look_is_chosen_in_settings_and_kept() {
    let tmp = TempDir::new("sale-look");
    let host = FakeHost::with(lists());
    let mut p = open(&tmp, &host);
    assert_eq!(p.model.skin(), Skin::Device);
    run_cmd(&mut p.model, Cmd::Settings);
    let rows = reel_app::panel::View::of(&p.model).list.expect("settings").rows;
    let i = rows.iter().position(|r| r.label == "Panel look").expect("a row for the look");
    p.model.act(reel_app::panel::Action::Row(reel_app::panel::RowAction::Tap(i)));
    p.model.act(reel_app::panel::Action::Row(reel_app::panel::RowAction::Tap(i)));
    assert_eq!(p.model.skin(), Skin::Studio, "{}", p.model.status);
    let (_, l) = shot(&mut p, [800.0, 480.0], vec![], None, "");
    assert_eq!(l.skin, Skin::Studio, "the window redraws in the chosen look");
    reel_app::panel::mixdown::quit(&mut p.model);
    let p = open(&tmp, &host);
    assert_eq!(p.model.skin(), Skin::Studio, "the choice is kept");
}
