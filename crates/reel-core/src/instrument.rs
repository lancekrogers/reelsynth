use reel_dsp::{Env, Kind, Params, Play, Synth};

/// What a real-time audio callback drives: commands arrive between blocks, then a block of
/// interleaved frames is rendered. Neither may allocate, lock or block.
pub trait Render: Send + 'static {
    type Command: Send + 'static;

    fn apply(&mut self, cmd: Self::Command);

    /// Fills `out` (interleaved, `channels` per frame) with the next frames.
    fn render(&mut self, out: &mut [f32], channels: usize);
}

/// A command to the instrument from the panel, a MIDI thread or a test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    NoteOn {
        note: u8,
        velocity: f32,
    },
    NoteOff {
        note: u8,
    },
    /// Pitch bend from -1 to 1, scaled by the sound's bend range.
    Bend(f32),
    /// The sound the keys play from now on: engine, its four values, envelope and play settings.
    Sound {
        engine: Kind,
        params: Params,
        env: Env,
        play: Play,
    },
    AllNotesOff,
    /// A command to the tape; the instrument alone ignores it.
    Tape(reel_tape::TapeCmd),
}

/// Largest block rendered at once; longer device buffers are rendered in pieces.
pub const MAX_BLOCK: usize = 1024;

/// The playing instrument: one voice pool per engine, made up front so changing the sound or
/// the engine allocates nothing. A pool whose engine is no longer selected keeps rendering until
/// its last voice has died away, so a swap never cuts a ringing note.
pub struct Instrument {
    synths: [Synth; 3],
    current: usize,
    mono: Vec<f32>,
    sum: Vec<f32>,
    rate: f32,
}

fn index(kind: Kind) -> usize {
    Kind::ALL.iter().position(|k| *k == kind).unwrap_or(0)
}

impl Instrument {
    pub fn new(rate: f32) -> Self {
        let env = Env { attack: 0.005, decay: 0.3, sustain: 0.7, release: 0.3 };
        let synths = Kind::ALL.map(|k| Synth::new(k, crate::sound::default_params(k), env, rate));
        Instrument { synths, current: 0, mono: vec![0.0; MAX_BLOCK], sum: vec![0.0; MAX_BLOCK], rate }
    }

    /// An instrument already playing `sound`.
    pub fn with_sound(rate: f32, sound: &crate::Sound) -> Self {
        let mut i = Instrument::new(rate);
        i.apply(Command::Sound { engine: sound.engine, params: sound.params, env: sound.env, play: sound.play });
        i
    }

    pub fn rate(&self) -> f32 {
        self.rate
    }

    pub fn engine(&self) -> Kind {
        self.synths[self.current].kind()
    }

    pub fn synth(&self) -> &Synth {
        &self.synths[self.current]
    }

    pub fn active_voices(&self) -> usize {
        self.synths.iter().map(Synth::active_voices).sum()
    }
}

impl Render for Instrument {
    type Command = Command;

    fn apply(&mut self, cmd: Command) {
        match cmd {
            Command::NoteOn { note, velocity } => {
                let v = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { 1.0 };
                self.synths[self.current].note_on(note.min(127), v);
            }
            Command::NoteOff { note } => {
                for s in &mut self.synths {
                    s.note_off(note);
                }
            }
            Command::Bend(b) => {
                for s in &mut self.synths {
                    s.set_bend(b);
                }
            }
            Command::Sound { engine, params, env, play } => {
                let next = index(engine);
                if next != self.current {
                    self.synths[self.current].all_notes_off();
                    self.current = next;
                }
                let s = &mut self.synths[next];
                s.params = params;
                s.env = env;
                s.set_play(play);
            }
            Command::AllNotesOff => {
                for s in &mut self.synths {
                    s.all_notes_off();
                }
            }
            Command::Tape(_) => {}
        }
    }

    fn render(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        for chunk in out.chunks_mut(MAX_BLOCK * channels) {
            let frames = chunk.len() / channels;
            let sum = &mut self.sum[..frames];
            sum.fill(0.0);
            for (i, s) in self.synths.iter_mut().enumerate() {
                if i != self.current && s.active_voices() == 0 {
                    continue;
                }
                let mono = &mut self.mono[..frames];
                s.render(mono);
                for (a, b) in sum.iter_mut().zip(mono.iter()) {
                    *a += *b;
                }
            }
            for (frame, x) in chunk.chunks_mut(channels).zip(sum.iter()) {
                frame.fill(*x);
            }
        }
    }
}
