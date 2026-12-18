//! What the MIDI thread does with each message: what it plays and keeps out, that no note it
//! let in stays on, and that it never allocates, the monitor filled or not.

use reel_app::host::{Ear, Gate, HEARD_ROOM, Kinds};
use reel_audio::MidiEvent;
use reel_core::Command;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;

struct Counting;

thread_local! {
    static COUNT: Cell<Option<usize>> = const { Cell::new(None) };
}

fn note() {
    let _ = COUNT.try_with(|c| c.set(c.get().map(|n| n + 1)));
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        note();
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

fn on(channel: u8, note: u8) -> MidiEvent {
    MidiEvent::NoteOn { channel, note, velocity: 100 }
}

fn off(channel: u8, note: u8) -> MidiEvent {
    MidiEvent::NoteOff { channel, note }
}

#[test]
fn a_key_held_through_a_filter_a_channel_or_a_closing_is_still_let_go() {
    let gate = Arc::new(Gate::default());
    let (mut heard, mut ear) = Ear::new(gate.clone());
    let mut played = Vec::new();
    let mut hear = |channel, e| gate.hear(channel, 0, e, &mut heard, |c| played.push(c));
    assert!(hear(None, on(2, 60)) && hear(None, on(2, 100)) && hear(None, on(3, 60)));
    gate.let_in(Kinds { notes: false, ..Kinds::default() });
    assert!(hear(None, off(2, 60)), "the filter came after the key");
    assert!(!hear(None, on(2, 62)) && !hear(None, off(2, 62)));
    gate.let_in(Kinds::default());
    assert!(hear(Some(5), off(3, 60)), "so did the channel");
    assert!(!hear(Some(5), off(3, 60)), "once");
    gate.release(|c| played.push(c));
    gate.release(|c| played.push(c));
    let let_go: Vec<u8> = played
        .iter()
        .filter_map(|c| match c {
            Command::NoteOff { note } => Some(*note),
            _ => None,
        })
        .collect();
    assert_eq!(let_go, vec![60, 60, 100], "the last when the input closed");
    let kept: Vec<bool> = ear.take().heard.iter().map(|h| h.played).collect();
    assert_eq!(kept, vec![true, true, true, true, false, false, true, false], "the monitor hears what is kept out too");
}

#[test]
fn filters_keep_out_the_clock_and_controllers_apart() {
    let gate = Arc::new(Gate::default());
    let (mut heard, mut ear) = Ear::new(gate.clone());
    let cc = MidiEvent::ControlChange { channel: 0, controller: 1, value: 9 };
    let mut tried = |k: Kinds| {
        gate.let_in(k);
        [MidiEvent::Clock, MidiEvent::Start, cc, on(0, 60)].map(|e| {
            let mut n = 0;
            gate.hear(None, 7, e, &mut heard, |_| n += 1);
            n
        })
    };
    assert_eq!(tried(Kinds::default()), [1, 1, 1, 1]);
    assert_eq!(tried(Kinds { clock: false, ..Kinds::default() }), [0, 0, 1, 1]);
    assert_eq!(tried(Kinds { other: false, ..Kinds::default() }), [1, 1, 0, 1]);
    assert_eq!(tried(Kinds { notes: false, ..Kinds::default() }), [1, 1, 1, 0]);
    let a = ear.take();
    assert_eq!((a.clocks, a.heard.len(), a.missed), (4, 12, 0), "clocks are counted, not listed");
    assert!(a.heard.iter().all(|h| h.micros == 7));
}

#[test]
fn hearing_a_flood_allocates_nothing_and_counts_what_the_monitor_missed() {
    let gate = Arc::new(Gate::default());
    let (mut heard, mut ear) = Ear::new(gate.clone());
    let mut n = 0u32;
    COUNT.with(|c| c.set(Some(0)));
    for k in 0..4_000u32 {
        let note = (k % 128) as u8;
        for e in [on(1, note), off(1, note), MidiEvent::Clock, MidiEvent::SongPosition(k as u16)] {
            gate.hear(Some(1), k as u64, e, &mut heard, |_| n += 1);
        }
    }
    gate.release(|_| n += 1);
    let allocated = COUNT.with(|c| c.replace(None)).unwrap();
    assert_eq!(allocated, 0);
    assert_eq!(n, 12_000, "every note and clock is played, the monitor full or not");
    let a = ear.take();
    assert_eq!((a.heard.len(), a.clocks), (HEARD_ROOM, 4_000));
    assert_eq!(a.missed as usize, 12_000 - HEARD_ROOM);
}
