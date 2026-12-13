//! Offline renders of a tape: the whole mix through the master section, as the callback plays
//! it from the start, and each track's raw takes.

use crate::mixer::{Master, Mix};
use reel_dsp::Frame;
use reel_tape::{CacheConfig, RATE, TRACKS, Tape};

/// Frames rendered at once, as the device callback is driven in tests.
const BLOCK: usize = 256;
/// Seconds added after the last take while the master effect is on, so its tail is kept.
pub const TAIL_SECONDS: f64 = 4.0;

/// Where the last take on any track ends, in tape frames (0 for an empty tape).
pub fn tape_end(tape: &Tape) -> i64 {
    (0..TRACKS).map(|t| tape.last_end(t)).max().unwrap_or(0).max(0)
}

/// The tape played from its start at normal speed through `mix`, at `rate` frames a second,
/// to the end of its last take (and the master effect's tail when it is on). Faults met
/// reading the tape are left on the tape.
pub fn mixdown(tape: &Tape, mix: &Mix, tempo: f64, rate: u32) -> Vec<Frame> {
    let ratio = RATE as f64 / rate.max(1) as f64;
    let mut frames = (tape_end(tape) as f64 / ratio).ceil() as usize;
    if mix.fx.on {
        frames += (TAIL_SECONDS * rate as f64) as usize;
    }
    let mut deck = tape.deck(CacheConfig::default());
    deck.jump_gains(mix.track_gains());
    let mut master = Master::new(rate as f32);
    let mut quiet = vec![[0.0; 2]; BLOCK];
    for _ in 0..rate as usize / BLOCK {
        quiet.fill([0.0; 2]);
        master.process(mix, tempo, &mut quiet, None);
    }
    let mut out = vec![[0.0; 2]; frames];
    let mut head = 0.0;
    for block in out.chunks_mut(BLOCK) {
        head = deck.read_block_loading(tape.store(), head, |_| ratio, block);
        master.process(mix, tempo, block, None);
    }
    tape.absorb(deck.take_faults());
    out
}

/// Track `track`'s takes from the start of the tape to `end`, as recorded: no level, style or
/// master. Fails on the first chunk that cannot be read.
pub fn track(tape: &Tape, track: usize, end: i64) -> Result<Vec<Frame>, String> {
    let tracks = tape.snapshot();
    let tr = tracks.get(track).ok_or_else(|| format!("there is no track {}", track + 1))?;
    let mut out = vec![[0.0; 2]; end.max(0) as usize];
    for (k, block) in out.chunks_mut(RATE as usize).enumerate() {
        tr.read_range(tape.store(), (k * RATE as usize) as i64, block)
            .map_err(|(id, e)| format!("reading track {} (chunk {}): {e}", track + 1, id.0))?;
    }
    Ok(out)
}
