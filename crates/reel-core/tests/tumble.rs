//! The bouncing notes: when and how hard each ball hits, the same at any sample rate and block
//! size, and what each setting does to it.

mod seqs;
use reel_core::seq::{BALLS, FASTEST, Phrase, SHAPES, SeqCmd, SeqKind, Tumble};
use seqs::{Event, Rig};

fn bounce(f: impl FnOnce(&mut Tumble)) -> Phrase {
    let mut p = Phrase { kind: SeqKind::Bounce, ..Phrase::default() };
    f(&mut p.tumble);
    p
}

/// Notes as (seconds, note) at the moments they are dropped, a turn of the settings halfway.
const DROPS: [(f64, u8); 5] = [(0.0, 60), (0.25, 64), (1.0, 67), (1.5, 72), (5.0, 48)];

fn scene(rate: f32, block: usize, seconds: f64) -> Vec<Event> {
    let mut r = Rig::new(rate, 125.0);
    r.arm(bounce(|t| t.speed = 13));
    let frame = |t: f64| (t * rate as f64).round() as usize;
    let turned = frame(8.0);
    let mut stops: Vec<(usize, Option<u8>)> = DROPS.iter().map(|(t, n)| (frame(*t), Some(*n))).collect();
    stops.extend([(turned, None), (frame(seconds), None)]);
    for (at, note) in stops {
        let now = r.at;
        r.run(at - now, block);
        match note {
            Some(n) => r.down(n),
            None if at == turned => r.seq(SeqCmd::Phrase(bounce(|t| (t.speed, t.weight, t.bounce) = (-20, 65, 85)))),
            None => {}
        }
    }
    r.heard
}

/// `run` reads notes at the ends of blocks, so only a block of one tells the frame; the sound
/// itself says whether longer blocks put them on the same one.
#[test]
fn the_bounces_are_the_same_at_any_block_size() {
    let sound = |block: usize| {
        let mut r = Rig::new(48_000.0, 125.0);
        r.arm(bounce(|t| t.speed = 13));
        let mut out = Vec::new();
        for k in [60, 64, 67, 71] {
            r.down(k);
            let n = 24_000;
            let mut buf = vec![0.0f32; n * 2];
            for part in buf.chunks_mut(block * 2) {
                reel_core::Render::render(&mut r.m, part, 2);
            }
            out.extend(buf);
        }
        let mut tail = vec![0.0f32; 48_000 * 10 * 2];
        for part in tail.chunks_mut(block * 2) {
            reel_core::Render::render(&mut r.m, part, 2);
        }
        out.extend(tail);
        out
    };
    let whole = sound(512);
    assert!(whole.iter().any(|x| x.abs() > 0.05));
    for block in [1, 37, 64, 1024] {
        let other = sound(block);
        let first = whole.iter().zip(&other).position(|(a, b)| a != b);
        assert_eq!(first, None, "blocks of {block} play the same samples");
    }
    let notes = |block| scene(48_000.0, block, 20.0).into_iter().map(|e| (e.1, e.2)).collect::<Vec<_>>();
    let one = notes(1);
    for block in [37, 512] {
        assert_eq!(one, notes(block), "the same notes as loud in blocks of {block}");
    }
}

#[test]
fn the_bounces_are_the_same_at_any_sample_rate() {
    let base = scene(48_000.0, 1, 20.0);
    let hits = base.iter().filter(|e| e.2 > 0).count();
    assert!(hits > 60, "{hits} hits");
    for rate in [44_100.0f32, 96_000.0] {
        let other = scene(rate, 1, 20.0);
        assert_eq!(base.len(), other.len(), "at {rate}");
        for (a, b) in base.iter().zip(&other) {
            assert_eq!((a.1, a.2), (b.1, b.2), "the same note as loud at {rate}");
            let (a, b) = (a.0 as f64 / 48_000.0, b.0 as f64 / rate as f64);
            assert!((a - b).abs() <= 1.0 / 44_100.0, "{a} s at 48 kHz and {b} s at {rate}");
        }
    }
}

#[test]
fn the_bounces_follow_the_tempo() {
    let hits = |bpm: f64| {
        let mut r = Rig::new(48_000.0, bpm);
        r.arm(bounce(|_| {}));
        r.down(60);
        r.run((48_000.0 * 480.0 / bpm) as usize, 1);
        r.ons().into_iter().map(|e| e.0 as f64 * bpm / 48_000.0 / 60.0).collect::<Vec<_>>()
    };
    let (slow, fast) = (hits(60.0), hits(120.0));
    assert!(slow.len() > 5 && slow.len() == fast.len(), "{} and {}", slow.len(), fast.len());
    assert!(slow.iter().zip(&fast).all(|(a, b)| (a - b).abs() < 1e-4), "on the same beats: {slow:?} {fast:?}");
}

/// The hits of one ball in `bars` bars at 120 BPM: seconds, and how loud from 0 to 1.
fn one(t: impl FnOnce(&mut Tumble), bars: usize) -> Vec<(f64, f64)> {
    let mut r = Rig::new(48_000.0, 120.0);
    r.arm(bounce(t));
    r.down(60);
    r.run(bars * 96_000, 1);
    r.heard.iter().filter(|e| e.2 > 0).map(|e| (e.0 as f64 / 48_000.0, e.2 as f64 / 127.0)).collect()
}

#[test]
fn a_heavier_ball_lands_sooner_and_one_without_weight_floats() {
    let first = |weight| one(|t| (t.speed, t.weight) = (0, weight), 8).first().copied();
    let times = [25, 50, 100].map(|w| first(w).expect("it lands").0);
    assert!(times[0] > 1.5 * times[1] && times[1] > 1.5 * times[2], "{times:?}");
    let fall = |w: f64| (2.0 * (0.866 - 0.07) / (1.6 * (w / 100.0).powi(2))).sqrt() * 0.125;
    assert!((times[1] - fall(50.0)).abs() < 0.12, "{} s, {} from rest in the middle", times[1], fall(50.0));
    let late = first(0).map_or(f64::INFINITY, |h| h.0);
    assert!(late > 2.0 * times[0], "no weight, it only drifts: {late} against {times:?}");
}

#[test]
fn bounciness_keeps_a_still_container_going_longer_and_louder() {
    let hits = |bounce| one(|t| (t.speed, t.bounce) = (0, bounce), 16);
    let (dull, lively, lasting) = (hits(0), hits(60), hits(100));
    assert!(
        dull.len() < lively.len() && lively.len() < lasting.len(),
        "{} {} {}",
        dull.len(),
        lively.len(),
        lasting.len()
    );
    assert!(dull.last().unwrap().0 < 4.0, "a dull ball comes to rest: {:?}", dull.last());
    assert!(lasting.last().unwrap().0 > 28.0, "at 100 it goes on: {:?}", lasting.last());
    assert!(lively[1].1 < lively[0].1, "each softer than the last: {lively:?}");
}

#[test]
fn turning_keeps_the_balls_hitting_either_way_round() {
    for speed in [8i8, -8, FASTEST] {
        let hits = one(|t| t.speed = speed, 16);
        let late = hits.iter().filter(|h| h.0 > 16.0).count();
        assert!(late > 8, "speed {speed}: {late} hits in the last eight bars");
        assert!(hits.iter().all(|h| h.1 > 0.0 && h.1 <= 1.0));
    }
    let r = |speed| one(|t| t.speed = speed, 4).len();
    assert!(r(FASTEST) > r(0), "and faster than leaving it still");
}

#[test]
fn opening_the_container_lets_the_notes_out() {
    let left = |shape: u8| {
        let mut r = Rig::new(48_000.0, 120.0);
        r.arm(bounce(|t| t.shape = shape));
        for k in 60..68 {
            r.down(k);
        }
        r.run(96_000 * 8, 64);
        (r.m.seq_shared().balls().len(), r.m.sequencer().playing(), Rig::left_on(&r.heard).len())
    };
    for (i, (name, _, open)) in SHAPES.iter().enumerate() {
        let (balls, playing, _) = left(i as u8);
        if *open > 0.0 {
            assert_eq!((balls, playing), (0, false), "{name}: all out within eight bars");
            assert_eq!(left(i as u8).2, 0, "{name}: nothing left sounding");
        } else {
            assert_eq!((balls, playing), (8, true), "{name} keeps them");
        }
    }
}

#[test]
fn balls_stay_inside_every_closed_shape() {
    for shape in 0..4u8 {
        for (speed, weight, bounce) in [(FASTEST, 100, 100), (-FASTEST, 0, 100), (5, 100, 0), (0, 100, 100)] {
            let mut r = Rig::new(48_000.0, 400.0);
            r.arm(self::bounce(|t| *t = Tumble { speed, weight, shape, bounce, by_hand: false }));
            for k in 40..40 + BALLS as u8 + 3 {
                r.down(k);
            }
            for _ in 0..200 {
                r.run(4_800, 512);
                let balls = r.m.seq_shared().balls();
                assert_eq!(balls.len(), BALLS, "the oldest go when it is full");
                for (note, [x, y]) in balls {
                    assert!(x.hypot(y) < 1.0, "{shape} {speed} {weight}: note {note} at {x} {y}");
                }
            }
        }
    }
}

#[test]
fn by_hand_it_turns_only_with_the_encoder() {
    let mut r = Rig::new(48_000.0, 120.0);
    r.arm(bounce(|t| t.by_hand = true));
    let turned = |r: &Rig| r.m.seq_shared().turned().to_degrees();
    r.seq(SeqCmd::Spin(2));
    assert!((turned(&r) + 30.0).abs() < 1e-6, "an empty container follows at once: {}", turned(&r));
    r.down(60);
    r.run(96_000, 64);
    assert!((turned(&r) + 30.0).abs() < 1e-6, "still without the encoder: {}", turned(&r));
    r.seq(SeqCmd::Spin(-4));
    r.run(48_000, 64);
    assert!((turned(&r) - 30.0).abs() < 0.5, "four steps back: {}", turned(&r));
    r.seq(SeqCmd::Phrase(bounce(|_| {})));
    r.run(96_000, 64);
    assert!((turned(&r) + 150.0).abs() < 2.0, "half a turn a bar to the right with the tempo: {}", turned(&r));
}

#[test]
fn midi_clock_moves_the_balls_and_a_stop_freezes_them() {
    let mut r = Rig::new(48_000.0, 120.0);
    r.seq(SeqCmd::Tempo { bpm: 120.0, follows_tape: false, midi_clock: true, metronome: 0.0 });
    r.arm(bounce(|_| {}));
    r.down(60);
    let at = |r: &Rig| r.m.seq_shared().balls()[0].1;
    let start = at(&r);
    r.run(48_000, 64);
    assert_eq!(at(&r), start, "nothing moves without a clock");
    for _ in 0..96 {
        r.seq(SeqCmd::Pulse);
        r.run(1_000, 64);
    }
    assert!(at(&r) != start);
    assert!(r.ons().len() > 2, "a bar of clocks plays some hits");
    r.seq(SeqCmd::ClockStop);
    let (still, n) = (at(&r), r.m.seq_shared().balls().len());
    r.run(48_000, 64);
    assert_eq!((at(&r), n), (still, 1), "it keeps the ball where it was");
    r.seq(SeqCmd::ClockContinue);
    for _ in 0..96 {
        r.seq(SeqCmd::Pulse);
        r.run(1_000, 64);
    }
    assert!(!r.ons().is_empty(), "and goes on");
}
