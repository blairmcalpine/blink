//! `CoreAudio` endpoint enumeration for macOS `--settings`.

use std::ptr::{self, NonNull};

use objc2_core_audio::{
    AudioDeviceID, AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize,
    AudioObjectPropertyAddress, kAudioDevicePropertyDeviceUID, kAudioDevicePropertyStreams,
    kAudioDevicePropertyTransportType, kAudioDeviceTransportTypeBluetooth,
    kAudioDeviceTransportTypeBluetoothLE, kAudioHardwarePropertyDefaultInputDevice,
    kAudioHardwarePropertyDefaultOutputDevice, kAudioHardwarePropertyDevices,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyName, kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyScopeInput, kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject,
};
use objc2_core_foundation::{CFRetained, CFString};

use crate::{AudioDevice, AudioDeviceKind, AudioError};

/// Lists active output or input endpoints via `CoreAudio`.
///
/// # Errors
///
/// Returns [`AudioError::Mac`] if `CoreAudio` fails to query the device list.
pub(super) fn list_devices(kind: AudioDeviceKind) -> Result<Vec<AudioDevice>, AudioError> {
    let default_id = default_device(kind);
    let scope = match kind {
        AudioDeviceKind::Output => kAudioObjectPropertyScopeOutput,
        AudioDeviceKind::Input => kAudioObjectPropertyScopeInput,
    };
    let addr = AudioObjectPropertyAddress {
        mSelector: kAudioHardwarePropertyDevices,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut size: u32 = 0;
    // SAFETY: queries the byte length of the system device ID array.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            u32::try_from(kAudioObjectSystemObject).unwrap_or(1),
            NonNull::from(&addr),
            0,
            ptr::null(),
            NonNull::from(&mut size),
        )
    };
    if status != 0 {
        return Err(AudioError::Mac {
            context: "query CoreAudio device list size",
            message: format!("OSStatus {status}"),
        });
    }
    let count = usize::try_from(size).unwrap_or(0) / std::mem::size_of::<AudioDeviceID>();
    let mut ids = vec![0_u32; count];
    if count == 0 {
        return Ok(Vec::new());
    }
    // SAFETY: `ids` has capacity for `size` bytes of `AudioDeviceID`s.
    let status = unsafe {
        AudioObjectGetPropertyData(
            u32::try_from(kAudioObjectSystemObject).unwrap_or(1),
            NonNull::from(&addr),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::new(ids.as_mut_ptr().cast()).ok_or_else(|| AudioError::Mac {
                context: "query CoreAudio device list",
                message: "null buffer".to_owned(),
            })?,
        )
    };
    if status != 0 {
        return Err(AudioError::Mac {
            context: "query CoreAudio device list",
            message: format!("OSStatus {status}"),
        });
    }

    let mut devices = Vec::new();
    for id in ids {
        if !has_streams(id, scope) {
            continue;
        }
        let Some(uid) = read_cf_string(id, kAudioDevicePropertyDeviceUID) else {
            continue;
        };
        let name = read_cf_string(id, kAudioObjectPropertyName).unwrap_or_else(|| uid.clone());
        devices.push(AudioDevice {
            id: uid,
            name,
            is_default: default_id == Some(id),
            is_bluetooth_hands_free: is_bluetooth_device(id),
        });
    }
    Ok(devices)
}

/// Returns `true` if the current default input device uses Bluetooth
/// transport, where opening the mic switches A2DP headsets into low-quality
/// HFP mode.
pub(super) fn default_input_is_bluetooth() -> bool {
    default_device(AudioDeviceKind::Input).is_some_and(is_bluetooth_device)
}

fn is_bluetooth_device(device: AudioDeviceID) -> bool {
    let addr = AudioObjectPropertyAddress {
        mSelector: kAudioDevicePropertyTransportType,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut transport: u32 = 0;
    let mut size = u32::try_from(std::mem::size_of::<u32>()).unwrap_or(4);
    // SAFETY: queries the `u32` transport type four-char code into `transport`.
    let status = unsafe {
        AudioObjectGetPropertyData(
            device,
            NonNull::from(&addr),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut transport).cast(),
        )
    };
    status == 0
        && (transport == kAudioDeviceTransportTypeBluetooth
            || transport == kAudioDeviceTransportTypeBluetoothLE)
}

fn default_device(kind: AudioDeviceKind) -> Option<AudioDeviceID> {
    let selector = match kind {
        AudioDeviceKind::Output => kAudioHardwarePropertyDefaultOutputDevice,
        AudioDeviceKind::Input => kAudioHardwarePropertyDefaultInputDevice,
    };
    let addr = AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut id: AudioDeviceID = 0;
    let mut size = u32::try_from(std::mem::size_of::<AudioDeviceID>()).unwrap_or(4);
    // SAFETY: queries the default device ID into `id`.
    let status = unsafe {
        AudioObjectGetPropertyData(
            u32::try_from(kAudioObjectSystemObject).unwrap_or(1),
            NonNull::from(&addr),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut id).cast(),
        )
    };
    (status == 0 && id != 0).then_some(id)
}

fn has_streams(device: AudioDeviceID, scope: u32) -> bool {
    let addr = AudioObjectPropertyAddress {
        mSelector: kAudioDevicePropertyStreams,
        mScope: scope,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut size: u32 = 0;
    // SAFETY: queries byte length of the device's stream list for `scope`.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            device,
            NonNull::from(&addr),
            0,
            ptr::null(),
            NonNull::from(&mut size),
        )
    };
    status == 0 && size > 0
}

fn read_cf_string(device: AudioDeviceID, selector: u32) -> Option<String> {
    let addr = AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut raw: *const CFString = ptr::null();
    let mut size = u32::try_from(std::mem::size_of::<*const CFString>()).unwrap_or(8);
    // SAFETY: `CoreAudio` writes a retained `CFStringRef` into `raw` on success.
    let status = unsafe {
        AudioObjectGetPropertyData(
            device,
            NonNull::from(&addr),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut raw).cast(),
        )
    };
    if status != 0 || raw.is_null() {
        return None;
    }
    let ptr = NonNull::new(raw.cast_mut())?;
    // SAFETY: `AudioObjectGetPropertyData` returns a +1 retained `CFStringRef`
    // for string properties (caller owns and must release).
    let cf = unsafe { CFRetained::from_raw(ptr) };
    Some(cf.to_string())
}
