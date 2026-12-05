//! How a [`Config`] turns into settings for the encoder, the audio capture,
//! and the clip ring.

use blink_audio::{AacBitrate, AudioConfig, UnsupportedBitrate, UnsupportedVolume, Volume};
use blink_config::Config;
use blink_encode::{EncoderConfig, Preset};
use blink_ring::ClipRing;
use blink_ring::media::Timestamp;

/// Why a [`Config`] could not be mapped to [`AudioConfig`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum AudioMappingError {
    /// `audio_bitrate_kbps` is unsupported.
    #[error(transparent)]
    Bitrate(#[from] UnsupportedBitrate),
    /// `audio_volume` is outside the allowed range.
    #[error("output volume: {0}")]
    OutputVolume(UnsupportedVolume),
    /// `mic_volume` is outside the allowed range.
    #[error("microphone volume: {0}")]
    MicVolume(UnsupportedVolume),
}

/// The encoder settings for a `width` x `height` capture in a session that
/// can later reconfigure up to `max` (at least the capture size) without a
/// new encoder.
pub(crate) fn encoder_config(
    config: &Config,
    width: u32,
    height: u32,
    max: (u32, u32),
) -> EncoderConfig {
    EncoderConfig {
        width,
        height,
        max_width: max.0.max(width),
        max_height: max.1.max(height),
        fps: config.fps,
        bitrate_kbps: config.video_bitrate_kbps,
        stretch_to: config
            .stretch_to
            .map(|stretch| (stretch.width, stretch.height)),
        preset: Preset::default(),
    }
}

/// The audio capture settings. Fails only for a bitrate or volume that
/// [`Config::validate`] would also reject.
pub(crate) fn audio_config(config: &Config) -> Result<AudioConfig, AudioMappingError> {
    Ok(AudioConfig {
        bitrate: AacBitrate::try_from(config.audio_bitrate_kbps)?,
        output_device: config.audio_device.clone(),
        output_volume: Volume::try_from(config.audio_volume)
            .map_err(AudioMappingError::OutputVolume)?,
        microphone: config.mic_enabled,
        mic_device: config.mic_device.clone(),
        mic_volume: Volume::try_from(config.mic_volume).map_err(AudioMappingError::MicVolume)?,
    })
}

/// Media the ring keeps beyond the clip length. A save waits for the
/// encoder to drain and then copies while capture keeps pushing; without
/// slack, those newer packets would evict the start of the clip mid-copy.
pub(crate) const RING_SLACK: Timestamp = Timestamp::from_secs(3);

/// Size of the clip ring for a config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RingSize {
    /// Media kept: one clip length plus [`RING_SLACK`].
    pub(crate) window: Timestamp,
    /// Most payload bytes held, from [`ClipRing::recommended_byte_capacity`].
    /// A limit, not an allocation: the ring allocates as media arrives.
    pub(crate) byte_capacity: usize,
    /// Most packets held, from [`ClipRing::recommended_packet_capacity`];
    /// their metadata is allocated up front.
    pub(crate) packet_capacity: usize,
}

impl RingSize {
    /// The ring for `config`: a window of `clip_seconds` plus
    /// [`RING_SLACK`], with room for that much video and audio at their
    /// configured bitrates and frame rate.
    pub(crate) fn for_config(config: &Config) -> Self {
        let window =
            Timestamp::from_secs(i64::from(config.clip_seconds)).saturating_add(RING_SLACK);
        let kbps = u64::from(config.video_bitrate_kbps) + u64::from(config.audio_bitrate_kbps);
        Self {
            window,
            byte_capacity: ClipRing::recommended_byte_capacity(window, kbps * 1000),
            packet_capacity: ClipRing::recommended_packet_capacity(window, config.fps),
        }
    }

    /// Allocates a ring of this size.
    pub(crate) fn build(self) -> ClipRing {
        ClipRing::with_limits(self.window, self.byte_capacity, self.packet_capacity)
    }
}

#[cfg(test)]
mod tests {
    use blink_config::{AUDIO_BITRATES_KBPS, Resolution};

    use super::*;

    #[test]
    fn encoder_config_follows_the_config() {
        let config = Config {
            fps: 144,
            video_bitrate_kbps: 35_000,
            stretch_to: Some(Resolution {
                width: 1920,
                height: 1080,
            }),
            ..Config::default()
        };
        let encoder = encoder_config(&config, 1280, 960, (0, 0));
        assert_eq!(
            encoder,
            EncoderConfig {
                stretch_to: Some((1920, 1080)),
                ..EncoderConfig::new(1280, 960, 144, 35_000)
            }
        );
        assert_eq!(encoder.validate(), Ok(()));
    }

    #[test]
    fn square_pixels_without_stretch() {
        let encoder = encoder_config(&Config::default(), 2560, 1440, (1920, 1080));
        assert_eq!(encoder.stretch_to, None);
        assert_eq!((encoder.max_width, encoder.max_height), (2560, 1440));
        let encoder = encoder_config(&Config::default(), 1920, 1080, (2560, 1600));
        assert_eq!((encoder.width, encoder.height), (1920, 1080));
        assert_eq!((encoder.max_width, encoder.max_height), (2560, 1600));
        assert_eq!(encoder.validate(), Ok(()));
        assert_eq!(encoder.bitrate_kbps, Config::default().video_bitrate_kbps);
    }

    #[test]
    fn audio_config_maps_every_allowed_bitrate() {
        for kbps in AUDIO_BITRATES_KBPS {
            let config = Config {
                audio_bitrate_kbps: kbps,
                ..Config::default()
            };
            assert_eq!(audio_config(&config).unwrap().bitrate.kbps(), kbps);
        }
        let bad = Config {
            audio_bitrate_kbps: 100,
            ..Config::default()
        };
        assert_eq!(
            audio_config(&bad),
            Err(AudioMappingError::Bitrate(UnsupportedBitrate(100)))
        );
    }

    #[test]
    fn audio_config_follows_devices_volumes_and_microphone_setting() {
        let default = audio_config(&Config::default()).unwrap();
        assert!(default.microphone);
        assert_eq!(default.output_device, None);
        assert_eq!(default.output_volume, Volume::UNITY);
        assert_eq!(default.mic_device, None);
        assert_eq!(default.mic_volume, Volume::UNITY);

        let custom = Config {
            audio_device: Some("out-1".to_owned()),
            audio_volume: 60,
            mic_enabled: false,
            mic_device: Some("mic-1".to_owned()),
            mic_volume: 150,
            ..Config::default()
        };
        let mapped = audio_config(&custom).unwrap();
        assert!(!mapped.microphone);
        assert_eq!(mapped.output_device.as_deref(), Some("out-1"));
        assert_eq!(mapped.output_volume.percent(), 60);
        assert_eq!(mapped.mic_device.as_deref(), Some("mic-1"));
        assert_eq!(mapped.mic_volume.percent(), 150);

        let bad_out = Config {
            audio_volume: 201,
            ..Config::default()
        };
        assert_eq!(
            audio_config(&bad_out),
            Err(AudioMappingError::OutputVolume(UnsupportedVolume(201)))
        );
        let bad_mic = Config {
            mic_volume: 250,
            ..Config::default()
        };
        assert_eq!(
            audio_config(&bad_mic),
            Err(AudioMappingError::MicVolume(UnsupportedVolume(250)))
        );
    }

    #[test]
    fn config_and_audio_crate_agree_on_aac_bitrates_and_volumes() {
        assert_eq!(AUDIO_BITRATES_KBPS, AacBitrate::ALL.map(AacBitrate::kbps));
        assert_eq!(blink_config::AUDIO_VOLUME_RANGE, blink_audio::VOLUME_RANGE);
        for percent in blink_config::AUDIO_VOLUME_RANGE {
            assert_eq!(Volume::try_from(percent).unwrap().percent(), percent);
        }
    }

    #[test]
    fn ring_size_covers_the_clip_at_both_bitrates() {
        let config = Config {
            clip_seconds: 60,
            video_bitrate_kbps: 20_000,
            audio_bitrate_kbps: 160,
            ..Config::default()
        };
        let size = RingSize::for_config(&config);
        assert_eq!(size.window, Timestamp::from_secs(63));
        assert_eq!(
            size.byte_capacity,
            ClipRing::recommended_byte_capacity(Timestamp::from_secs(63), 20_160_000)
        );
        // At least the raw clip: 60 s at 20.16 Mbit/s.
        assert!(size.byte_capacity >= 60 * 20_160_000 / 8);
        assert_eq!(
            size.packet_capacity,
            ClipRing::recommended_packet_capacity(Timestamp::from_secs(63), 60)
        );
        let ring = size.build();
        drop(ring);
    }

    #[test]
    fn ring_size_tracks_clip_length() {
        let short = RingSize::for_config(&Config {
            clip_seconds: 10,
            ..Config::default()
        });
        let long = RingSize::for_config(&Config {
            clip_seconds: 120,
            ..Config::default()
        });
        assert!(long.byte_capacity > short.byte_capacity);
    }
}
