//! Audio endpoint lists shown by the settings window.
//!
//! Device enumeration happens once in the caller (only on Windows, inside the
//! short-lived `--settings` process) and is passed in as plain data so
//! `blink-ui` stays portable and testable without OS audio calls.

/// Label shown when the device list loaded and a saved device ID is not among
/// the currently active endpoints (for example an unplugged USB headset).
pub(crate) const UNAVAILABLE_LABEL: &str = "Unavailable device";

/// Label shown when device enumeration failed and the config holds a saved
/// device ID (so we cannot tell whether the device is plugged in).
pub(crate) const UNKNOWN_LIST_LABEL: &str = "Saved device (list unavailable)";

/// One active audio endpoint selectable in the settings window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    /// Stable endpoint identifier saved to the config file.
    pub id: String,
    /// Human-readable device name shown in the dropdown.
    pub name: String,
    /// Whether this endpoint is currently the system default.
    pub is_default: bool,
    /// Whether this is a Bluetooth Hands-Free Profile endpoint whose
    /// activation degrades headset playback to low-quality mono.
    pub is_bluetooth_hands_free: bool,
}

/// Active output and input endpoints available to pick in settings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioDevices {
    /// Active playback (render) endpoints for system-audio loopback.
    pub outputs: Vec<AudioDevice>,
    /// Active recording (capture) endpoints for the microphone.
    pub inputs: Vec<AudioDevice>,
    /// Optional message when device enumeration failed.
    pub error: Option<String>,
}

/// Display name for `device` within `devices`: its friendly name, plus a short
/// ID suffix only when another endpoint in `devices` has the exact same name.
pub(crate) fn display_name(device: &AudioDevice, devices: &[AudioDevice]) -> String {
    let duplicate = devices
        .iter()
        .any(|other| other.id != device.id && other.name == device.name);
    if !duplicate {
        return device.name.clone();
    }
    let suffix = short_id_suffix(&device.id);
    if suffix.is_empty() {
        device.name.clone()
    } else {
        format!("{} [{}]", device.name, suffix)
    }
}

/// Last few alphanumeric characters of an endpoint ID (skipping trailing
/// braces/punctuation such as `}` in Windows GUIDs) to distinguish identical
/// device names.
fn short_id_suffix(id: &str) -> String {
    const LEN: usize = 6;
    let mut chars: Vec<char> = id
        .chars()
        .rev()
        .filter(char::is_ascii_alphanumeric)
        .take(LEN)
        .collect();
    chars.reverse();
    chars.into_iter().collect()
}

/// Label for the `None` ("follow system default") menu item.
pub(crate) fn default_label(devices: &[AudioDevice]) -> String {
    devices.iter().find(|device| device.is_default).map_or_else(
        || "System default".to_owned(),
        |device| format!("System default ({})", display_name(device, devices)),
    )
}

/// Label for a saved `selection` that is not in `devices`, or `None` when the
/// selection is `None`, blank, or present in `devices`.
pub(crate) fn missing_selection_label(
    selection: Option<&str>,
    devices: &[AudioDevice],
    devices_known: bool,
) -> Option<&'static str> {
    let id = selection?;
    if id.trim().is_empty() || devices.iter().any(|device| device.id == id) {
        return None;
    }
    Some(if devices_known {
        UNAVAILABLE_LABEL
    } else {
        UNKNOWN_LIST_LABEL
    })
}

/// Label currently shown in the closed dropdown for `selection`.
pub(crate) fn selected_label(
    selection: Option<&str>,
    devices: &[AudioDevice],
    devices_known: bool,
) -> String {
    match selection {
        None => default_label(devices),
        Some(id) if id.trim().is_empty() => "(invalid)".to_owned(),
        Some(id) => devices.iter().find(|device| device.id == id).map_or_else(
            || {
                if devices_known {
                    UNAVAILABLE_LABEL
                } else {
                    UNKNOWN_LIST_LABEL
                }
                .to_owned()
            },
            |device| display_name(device, devices),
        ),
    }
}

/// Whether `selection` explicitly names a Bluetooth Hands-Free Profile
/// endpoint in `devices`.
pub(crate) fn is_bluetooth_hands_free_selected(
    selection: Option<&str>,
    devices: &[AudioDevice],
) -> bool {
    selection.is_some_and(|id| {
        devices
            .iter()
            .any(|device| device.id == id && device.is_bluetooth_hands_free)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_devices() -> Vec<AudioDevice> {
        vec![
            AudioDevice {
                id: "usb-mic".to_owned(),
                name: "USB Mic".to_owned(),
                is_default: true,
                is_bluetooth_hands_free: false,
            },
            AudioDevice {
                id: "bt-hfp".to_owned(),
                name: "Headset Hands-Free".to_owned(),
                is_default: false,
                is_bluetooth_hands_free: true,
            },
        ]
    }

    #[test]
    fn default_label_names_the_current_default_when_known() {
        assert_eq!(default_label(&[]), "System default");
        assert_eq!(default_label(&sample_devices()), "System default (USB Mic)");
    }

    #[test]
    fn selected_label_handles_default_known_missing_unknown_list_and_blank() {
        let devices = sample_devices();
        assert_eq!(
            selected_label(None, &devices, true),
            "System default (USB Mic)"
        );
        assert_eq!(
            selected_label(Some("bt-hfp"), &devices, true),
            "Headset Hands-Free"
        );
        assert_eq!(
            selected_label(Some("unplugged"), &devices, true),
            UNAVAILABLE_LABEL
        );
        assert_eq!(
            selected_label(Some("saved-id"), &[], false),
            UNKNOWN_LIST_LABEL
        );
        assert_eq!(selected_label(Some("   "), &devices, true), "(invalid)");
    }

    #[test]
    fn missing_selection_distinguishes_unplugged_from_failed_enumeration() {
        let devices = sample_devices();
        assert_eq!(missing_selection_label(None, &devices, true), None);
        assert_eq!(missing_selection_label(Some(""), &devices, true), None);
        assert_eq!(
            missing_selection_label(Some("usb-mic"), &devices, true),
            None
        );
        assert_eq!(
            missing_selection_label(Some("missing"), &devices, true),
            Some(UNAVAILABLE_LABEL)
        );
        assert_eq!(
            missing_selection_label(Some("missing"), &[], false),
            Some(UNKNOWN_LIST_LABEL)
        );
    }

    #[test]
    fn duplicate_names_are_disambiguated_by_short_id_suffix() {
        let devices = vec![
            AudioDevice {
                id: "{0.0.0.00000000}.{11111111-aaaa-bbbb-cccc-000000123abc}".to_owned(),
                name: "Speakers (USB Audio)".to_owned(),
                is_default: true,
                is_bluetooth_hands_free: false,
            },
            AudioDevice {
                id: "{0.0.0.00000000}.{22222222-aaaa-bbbb-cccc-000000987def}".to_owned(),
                name: "Speakers (USB Audio)".to_owned(),
                is_default: false,
                is_bluetooth_hands_free: false,
            },
            AudioDevice {
                id: "{0.0.0.00000000}.{33333333-aaaa-bbbb-cccc-000000555555}".to_owned(),
                name: "Headphones".to_owned(),
                is_default: false,
                is_bluetooth_hands_free: false,
            },
        ];
        assert_eq!(
            display_name(&devices[0], &devices),
            "Speakers (USB Audio) [123abc]"
        );
        assert_eq!(
            display_name(&devices[1], &devices),
            "Speakers (USB Audio) [987def]"
        );
        assert_eq!(display_name(&devices[2], &devices), "Headphones");
        assert_eq!(
            default_label(&devices),
            "System default (Speakers (USB Audio) [123abc])"
        );
    }

    #[test]
    fn bluetooth_detection_matches_selected_hands_free_endpoint() {
        let devices = sample_devices();
        assert!(!is_bluetooth_hands_free_selected(None, &devices));
        assert!(!is_bluetooth_hands_free_selected(Some("usb-mic"), &devices));
        assert!(is_bluetooth_hands_free_selected(Some("bt-hfp"), &devices));
    }
}
