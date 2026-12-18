//! One voice's oscillator, whichever engine it belongs to.

use crate::bits::BitVoice;
use crate::dual::DualVoice;
use crate::fm::FmVoice;
use crate::layers::LayersVoice;
use crate::noisy::NoisyVoice;
use crate::phase::PhaseVoice;
use crate::pulse_pair::PulsePairVoice;
use crate::shaper::ShaperVoice;
use crate::spectral::SpectralVoice;
use crate::stack::StackVoice;
use crate::string::StringVoice;
use crate::two_tone::ToneVoice;
use crate::vocoder::CarrierVoice;
use crate::{Kind, Params, note_hz};

// Voices live inline in a fixed pool; boxing would allocate on every note.
#[allow(clippy::large_enum_variant)]
pub(crate) enum Osc {
    Fm(FmVoice),
    String(StringVoice),
    Phase(PhaseVoice),
    Dual(DualVoice),
    Stack(StackVoice),
    Shaper(ShaperVoice),
    PulsePair(PulsePairVoice),
    Spectral(SpectralVoice),
    Bits(BitVoice),
    Layers(LayersVoice),
    Noisy(NoisyVoice),
    Carrier(CarrierVoice),
    Tone(ToneVoice),
}

impl Osc {
    /// A silent voice of `kind`, with any memory it needs made now.
    pub(crate) fn idle(kind: Kind, sr: f32) -> Self {
        let p = [0.0; 4];
        match kind {
            Kind::Fm | Kind::Sampler | Kind::Drums | Kind::InputProcessor => Osc::Fm(FmVoice::new(60, &p, sr)),
            Kind::String => Osc::String(StringVoice::with_capacity(sr)),
            Kind::Phase => Osc::Phase(PhaseVoice::new(60, &p, sr)),
            Kind::Dual => Osc::Dual(DualVoice::new(60, &p, sr)),
            Kind::Stack => Osc::Stack(StackVoice::new(60, &p, sr)),
            Kind::Shaper => Osc::Shaper(ShaperVoice::new(60, &p, sr)),
            Kind::PulsePair => Osc::PulsePair(PulsePairVoice::new(60, &p, sr)),
            Kind::Spectral => Osc::Spectral(SpectralVoice::new(60, &p, sr)),
            Kind::Bits => Osc::Bits(BitVoice::idle(sr)),
            Kind::Layers => Osc::Layers(LayersVoice::new(60, &p, &p, sr)),
            Kind::Noisy => Osc::Noisy(NoisyVoice::new(60, &p, sr, 0)),
            Kind::Vocoder => Osc::Carrier(CarrierVoice::new(60, sr, 0)),
            Kind::TwoTone => Osc::Tone(ToneVoice::new(sr, 0)),
        }
    }

    /// Starts `note` from the beginning, reusing the voice's memory.
    pub(crate) fn start(&mut self, note: u8, p: &Params, shifted: &Params, sr: f32, seed: u64) {
        match self {
            Osc::Fm(v) => *v = FmVoice::new(note, p, sr),
            Osc::String(v) => v.start(note, p, sr, seed),
            Osc::Phase(v) => *v = PhaseVoice::new(note, p, sr),
            Osc::Dual(v) => *v = DualVoice::new(note, p, sr),
            Osc::Stack(v) => *v = StackVoice::new(note, p, sr),
            Osc::Shaper(v) => *v = ShaperVoice::new(note, p, sr),
            Osc::PulsePair(v) => *v = PulsePairVoice::new(note, p, sr),
            Osc::Spectral(v) => *v = SpectralVoice::new(note, p, sr),
            Osc::Bits(v) => v.start(note, p, sr, seed),
            Osc::Layers(v) => *v = LayersVoice::new(note, p, shifted, sr),
            Osc::Noisy(v) => *v = NoisyVoice::new(note, p, sr, seed),
            Osc::Carrier(v) => *v = CarrierVoice::new(note, sr, seed),
            Osc::Tone(v) => *v = ToneVoice::new(sr, seed),
        }
    }

    /// Strikes a sounding voice again at `hz` without resetting its phase. The pulse pair's
    /// sweep runs on; the other engines left alone have nothing that follows the strike.
    pub(crate) fn retrigger(&mut self, hz: f64, p: &Params, seed: u64) {
        match self {
            Osc::Fm(v) => v.retrigger(),
            Osc::Phase(v) => v.retrigger(),
            Osc::Stack(v) => v.retrigger(),
            Osc::Layers(v) => v.retrigger(),
            Osc::String(v) => v.retrigger(hz, p, seed),
            Osc::Dual(_)
            | Osc::Shaper(_)
            | Osc::PulsePair(_)
            | Osc::Spectral(_)
            | Osc::Bits(_)
            | Osc::Noisy(_)
            | Osc::Carrier(_)
            | Osc::Tone(_) => {}
        }
    }

    pub(crate) fn set_machine(&mut self, machine: u64) {
        if let Osc::Bits(v) = self {
            v.set_machine(machine);
        }
    }

    pub(crate) fn offset(&mut self, cycles: f64) {
        match self {
            Osc::Fm(v) => v.offset(cycles),
            Osc::Phase(v) => v.offset(cycles),
            Osc::Dual(v) => v.offset(cycles),
            Osc::Stack(v) => v.offset(cycles),
            Osc::Shaper(v) => v.offset(cycles),
            Osc::PulsePair(v) => v.offset(cycles),
            Osc::Spectral(v) => v.offset(cycles),
            Osc::Bits(v) => v.offset(cycles),
            Osc::Layers(v) => v.offset(cycles),
            Osc::Noisy(v) => v.offset(cycles),
            Osc::Carrier(v) => v.offset(cycles),
            Osc::String(v) => v.offset(cycles),
            // A drum key plays one voice, never a spread of them.
            Osc::Tone(_) => {}
        }
    }

    pub(crate) fn set_pitch(&mut self, base: f64, pitch: f64) {
        let ratio = 2f64.powf((pitch - base) / 12.0);
        match self {
            Osc::Fm(v) => v.set_ratio(ratio),
            Osc::Phase(v) => v.set_ratio(ratio),
            Osc::Dual(v) => v.set_ratio(ratio),
            Osc::Stack(v) => v.set_ratio(ratio),
            Osc::Shaper(v) => v.set_ratio(ratio),
            Osc::PulsePair(v) => v.set_ratio(ratio),
            Osc::Spectral(v) => v.set_ratio(ratio),
            Osc::Bits(v) => v.set_ratio(ratio),
            Osc::Layers(v) => v.set_ratio(ratio),
            Osc::Noisy(v) => v.set_ratio(ratio),
            Osc::Carrier(v) => v.set_ratio(ratio),
            Osc::Tone(v) => v.set_ratio(ratio),
            Osc::String(v) => v.retune(note_hz(base as f32) as f64 * ratio),
        }
    }

    /// One sample: the middle of the stereo field and its side.
    #[inline]
    pub(crate) fn tick(&mut self, p: &Params, shifted: &Params) -> (f32, f32) {
        match self {
            Osc::Fm(v) => (v.tick(p), 0.0),
            Osc::String(v) => (v.tick(p), 0.0),
            Osc::Phase(v) => (v.tick(p), 0.0),
            Osc::Dual(v) => v.tick(p),
            Osc::Stack(v) => (v.tick(p), 0.0),
            Osc::Shaper(v) => (v.tick(p), 0.0),
            Osc::PulsePair(v) => (v.tick(p), 0.0),
            Osc::Spectral(v) => (v.tick(p), 0.0),
            Osc::Bits(v) => (v.tick(p), 0.0),
            Osc::Layers(v) => (v.tick(p, shifted), 0.0),
            Osc::Noisy(v) => (v.tick(p), 0.0),
            Osc::Carrier(v) => (v.tick(p), 0.0),
            Osc::Tone(v) => (v.tick(p, shifted), 0.0),
        }
    }
}
