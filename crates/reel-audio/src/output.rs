use crate::engine::{Engine, Senders, Status, engine_pair};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig, SupportedBufferSize};
use reel_core::{MAX_BLOCK, Render};
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OutputOptions {
    /// The device's stable id; None is the system default.
    pub device: Option<String>,
    /// Requested buffer in frames; the device default is used if it is refused.
    pub buffer_frames: Option<u32>,
    /// Channels wanted, when more than the device opens with by itself may be needed; it opens
    /// as it would without this if it has not that many.
    pub channels: Option<u16>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OutputInfo {
    pub host: String,
    pub id: String,
    pub device: String,
    pub sample_rate: u32,
    pub channels: u16,
    /// More channels were opened than the device opens with by itself.
    pub widened: bool,
    /// The most channels the device offers at this rate and format.
    pub widest: u16,
    pub format: String,
    /// What was asked for: a frame count or "default".
    pub requested_buffer: String,
    /// What the stream reports, if it can.
    pub buffer_frames: Option<u32>,
    /// Set when the requested buffer was refused and the default was used.
    pub fallback: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AudioError {
    NoDevice,
    /// The chosen device is not connected; it is never replaced by another.
    Missing(String),
    Config(String),
    Build(String),
    Play(String),
    UnsupportedFormat(String),
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioError::NoDevice => write!(f, "no output device found"),
            AudioError::Missing(id) => write!(f, "the chosen output is not connected ({id})"),
            AudioError::Config(e) => write!(f, "output settings: {e}"),
            AudioError::Build(e) => write!(f, "open output: {e}"),
            AudioError::Play(e) => write!(f, "start output: {e}"),
            AudioError::UnsupportedFormat(e) => write!(f, "unsupported sample format {e}"),
        }
    }
}

impl std::error::Error for AudioError {}

/// A running output stream; audio stops when it is dropped.
pub struct Output {
    _stream: cpal::Stream,
    pub info: OutputInfo,
    pub status: Arc<Status>,
    lost: Arc<AtomicBool>,
}

impl Output {
    /// The system closed the stream, as Android does when headphones come or go.
    pub fn lost(&self) -> bool {
        self.lost.load(Relaxed)
    }
}

fn find_output(host: &cpal::Host, id: Option<&str>) -> Result<cpal::Device, AudioError> {
    match id {
        None => host.default_output_device().ok_or(AudioError::NoDevice),
        Some(id) => cpal::DeviceId::from_str(id)
            .ok()
            .and_then(|d| host.device_by_id(&d))
            .ok_or_else(|| AudioError::Missing(id.to_string())),
    }
}

/// The channels to open a device with that opens with `own` by itself: those, or the fewest of
/// `offered` that are enough for what is `asked`.
pub fn channels_to_open(own: u16, asked: Option<u16>, offered: &[u16]) -> u16 {
    let Some(asked) = asked.filter(|n| *n > own) else { return own };
    offered.iter().copied().filter(|n| *n >= asked).min().unwrap_or(own)
}

/// The channel counts `device` offers at the rate and format it opens with.
fn offered(device: &cpal::Device, own: &cpal::SupportedStreamConfig) -> Vec<u16> {
    let Ok(configs) = device.supported_output_configs() else { return Vec::new() };
    let rates = |c: &cpal::SupportedStreamConfigRange| c.min_sample_rate()..=c.max_sample_rate();
    configs
        .filter(|c| c.sample_format() == own.sample_format() && rates(c).contains(&own.sample_rate()))
        .map(|c| c.channels())
        .collect()
}

/// Opens the chosen output and plays what `make` builds for the stream's rate through it.
pub fn start_output<R: Render>(
    make: &mut dyn FnMut(u32) -> R,
    opts: &OutputOptions,
) -> Result<(Senders<R::Command>, Output), AudioError> {
    let host = cpal::default_host();
    let device = find_output(&host, opts.device.as_deref())?;
    let name = device.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "unknown".into());
    let id = device.id().map(|d| d.to_string()).unwrap_or_default();
    let supported = device.default_output_config().map_err(|e| AudioError::Config(e.to_string()))?;
    let format = supported.sample_format();
    let base = supported.config();
    let mut info = OutputInfo {
        host: host.id().name().to_string(),
        id,
        device: name,
        sample_rate: base.sample_rate,
        channels: base.channels,
        widened: false,
        widest: base.channels,
        format: format!("{format}"),
        requested_buffer: "default".into(),
        buffer_frames: None,
        fallback: None,
    };
    let offered = offered(&device, &supported);
    info.widest = offered.iter().copied().fold(base.channels, u16::max);
    let channels = channels_to_open(base.channels, opts.channels, &offered);
    let mut attempts = vec![BufferSize::Default];
    if let Some(frames) = opts.buffer_frames {
        info.requested_buffer = frames.to_string();
        let in_range = match supported.buffer_size() {
            SupportedBufferSize::Range { min, max } => (*min..=*max).contains(&frames),
            SupportedBufferSize::Unknown => true,
        };
        if in_range {
            attempts.insert(0, BufferSize::Fixed(frames));
        } else {
            info.fallback = Some(format!("{frames} frames is outside the device's range"));
        }
    }
    let mut last = None;
    let own = attempts.clone().into_iter().map(|b| (base.channels, b));
    let wide = attempts.into_iter().map(|b| (channels, b)).filter(|(n, _)| *n != base.channels);
    for (channels, buffer_size) in wide.chain(own) {
        let config = StreamConfig { channels, buffer_size, ..base };
        let (senders, engine) = engine_pair(make(config.sample_rate));
        let status = engine.status().clone();
        status.set_rate(config.sample_rate);
        let lost = Arc::new(AtomicBool::new(false));
        match build(&device, &config, format, engine, (status.clone(), lost.clone())) {
            Ok(stream) => {
                stream.play().map_err(|e| AudioError::Play(e.to_string()))?;
                (info.channels, info.widened) = (channels, channels != base.channels);
                info.buffer_frames = stream.buffer_size().ok();
                return Ok((senders, Output { _stream: stream, info, status, lost }));
            }
            Err(e) => {
                if matches!(buffer_size, BufferSize::Fixed(_)) {
                    info.fallback = Some(format!("fixed buffer refused: {e}"));
                }
                last = Some(e);
            }
        }
    }
    Err(last.unwrap_or(AudioError::NoDevice))
}

fn build<R: Render>(
    device: &cpal::Device,
    config: &StreamConfig,
    format: SampleFormat,
    engine: Engine<R>,
    watch: (Arc<Status>, Arc<AtomicBool>),
) -> Result<cpal::Stream, AudioError> {
    match format {
        SampleFormat::F32 => build_typed::<f32, R>(device, config, engine, watch),
        SampleFormat::I16 => build_typed::<i16, R>(device, config, engine, watch),
        SampleFormat::I32 => build_typed::<i32, R>(device, config, engine, watch),
        SampleFormat::U16 => build_typed::<u16, R>(device, config, engine, watch),
        SampleFormat::F64 => build_typed::<f64, R>(device, config, engine, watch),
        other => Err(AudioError::UnsupportedFormat(format!("{other}"))),
    }
}

fn build_typed<T, R>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut engine: Engine<R>,
    (status, lost): (Arc<Status>, Arc<AtomicBool>),
) -> Result<cpal::Stream, AudioError>
where
    T: SizedSample + FromSample<f32> + 'static,
    R: Render,
{
    let channels = config.channels as usize;
    let mut scratch = vec![0.0f32; MAX_BLOCK * channels.max(1)];
    let mut raised = false;
    let on_error = move |e: cpal::Error| {
        status.note_stream_error();
        if matches!(e.kind(), ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated) {
            lost.store(true, Relaxed);
        }
    };
    device
        .build_output_stream(
            *config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                if !raised {
                    raised = true;
                    let p = crate::priority::raise();
                    engine.status().note_priority(p);
                }
                write_converted(&mut engine, &mut scratch, data, channels)
            },
            on_error,
            None,
        )
        .map_err(|e| AudioError::Build(e.to_string()))
}

/// Renders through the f32 engine in scratch-sized pieces and converts to the device format.
pub fn write_converted<T: FromSample<f32>, R: Render>(
    engine: &mut Engine<R>,
    scratch: &mut [f32],
    data: &mut [T],
    channels: usize,
) {
    let channels = channels.max(1);
    let chunk = (scratch.len() / channels) * channels;
    if chunk == 0 {
        return;
    }
    for out in data.chunks_mut(chunk) {
        let tmp = &mut scratch[..out.len()];
        engine.process(tmp, channels);
        for (o, &s) in out.iter_mut().zip(tmp.iter()) {
            *o = T::from_sample_(s);
        }
    }
}
