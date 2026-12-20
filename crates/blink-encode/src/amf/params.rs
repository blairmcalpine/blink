//! Pure configuration mapping for AMD AMF H.264 encoding.
//!
//! Kept free of Windows types so it compiles and runs unit tests on every host.

use super::ffi::{
    AMF_SURFACE_BGRA, AMF_VIDEO_CONVERTER_COLOR_PROFILE_709, AMF_VIDEO_ENCODER_PROFILE_HIGH,
    AMF_VIDEO_ENCODER_QUALITY_PRESET_BALANCED, AMF_VIDEO_ENCODER_QUALITY_PRESET_SPEED,
    AMF_VIDEO_ENCODER_RATE_CONTROL_METHOD_CBR, AMF_VIDEO_ENCODER_USAGE_ULTRA_LOW_LATENCY,
    AMFVariantStruct, PROP_ASPECT_RATIO, PROP_B_PIC_PATTERN, PROP_ENABLE_VBAQ, PROP_FRAMERATE,
    PROP_FRAMESIZE, PROP_HEADER_INSERTION_SPACING, PROP_IDR_PERIOD,
    PROP_INITIAL_VBV_BUFFER_FULLNESS, PROP_INPUT_COLOR_PROFILE, PROP_INPUT_FULL_RANGE_COLOR,
    PROP_LOWLATENCY_MODE, PROP_OUTPUT_COLOR_PROFILE, PROP_OUTPUT_FULL_RANGE_COLOR,
    PROP_PEAK_BITRATE, PROP_PRE_ANALYSIS_ENABLE, PROP_PROFILE, PROP_QUALITY_PRESET,
    PROP_RATE_CONTROL_METHOD, PROP_TARGET_BITRATE, PROP_USAGE, PROP_VBV_BUFFER_SIZE,
};
use crate::config::{EncoderConfig, EncoderConfigError, Preset, bitrate_bps};

/// One property name + value pair to apply to an `AMFVideoEncoderVCE_AVC`
/// component.
pub(crate) struct Property {
    pub(crate) name: &'static [u16],
    pub(crate) value: AMFVariantStruct,
    /// Optional tuning hint: ignore `AMF_NOT_SUPPORTED` and `AMF_NOT_FOUND` on
    /// older drivers.
    pub(crate) optional: bool,
}

/// Maps blink's [`Preset`] to an AMF quality preset.
pub(crate) const fn quality_preset(preset: Preset) -> i64 {
    match preset {
        Preset::P1 | Preset::P2 => AMF_VIDEO_ENCODER_QUALITY_PRESET_SPEED,
        Preset::P3 => AMF_VIDEO_ENCODER_QUALITY_PRESET_BALANCED,
    }
}

/// Builds the ordered property list for initializing `AMFVideoEncoderVCE_AVC`.
///
/// Usage is applied first because AMF resets dependent defaults when usage
/// changes. Per-frame properties (`InsertAUD`, `InsertSPS`, `InsertPPS`,
/// `ForcePictureType`) are intentionally excluded here and applied on input
/// surfaces instead.
///
/// `surface_format` selects the input color range: BGRA desktop captures are
/// full-range RGB, while NV12 frames from `VideoProcessorBlt` are limited
/// (studio) range. Output is always BT.709 limited range.
pub(crate) fn initial_properties(
    settings: &EncoderConfig,
    surface_format: i32,
) -> Result<Vec<Property>, EncoderConfigError> {
    let bps = i64::from(bitrate_bps(settings.bitrate_kbps)?);
    let width = i32::try_from(settings.width).map_err(|_| EncoderConfigError::ZeroSize {
        width: settings.width,
        height: settings.height,
    })?;
    let height = i32::try_from(settings.height).map_err(|_| EncoderConfigError::ZeroSize {
        width: settings.width,
        height: settings.height,
    })?;
    let (sar_h, sar_v) = settings.sample_aspect()?.unwrap_or((1, 1));
    let input_full_range = surface_format == AMF_SURFACE_BGRA;

    Ok(vec![
        // Must come first: changing Usage resets dependent encoder properties.
        req(
            PROP_USAGE,
            AMFVariantStruct::from_int64(AMF_VIDEO_ENCODER_USAGE_ULTRA_LOW_LATENCY),
        ),
        req(
            PROP_PROFILE,
            AMFVariantStruct::from_int64(AMF_VIDEO_ENCODER_PROFILE_HIGH),
        ),
        req(
            PROP_QUALITY_PRESET,
            AMFVariantStruct::from_int64(quality_preset(settings.preset)),
        ),
        req(
            PROP_RATE_CONTROL_METHOD,
            AMFVariantStruct::from_int64(AMF_VIDEO_ENCODER_RATE_CONTROL_METHOD_CBR),
        ),
        req(PROP_TARGET_BITRATE, AMFVariantStruct::from_int64(bps)),
        req(PROP_PEAK_BITRATE, AMFVariantStruct::from_int64(bps)),
        // 1-second VBV buffer, initially full (64 == 100%).
        req(PROP_VBV_BUFFER_SIZE, AMFVariantStruct::from_int64(bps)),
        opt(
            PROP_INITIAL_VBV_BUFFER_FULLNESS,
            AMFVariantStruct::from_int64(64),
        ),
        req(PROP_FRAMERATE, AMFVariantStruct::from_rate(settings.fps, 1)),
        req(PROP_FRAMESIZE, AMFVariantStruct::from_size(width, height)),
        opt(
            PROP_ASPECT_RATIO,
            AMFVariantStruct::from_ratio(sar_h, sar_v),
        ),
        // No B-frames, no lookahead/pre-analysis/VBAQ.
        opt(PROP_B_PIC_PATTERN, AMFVariantStruct::from_int64(0)),
        opt(PROP_ENABLE_VBAQ, AMFVariantStruct::from_bool(false)),
        opt(PROP_PRE_ANALYSIS_ENABLE, AMFVariantStruct::from_bool(false)),
        opt(PROP_LOWLATENCY_MODE, AMFVariantStruct::from_bool(true)),
        // IDR scheduling is driven by `IdrScheduler` on PTS, not frame count.
        opt(PROP_IDR_PERIOD, AMFVariantStruct::from_int64(0)),
        opt(
            PROP_HEADER_INSERTION_SPACING,
            AMFVariantStruct::from_int64(0),
        ),
        // BT.709 input (full range for BGRA, limited for NV12); BT.709 limited output.
        opt(
            PROP_INPUT_COLOR_PROFILE,
            AMFVariantStruct::from_int64(AMF_VIDEO_CONVERTER_COLOR_PROFILE_709),
        ),
        opt(
            PROP_INPUT_FULL_RANGE_COLOR,
            AMFVariantStruct::from_bool(input_full_range),
        ),
        opt(
            PROP_OUTPUT_COLOR_PROFILE,
            AMFVariantStruct::from_int64(AMF_VIDEO_CONVERTER_COLOR_PROFILE_709),
        ),
        opt(
            PROP_OUTPUT_FULL_RANGE_COLOR,
            AMFVariantStruct::from_bool(false),
        ),
    ])
}

const fn req(name: &'static [u16], value: AMFVariantStruct) -> Property {
    Property {
        name,
        value,
        optional: false,
    }
}

const fn opt(name: &'static [u16], value: AMFVariantStruct) -> Property {
    Property {
        name,
        value,
        optional: true,
    }
}

#[cfg(test)]
mod tests {
    use super::super::ffi::{AMF_SURFACE_NV12, PROP_INSERT_AUD, PROP_INSERT_PPS, PROP_INSERT_SPS};
    use super::*;

    fn settings() -> EncoderConfig {
        EncoderConfig {
            max_width: 2560,
            max_height: 1440,
            ..EncoderConfig::new(1920, 1080, 60, 20_000)
        }
    }

    #[test]
    fn usage_is_applied_first() {
        let props = initial_properties(&settings(), AMF_SURFACE_NV12).unwrap();
        let first = props.first().unwrap();
        assert_eq!(first.name, PROP_USAGE);
        assert!(!first.optional);
    }

    #[test]
    fn per_frame_properties_are_not_set_on_component() {
        let props = initial_properties(&settings(), AMF_SURFACE_NV12).unwrap();
        for forbidden in [PROP_INSERT_AUD, PROP_INSERT_SPS, PROP_INSERT_PPS] {
            assert!(
                props.iter().all(|p| p.name != forbidden),
                "per-frame property must not be set on component"
            );
        }
    }

    #[test]
    fn input_color_range_matches_surface_format() {
        let nv12 = initial_properties(&settings(), AMF_SURFACE_NV12).unwrap();
        let nv12_range = nv12
            .iter()
            .find(|p| p.name == PROP_INPUT_FULL_RANGE_COLOR)
            .unwrap();
        // SAFETY: constructed with `from_bool`.
        assert_eq!(unsafe { nv12_range.value.data.bool_value }, 0);

        let bgra = initial_properties(&settings(), AMF_SURFACE_BGRA).unwrap();
        let bgra_range = bgra
            .iter()
            .find(|p| p.name == PROP_INPUT_FULL_RANGE_COLOR)
            .unwrap();
        // SAFETY: constructed with `from_bool`.
        assert_eq!(unsafe { bgra_range.value.data.bool_value }, 1);
    }

    #[test]
    fn preset_mapping_favors_speed_for_p1_and_p2() {
        assert_eq!(
            quality_preset(Preset::P1),
            AMF_VIDEO_ENCODER_QUALITY_PRESET_SPEED
        );
        assert_eq!(
            quality_preset(Preset::P2),
            AMF_VIDEO_ENCODER_QUALITY_PRESET_SPEED
        );
        assert_eq!(
            quality_preset(Preset::P3),
            AMF_VIDEO_ENCODER_QUALITY_PRESET_BALANCED
        );
    }

    #[test]
    fn stretch_to_sets_sample_aspect_ratio() {
        let stretched = EncoderConfig {
            width: 1280,
            height: 960,
            stretch_to: Some((1920, 1080)),
            ..settings()
        };
        let props = initial_properties(&stretched, AMF_SURFACE_NV12).unwrap();
        let ratio = props.iter().find(|p| p.name == PROP_ASPECT_RATIO).unwrap();
        // SAFETY: `ratio.value` was constructed with `from_ratio`.
        let ar = unsafe { ratio.value.data.ratio_value };
        assert_eq!((ar.num, ar.den), (4, 3));
    }

    #[test]
    fn invalid_bitrate_is_rejected() {
        let bad = EncoderConfig {
            bitrate_kbps: 0,
            ..settings()
        };
        assert!(matches!(
            initial_properties(&bad, AMF_SURFACE_NV12),
            Err(EncoderConfigError::Bitrate(0))
        ));
    }
}
