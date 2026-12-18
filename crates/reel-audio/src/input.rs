//! Sound input for sampling and for the engines that work on a live input: opens the chosen input
//! by its stable id and passes stereo frames to the panel through one ring and to the audio
//! callback through another. Opened only when one of them needs it.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use rtrb::{Consumer, Producer, RingBuffer};
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

type Frame = [f32; 2];

/// Seconds of input the ring holds before the panel reads it.
const RING_SECONDS: usize = 2;

/// A running input; it stops when dropped.
pub struct Input {
    _stream: cpal::Stream,
    pub frames: Consumer<Frame>,
    /// The same frames for the audio callback, until it takes them.
    pub live: Option<Consumer<Frame>>,
    pub rate: u32,
    pub label: String,
    pub channels: u16,
    dropped: Arc<AtomicUsize>,
    failed: Arc<AtomicBool>,
}

impl Input {
    /// Frames the ring could not hold because the panel read too late.
    pub fn dropped(&self) -> usize {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Whether the device reported an error (unplugged, for one) since it opened.
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }
}

/// Opens input `id` (never another device when it is missing), reading channels `first` and
/// `first + 1` (counted from 1), or `first` on both sides of a one-channel device.
pub fn start_input(id: &str, first: u16) -> Result<Input, String> {
    let host = cpal::default_host();
    let device = cpal::DeviceId::from_str(id)
        .ok()
        .and_then(|d| host.device_by_id(&d))
        .ok_or_else(|| "the chosen input is not connected".to_string())?;
    let label = device.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "input".into());
    let supported = device.default_input_config().map_err(|e| format!("the input refused a format: {e}"))?;
    let format = supported.sample_format();
    let config = supported.config();
    let channels = config.channels;
    let (tx, rx) = RingBuffer::new(config.sample_rate as usize * RING_SECONDS);
    let (live_tx, live) = RingBuffer::new(config.sample_rate as usize * RING_SECONDS);
    let tx = [tx, live_tx];
    let dropped = Arc::new(AtomicUsize::new(0));
    let failed = Arc::new(AtomicBool::new(false));
    let first = (first.max(1) - 1).min(channels.saturating_sub(1)) as usize;
    let stream = match format {
        SampleFormat::F32 => build::<f32>(&device, &config, tx, first, (dropped.clone(), failed.clone())),
        SampleFormat::I16 => build::<i16>(&device, &config, tx, first, (dropped.clone(), failed.clone())),
        SampleFormat::I32 => build::<i32>(&device, &config, tx, first, (dropped.clone(), failed.clone())),
        SampleFormat::U16 => build::<u16>(&device, &config, tx, first, (dropped.clone(), failed.clone())),
        other => Err(format!("the input's {other} samples are not supported")),
    }?;
    stream.play().map_err(|e| format!("the input would not start: {e}"))?;
    Ok(Input {
        _stream: stream,
        frames: rx,
        live: Some(live),
        rate: config.sample_rate,
        label,
        channels,
        dropped,
        failed,
    })
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    [mut tx, mut live]: [Producer<Frame>; 2],
    first: usize,
    (dropped, failed): (Arc<AtomicUsize>, Arc<AtomicBool>),
) -> Result<cpal::Stream, String>
where
    T: SizedSample + 'static,
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    let second = if first + 1 < channels { first + 1 } else { first };
    device
        .build_input_stream(
            *config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                for f in data.chunks(channels) {
                    let l = f.get(first).map_or(0.0, |x| f32::from_sample_(*x));
                    let r = f.get(second).map_or(l, |x| f32::from_sample_(*x));
                    // Full only while no engine reads it.
                    let _ = live.push([l, r]);
                    if tx.push([l, r]).is_err() {
                        dropped.fetch_add(1, Ordering::Relaxed);
                    }
                }
            },
            move |_err| failed.store(true, Ordering::Relaxed),
            None,
        )
        .map_err(|e| format!("the input could not be opened: {e}"))
}
