use reel_audio::{NullBackend, write_converted};
use reel_core::{Command, Instrument, Sounds};
use reel_dsp::{Play, PlayMode};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

fn note() {
    if ON.with(Cell::get) {
        COUNT.with(|c| c.set(c.get() + 1));
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note();
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

fn counted<R>(f: impl FnOnce() -> R) -> (R, usize) {
    COUNT.with(|c| c.set(0));
    ON.with(|c| c.set(true));
    let r = f();
    ON.with(|c| c.set(false));
    (r, COUNT.with(Cell::get))
}

fn sound_cmd(s: &reel_core::Sound) -> Command {
    Command::Sound { engine: s.engine, params: s.params, env: s.env, play: s.play }
}

#[test]
fn the_callback_allocates_nothing_across_notes_params_sound_and_engine_changes() {
    let sounds = Sounds::default();
    let all: Vec<_> = sounds.synth.slots().iter().chain(sounds.drum.slots()).map(|s| s.sound.clone()).collect();
    for rate in [44_100u32, 48_000] {
        let (mut tx, mut backend) = NullBackend::new(Instrument::new(rate as f32), 2, rate);
        let mut out = vec![0.0f32; 512 * 2];
        let mut big = vec![0.0f32; 3000 * 2];
        let (peak, n) = counted(|| {
            let mut peak = 0.0f32;
            for (k, s) in all.iter().enumerate() {
                let mut s = s.clone_params();
                tx.ui.send(sound_cmd_of(&s));
                for j in 0..6u8 {
                    tx.ui.send(Command::NoteOn { note: 40 + 5 * j + k as u8, velocity: 0.2 + 0.1 * j as f32 });
                    tx.aux.send(Command::Bend(j as f32 / 6.0 - 0.5));
                    backend.pull_into(&mut out);
                    s.params[0] = (s.params[0] + 0.13) % 1.0;
                    s.env.attack = 0.01 * j as f32;
                    s.play = Play { mode: PlayMode::ALL[(k + j as usize) % 4], ..s.play };
                    tx.ui.send(sound_cmd_of(&s));
                    backend.pull_into(&mut big);
                    tx.ui.send(Command::NoteOff { note: 40 + 5 * j + k as u8 });
                    peak = out.iter().chain(&big).fold(peak, |m, x| m.max(x.abs()));
                }
                tx.ui.send(Command::AllNotesOff);
                backend.pull_into(&mut out);
            }
            peak
        });
        assert_eq!(n, 0, "allocations in the callback at {rate} Hz");
        assert!(peak > 0.01);
    }
}

#[test]
fn converting_to_a_device_format_allocates_nothing() {
    let s = Sounds::default().synth.slot(1).sound.clone();
    let (mut tx, engine) = reel_audio::engine_pair(Instrument::new(48_000.0));
    let mut engine = engine;
    let mut scratch = vec![0.0f32; reel_core::MAX_BLOCK * 2];
    let mut data = vec![0i16; 4096 * 2];
    tx.ui.send(sound_cmd(&s));
    tx.ui.send(Command::NoteOn { note: 64, velocity: 1.0 });
    let (loudest, n) = counted(|| {
        let mut loudest = 0;
        for _ in 0..20 {
            write_converted(&mut engine, &mut scratch, &mut data, 2);
            loudest = data.iter().fold(loudest, |m, x| m.max(x.unsigned_abs()));
        }
        loudest
    });
    assert_eq!(n, 0);
    assert!(loudest > 30, "{loudest}");
}

trait Plain {
    fn clone_params(&self) -> Snap;
}

#[derive(Clone, Copy)]
struct Snap {
    engine: reel_dsp::Kind,
    params: reel_dsp::Params,
    env: reel_dsp::Env,
    play: Play,
}

impl Plain for reel_core::Sound {
    fn clone_params(&self) -> Snap {
        Snap { engine: self.engine, params: self.params, env: self.env, play: self.play }
    }
}

fn sound_cmd_of(s: &Snap) -> Command {
    Command::Sound { engine: s.engine, params: s.params, env: s.env, play: s.play }
}
