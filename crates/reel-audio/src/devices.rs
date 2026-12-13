use cpal::SupportedBufferSize;
use cpal::traits::{DeviceTrait, HostTrait};

/// A device as listed: `id` picks it again on the next run, `label` is what is shown, and
/// `detail` says what it offers (rate, channels, buffer range).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceEntry {
    pub id: String,
    pub label: String,
    pub detail: String,
    /// Input channels it offers (inputs only).
    pub channels: u16,
}

impl DeviceEntry {
    pub fn named(id: &str, label: &str) -> DeviceEntry {
        DeviceEntry { id: id.into(), label: label.into(), detail: String::new(), channels: 2 }
    }
}

/// Equal labels get their id after them, so every entry reads differently.
pub fn disambiguate(devices: &mut [DeviceEntry]) {
    let labels: Vec<String> = devices.iter().map(|d| d.label.clone()).collect();
    for d in devices.iter_mut() {
        if labels.iter().filter(|l| **l == d.label).count() > 1 {
            d.label = format!("{} [{}]", d.label, d.id);
        }
    }
}

fn entry(d: &cpal::Device, config: Option<cpal::SupportedStreamConfig>) -> Option<DeviceEntry> {
    let id = d.id().ok()?.to_string();
    let label = d.description().map(|x| x.name().to_string()).unwrap_or_else(|_| id.clone());
    let (detail, channels) = match config {
        Some(c) => {
            let buffer = match c.buffer_size() {
                SupportedBufferSize::Range { min, max } => format!(", buffer {min}-{max}"),
                SupportedBufferSize::Unknown => String::new(),
            };
            (format!("{} Hz, {} ch{buffer}", c.sample_rate(), c.channels()), c.channels())
        }
        None => ("no usable format".into(), 0),
    };
    Some(DeviceEntry { id, label, detail, channels })
}

/// The output devices of the default host. Lists only; opens nothing.
pub fn list_outputs() -> Result<Vec<DeviceEntry>, String> {
    let host = cpal::default_host();
    let devices = host.output_devices().map_err(|e| e.to_string())?;
    let mut out: Vec<DeviceEntry> = devices.filter_map(|d| entry(&d, d.default_output_config().ok())).collect();
    disambiguate(&mut out);
    Ok(out)
}

/// The input devices of the default host. Lists only; opens nothing.
pub fn list_inputs() -> Result<Vec<DeviceEntry>, String> {
    let host = cpal::default_host();
    let devices = host.input_devices().map_err(|e| e.to_string())?;
    let mut out: Vec<DeviceEntry> = devices.filter_map(|d| entry(&d, d.default_input_config().ok())).collect();
    disambiguate(&mut out);
    Ok(out)
}
