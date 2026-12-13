use crate::instrument::{Command, Instrument, MAX_BLOCK, Render};
use crate::samples::SampleFeed;
use reel_dsp::Frame;
use reel_tape::Transport;
use reel_tape::live::LiveAudio;

/// The instrument played into the tape: the keys' sound is recorded when a track records and
/// heard with the tape's playback.
pub struct Machine {
    instrument: Instrument,
    tape: Transport,
    live: Vec<f32>,
    keys: Vec<Frame>,
    mixed: Vec<Frame>,
    samples: Option<SampleFeed>,
}

impl Machine {
    pub fn new(rate: f32, tape: LiveAudio) -> Machine {
        Machine {
            instrument: Instrument::new(rate),
            tape: Transport::new(rate, tape),
            live: vec![0.0; MAX_BLOCK * 2],
            keys: vec![[0.0; 2]; MAX_BLOCK],
            mixed: vec![[0.0; 2]; MAX_BLOCK],
            samples: None,
        }
    }

    /// The same machine taking recordings for its samplers from `feed`.
    pub fn with_samples(mut self, feed: SampleFeed) -> Machine {
        self.samples = Some(feed);
        self
    }

    pub fn instrument(&self) -> &Instrument {
        &self.instrument
    }

    pub fn transport(&self) -> &Transport {
        &self.tape
    }
}

impl Render for Machine {
    type Command = Command;

    fn apply(&mut self, cmd: Command) {
        if let Some(feed) = &mut self.samples {
            feed.poll(&mut self.instrument);
        }
        match cmd {
            Command::Tape(c) => self.tape.apply(c),
            c => self.instrument.apply(c),
        }
    }

    fn render(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        if let Some(feed) = &mut self.samples {
            feed.poll(&mut self.instrument);
        }
        for chunk in out.chunks_mut(MAX_BLOCK * channels) {
            let frames = chunk.len() / channels;
            let live = &mut self.live[..frames * 2];
            self.instrument.render(live, 2);
            for (k, f) in self.keys[..frames].iter_mut().zip(live.as_chunks::<2>().0) {
                *k = [f[0], f[1]];
            }
            self.tape.process(&self.keys[..frames], &mut self.mixed[..frames]);
            if let Some(feed) = &mut self.samples {
                feed.tap(&self.mixed[..frames]);
            }
            for (frame, m) in chunk.chunks_mut(channels).zip(&self.mixed[..frames]) {
                if channels == 1 {
                    frame[0] = 0.5 * (m[0] + m[1]);
                    continue;
                }
                for (c, x) in frame.iter_mut().enumerate() {
                    *x = m[c % 2];
                }
            }
        }
    }
}
