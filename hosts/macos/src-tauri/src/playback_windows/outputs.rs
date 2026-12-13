//! Audio output devices (design §17): the active render endpoints, the system default, and the
//! WASAPI client a player opens on one of them.

use crate::models::{PlaybackOutput, PlaybackOutputKind};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{
    eConsole, eRender, DigitalAudioDisplayDevice, EndpointFormFactor, Headphones, Headset,
    IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, Speakers, DEVICE_STATE_ACTIVE,
    PKEY_AudioEndpoint_FormFactor,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantToStringAlloc, PropVariantToUInt32};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ};

pub(crate) fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn take_string(text: PWSTR) -> Option<String> {
    if text.is_null() {
        return None;
    }
    let value = unsafe { text.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(text.as_ptr().cast())) };
    value
}

pub(crate) fn device_id(device: &IMMDevice) -> Option<String> {
    take_string(unsafe { device.GetId() }.ok()?)
}

fn describe(device: &IMMDevice) -> Option<PlaybackOutput> {
    let id = device_id(device)?;
    let store = unsafe { device.OpenPropertyStore(STGM_READ) }.ok()?;
    let name = unsafe { store.GetValue(&PKEY_Device_FriendlyName) }
        .ok()
        .and_then(|value| take_string(unsafe { PropVariantToStringAlloc(&value) }.ok()?))
        .filter(|name| !name.trim().is_empty())?;
    let form = unsafe { store.GetValue(&PKEY_AudioEndpoint_FormFactor) }
        .ok()
        .and_then(|value| unsafe { PropVariantToUInt32(&value) }.ok())
        .map(|value| EndpointFormFactor(value as i32));
    let kind = match form {
        Some(form) if form == Headphones || form == Headset => PlaybackOutputKind::Headphones,
        Some(form) if form == DigitalAudioDisplayDevice => PlaybackOutputKind::Display,
        Some(form) if form == Speakers => PlaybackOutputKind::Speaker,
        _ => PlaybackOutputKind::Other,
    };
    Some(PlaybackOutput { id, name, kind })
}

/// Every active output, sorted by name. `None` when the device list cannot be read.
pub(crate) fn list() -> Option<Vec<PlaybackOutput>> {
    super::com::ensure();
    let enumerator = enumerator().ok()?;
    let collection = unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }.ok()?;
    let count = unsafe { collection.GetCount() }.ok()?;
    let mut outputs: Vec<PlaybackOutput> = (0..count)
        .filter_map(|index| unsafe { collection.Item(index) }.ok())
        .filter_map(|device| describe(&device))
        .collect();
    outputs.sort_by_key(|output| output.name.to_lowercase());
    Some(outputs)
}

pub(crate) fn default_id() -> Option<String> {
    super::com::ensure();
    let enumerator = enumerator().ok()?;
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }.ok()?;
    device_id(&device)
}

/// The device a player should open: the chosen one if it is still there, else the default.
pub(crate) fn open(identifier: Option<&str>) -> windows::core::Result<IMMDevice> {
    let enumerator = enumerator()?;
    if let Some(identifier) = identifier {
        let wide: Vec<u16> = identifier.encode_utf16().chain([0]).collect();
        if let Ok(device) = unsafe { enumerator.GetDevice(PCWSTR(wide.as_ptr())) } {
            if unsafe { device.GetState() }.is_ok_and(|state| state == DEVICE_STATE_ACTIVE) {
                return Ok(device);
            }
        }
    }
    unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
}
