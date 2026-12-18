//! Synthesis engines, envelopes and signal analysis.

pub mod analysis;
mod decimate;
pub mod dual;
mod env;
mod fm;
pub mod fx;
pub mod interp;
pub mod lfo;
pub mod measure;
pub mod mix;
mod osc;
mod phase;
mod play;
pub mod sample;
pub mod sampler;
mod string;
mod synth;
pub mod wav;

pub use decimate::Decimator;
pub use env::{Adsr, Env, Stage};
pub use fm::{FM_RATIOS, Topology, ratio_from_param as fm_ratio};
pub use phase::PhaseVoice;
pub use play::{Play, PlayMode};
pub use synth::{
    Event, Kind, MAX_OVERSAMPLE, MAX_VOICES, Params, Synth, VELOCITY_CURVE, note_hz, render, render_frames,
    render_with, seconds,
};

pub type Frame = [f32; 2];
pub const SR: f32 = 44_100.0;

pub fn pan(mono: &[f32], pan: f32) -> Vec<Frame> {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    let (l, r) = (a.cos(), a.sin());
    mono.iter().map(|&x| [x * l, x * r]).collect()
}

pub fn left(frames: &[Frame]) -> Vec<f32> {
    frames.iter().map(|f| f[0]).collect()
}

pub fn mixdown(frames: &[Frame]) -> Vec<f32> {
    frames.iter().map(|f| 0.5 * (f[0] + f[1])).collect()
}
