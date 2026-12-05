//! Audio capture settings.

use std::ops::RangeInclusive;

/// Allowed volume percentages: 0% (muted) to 200% (boosted). 100% is unity.
pub const VOLUME_RANGE: RangeInclusive<u32> = 0..=200;

/// An AAC bitrate the Media Foundation encoder accepts at 48 kHz stereo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AacBitrate {
    /// 96 kbit/s.
    Kbps96,
    /// 128 kbit/s.
    Kbps128,
    /// 160 kbit/s (the default).
    #[default]
    Kbps160,
    /// 192 kbit/s.
    Kbps192,
}

impl AacBitrate {
    /// Every supported bitrate, lowest first.
    pub const ALL: [Self; 4] = [Self::Kbps96, Self::Kbps128, Self::Kbps160, Self::Kbps192];

    /// The bitrate in kbit/s.
    #[must_use]
    pub const fn kbps(self) -> u32 {
        match self {
            Self::Kbps96 => 96,
            Self::Kbps128 => 128,
            Self::Kbps160 => 160,
            Self::Kbps192 => 192,
        }
    }

    /// The encoder's `MF_MT_AUDIO_AVG_BYTES_PER_SECOND` (`kbps * 1000 / 8`).
    #[must_use]
    pub const fn avg_bytes_per_second(self) -> u32 {
        self.kbps() * 125
    }
}

impl TryFrom<u32> for AacBitrate {
    type Error = UnsupportedBitrate;

    /// Accepts exactly the rates in [`AacBitrate::ALL`], in kbit/s.
    fn try_from(kbps: u32) -> Result<Self, Self::Error> {
        Self::ALL
            .into_iter()
            .find(|bitrate| bitrate.kbps() == kbps)
            .ok_or(UnsupportedBitrate(kbps))
    }
}

/// A bitrate, in kbit/s, that is not one of [`AacBitrate::ALL`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported AAC bitrate {0} kbit/s; expected one of {supported:?}", supported = AacBitrate::ALL.map(AacBitrate::kbps))]
pub struct UnsupportedBitrate(pub u32);

/// Audio volume as a percentage (`0..=200`, where `100` is unity gain).
///
/// Converted to linear amplitude via a quadratic perceptual curve
/// `(percent / 100)^2`: 0% is digital silence (`0.0`), 50% is −12 dB (`0.25`),
/// 100% is exact unity (`1.0`), and 200% is +12 dB (`4.0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Volume(u8);

impl Volume {
    /// Muted (0%, linear gain `0.0`).
    pub const MUTED: Self = Self(0);

    /// Unity gain (100%, linear gain `1.0`).
    pub const UNITY: Self = Self(100);

    /// Maximum boost (200%, linear gain `4.0`).
    pub const MAX: Self = Self(200);

    /// The volume as a percentage in [`VOLUME_RANGE`].
    #[must_use]
    pub fn percent(self) -> u32 {
        u32::from(self.0)
    }

    /// Linear amplitude multiplier for mixing.
    #[must_use]
    pub fn gain(self) -> f32 {
        let ratio = f32::from(self.0) / 100.0;
        ratio * ratio
    }
}

impl Default for Volume {
    fn default() -> Self {
        Self::UNITY
    }
}

impl TryFrom<u32> for Volume {
    type Error = UnsupportedVolume;

    /// Accepts percentages in [`VOLUME_RANGE`].
    fn try_from(percent: u32) -> Result<Self, Self::Error> {
        if !VOLUME_RANGE.contains(&percent) {
            return Err(UnsupportedVolume(percent));
        }
        u8::try_from(percent)
            .map(Self)
            .map_err(|_| UnsupportedVolume(percent))
    }
}

/// A volume percentage outside [`VOLUME_RANGE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unsupported volume {0}%; expected {VOLUME_RANGE:?}")]
pub struct UnsupportedVolume(pub u32);

/// Settings for [`AudioCapture::start`](crate::AudioCapture::start).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AudioConfig {
    /// AAC bitrate.
    pub bitrate: AacBitrate,
    /// Specific output (render) endpoint ID for loopback capture, or `None`
    /// to follow the Windows default console output device.
    pub output_device: Option<String>,
    /// System audio volume (100% by default).
    pub output_volume: Volume,
    /// Whether the microphone is mixed in (on by default).
    pub microphone: bool,
    /// Specific recording endpoint ID for microphone capture, or `None` to
    /// follow the Windows default console recording device.
    pub mic_device: Option<String>,
    /// Microphone volume (100% by default).
    pub mic_volume: Volume,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            bitrate: AacBitrate::default(),
            output_device: None,
            output_volume: Volume::default(),
            microphone: true,
            mic_device: None,
            mic_volume: Volume::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_bitrates_round_trip() {
        let kbps = AacBitrate::ALL.map(AacBitrate::kbps);
        assert_eq!(kbps, [96, 128, 160, 192]);
        for bitrate in AacBitrate::ALL {
            assert_eq!(AacBitrate::try_from(bitrate.kbps()), Ok(bitrate));
        }
        let bytes = AacBitrate::ALL.map(AacBitrate::avg_bytes_per_second);
        assert_eq!(bytes, [12_000, 16_000, 20_000, 24_000]);
    }

    #[test]
    fn rejects_unsupported_bitrates() {
        for kbps in [0, 64, 127, 256, u32::MAX] {
            assert_eq!(AacBitrate::try_from(kbps), Err(UnsupportedBitrate(kbps)));
        }
        assert_eq!(
            UnsupportedBitrate(64).to_string(),
            "unsupported AAC bitrate 64 kbit/s; expected one of [96, 128, 160, 192]"
        );
    }

    #[test]
    fn volume_bounds_and_gain_curve() {
        for percent in VOLUME_RANGE {
            let volume = Volume::try_from(percent).unwrap();
            assert_eq!(volume.percent(), percent);
        }
        for bad in [201, 255, 300, u32::MAX] {
            assert_eq!(Volume::try_from(bad), Err(UnsupportedVolume(bad)));
        }
        assert!((Volume::MUTED.gain() - 0.0).abs() < f32::EPSILON);
        assert!((Volume::try_from(50).unwrap().gain() - 0.25).abs() < f32::EPSILON);
        assert!((Volume::UNITY.gain() - 1.0).abs() < f32::EPSILON);
        assert!((Volume::MAX.gain() - 4.0).abs() < f32::EPSILON);
        assert_eq!(Volume::default(), Volume::UNITY);
    }

    #[test]
    fn default_is_160_unity_default_devices_with_microphone() {
        let config = AudioConfig::default();
        assert_eq!(config.bitrate, AacBitrate::Kbps160);
        assert_eq!(config.output_device, None);
        assert_eq!(config.output_volume, Volume::UNITY);
        assert!(config.microphone);
        assert_eq!(config.mic_device, None);
        assert_eq!(config.mic_volume, Volume::UNITY);
    }
}
