//! One voice's oscillator, whichever engine it belongs to.

use crate::dual::DualVoice;
use crate::fm::FmVoice;
use crate::phase::PhaseVoice;
use crate::string::StringVoice;
use crate::{Kind, Params, note_hz};

// Voices live inline in a fixed pool; boxing would allocate on every note.
#[allow(clippy::large_enum_variant)]
pub(crate) enum Osc {
    Fm(FmVoice),
    String(StringVoice),
    Phase(PhaseVoice),
    Dual(DualVoice),
}

impl Osc {
    /// A silent voice of `kind`, with any memory it needs made now.
    pub(crate) fn idle(kind: Kind, sr: f32) -> Self {
        let p = [0.0; 4];
        match kind {
            Kind::Fm | Kind::Sampler | Kind::Drums => Osc::Fm(FmVoice::new(60, &p, sr)),
            Kind::String => Osc::String(StringVoice::with_capacity(sr)),
            Kind::Phase => Osc::Phase(PhaseVoice::new(60, &p, sr)),
            Kind::Dual => Osc::Dual(DualVoice::new(60, &p, sr)),
        }
    }

    /// Starts `note` from the beginning, reusing the voice's memory.
    pub(crate) fn start(&mut self, note: u8, p: &Params, sr: f32, seed: u64) {
        match self {
            Osc::Fm(v) => *v = FmVoice::new(note, p, sr),
            Osc::String(v) => v.start(note, p, sr, seed),
            Osc::Phase(v) => *v = PhaseVoice::new(note, p, sr),
            Osc::Dual(v) => *v = DualVoice::new(note, p, sr),
        }
    }

    /// Strikes a sounding voice again at `hz` without resetting its phase.
    pub(crate) fn retrigger(&mut self, hz: f64, p: &Params, seed: u64) {
        match self {
            Osc::Fm(v) => v.retrigger(),
            Osc::Phase(v) => v.retrigger(),
            Osc::Dual(_) => {}
            Osc::String(v) => v.retrigger(hz, p, seed),
        }
    }

    pub(crate) fn offset(&mut self, cycles: f64) {
        match self {
            Osc::Fm(v) => v.offset(cycles),
            Osc::Phase(v) => v.offset(cycles),
            Osc::Dual(v) => v.offset(cycles),
            Osc::String(v) => v.offset(cycles),
        }
    }

    pub(crate) fn set_pitch(&mut self, base: f64, pitch: f64) {
        let ratio = 2f64.powf((pitch - base) / 12.0);
        match self {
            Osc::Fm(v) => v.set_ratio(ratio),
            Osc::Phase(v) => v.set_ratio(ratio),
            Osc::Dual(v) => v.set_ratio(ratio),
            Osc::String(v) => v.retune(note_hz(base as f32) as f64 * ratio),
        }
    }

    /// One sample: the middle of the stereo field and its side.
    #[inline]
    pub(crate) fn tick(&mut self, p: &Params) -> (f32, f32) {
        match self {
            Osc::Fm(v) => (v.tick(p), 0.0),
            Osc::String(v) => (v.tick(p), 0.0),
            Osc::Phase(v) => (v.tick(p), 0.0),
            Osc::Dual(v) => v.tick(p),
        }
    }
}
