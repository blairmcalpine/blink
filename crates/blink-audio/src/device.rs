//! Audio endpoint descriptions for device selection.

/// Direction of an audio endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioDeviceKind {
    /// Playback (render) endpoint, captured via WASAPI loopback.
    Output,
    /// Recording (capture) endpoint, such as a microphone.
    Input,
}

/// One active Windows audio endpoint, for picking a device in settings.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AudioDevice {
    /// Stable WASAPI endpoint identifier (`IMMDevice::GetId`), saved in config.
    pub id: String,
    /// Friendly name shown in Windows Sound settings (`PKEY_Device_FriendlyName`).
    pub name: String,
    /// Whether this endpoint is currently the Windows default console device.
    pub is_default: bool,
    /// Whether this is a Bluetooth Hands-Free Profile endpoint (`BTHHFENUM`).
    /// Opening one switches a Bluetooth headset from A2DP to low-quality mono.
    pub is_bluetooth_hands_free: bool,
}

/// Sorts endpoints alphabetically by friendly name (case-insensitive), breaking
/// ties by endpoint ID so the order is deterministic.
#[cfg(any(windows, test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
pub(crate) fn sort_devices(devices: &mut [AudioDevice]) {
    devices.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str) -> AudioDevice {
        AudioDevice {
            id: id.to_owned(),
            name: name.to_owned(),
            is_default: false,
            is_bluetooth_hands_free: false,
        }
    }

    #[test]
    fn devices_sort_alphabetically_case_insensitively_with_id_tiebreak() {
        let mut devices = vec![
            device("id-2", "Speakers (USB)"),
            device("id-3", "headset (Bluetooth)"),
            device("id-1", "Speakers (USB)"),
            device("id-4", "Alpha Mic"),
        ];
        sort_devices(&mut devices);
        let ids: Vec<&str> = devices.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, ["id-4", "id-3", "id-1", "id-2"]);
    }
}
