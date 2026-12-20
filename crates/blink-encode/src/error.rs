//! Encoder errors.

#[cfg(windows)]
use crate::{AmfResult, NvencStatus};
use crate::{EncoderConfigError, ParameterSetError};

/// Errors from loading the hardware encoder, configuring a session, and
/// encoding.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EncodeError {
    /// `nvEncodeAPI64.dll` could not be loaded from System32, which means no
    /// NVIDIA driver (or one without NVENC) is installed.
    #[cfg(windows)]
    #[error("could not load nvEncodeAPI64.dll; is an NVIDIA GPU driver installed?")]
    NoNvidiaDriver(#[source] windows::core::Error),
    /// `nvEncodeAPI64.dll` lacks an export blink needs.
    #[cfg(windows)]
    #[error("nvEncodeAPI64.dll does not export {0}")]
    MissingExport(&'static str),
    /// The driver's NVENC API is older than the 12.1 headers blink is built
    /// against.
    #[cfg(windows)]
    #[error(
        "the NVIDIA driver supports NVENC API {driver_major}.{driver_minor}, but blink needs \
         {required_major}.{required_minor} (driver 531.61 or newer); update the GPU driver"
    )]
    DriverTooOld {
        /// Major API version the driver supports.
        driver_major: u32,
        /// Minor API version the driver supports.
        driver_minor: u32,
        /// Major API version blink requires.
        required_major: u32,
        /// Minor API version blink requires.
        required_minor: u32,
    },
    /// `NvEncodeAPICreateInstance` left a function blink needs null.
    #[cfg(windows)]
    #[error("the NVENC function table has no {0}")]
    MissingFunction(&'static str),
    /// An NVENC call returned an error status.
    #[cfg(windows)]
    #[error("{call} failed with {status}: {}", detail.as_deref().unwrap_or("no detail from the driver"))]
    Nvenc {
        /// The NVENC function that failed.
        call: &'static str,
        /// Its status code.
        status: NvencStatus,
        /// `nvEncGetLastErrorString` at the time of the failure, if any.
        detail: Option<String>,
    },
    /// `amfrt64.dll` could not be loaded from System32, which means no AMD
    /// GPU driver (or one without AMF) is installed.
    #[cfg(windows)]
    #[error("could not load amfrt64.dll; is an AMD GPU driver installed?")]
    NoAmdDriver(#[source] windows::core::Error),
    /// `amfrt64.dll` lacks an export blink needs.
    #[cfg(windows)]
    #[error("amfrt64.dll does not export {0}")]
    AmfMissingExport(&'static str),
    /// The AMD driver's AMF runtime is older than blink requires.
    #[cfg(windows)]
    #[error(
        "the AMD driver supports AMF {driver_major}.{driver_minor}.{driver_release}, but blink \
         needs {required_major}.{required_minor}.{required_release}; update the GPU driver"
    )]
    AmfDriverTooOld {
        /// Major version reported by the driver.
        driver_major: u16,
        /// Minor version reported by the driver.
        driver_minor: u16,
        /// Release version reported by the driver.
        driver_release: u16,
        /// Minimum major version blink requires.
        required_major: u16,
        /// Minimum minor version blink requires.
        required_minor: u16,
        /// Minimum release version blink requires.
        required_release: u16,
    },
    /// An AMF call returned a non-OK result.
    #[cfg(windows)]
    #[error("{call} failed with {status}")]
    Amf {
        /// The AMF function that failed.
        call: &'static str,
        /// Its result code.
        status: AmfResult,
    },
    /// Synchronous AMF polling timed out waiting for the encoder.
    #[cfg(windows)]
    #[error("{call} timed out waiting for the AMF encoder")]
    AmfTimeout {
        /// The AMF call that timed out.
        call: &'static str,
    },
    /// A `VideoToolbox` call returned a non-zero `OSStatus`.
    #[cfg(target_os = "macos")]
    #[error("{call} failed with OSStatus {status}")]
    VideoToolbox {
        /// The `VideoToolbox` function that failed.
        call: &'static str,
        /// Its `OSStatus` error code.
        status: i32,
    },
    /// No hardware H.264 encoder is available on this Mac.
    #[cfg(target_os = "macos")]
    #[error("no hardware H.264 VideoToolbox encoder is available (OSStatus {0})")]
    NoHardwareEncoder(i32),
    /// An encoder call reported success but returned a null handle or pointer.
    #[error("{call} succeeded but returned a null {what}")]
    NullOutput {
        /// The encoder function.
        call: &'static str,
        /// The output that was null.
        what: &'static str,
    },
    /// The frame's timestamp was before the clock epoch.
    #[error("frame timestamp {0} is negative")]
    NegativeTimestamp(i64),
    /// The encoder's own state broke an invariant it relies on. A bug in
    /// blink, not a driver failure.
    #[error("internal encoder error: {0}")]
    Invariant(&'static str),
    /// The configuration or a reconfigure size was invalid.
    #[error(transparent)]
    Config(#[from] EncoderConfigError),
    /// The texture's size differs from the encoder's current size; call
    /// [`Encoder::reconfigure`](crate::Encoder::reconfigure) first.
    #[error(
        "texture is {texture_width}x{texture_height} but the encoder is set to \
         {width}x{height}; reconfigure first"
    )]
    TextureSizeMismatch {
        /// Texture width.
        texture_width: u32,
        /// Texture height.
        texture_height: u32,
        /// Encoder width.
        width: u32,
        /// Encoder height.
        height: u32,
    },
    /// The texture is neither `DXGI_FORMAT_NV12` nor
    /// `DXGI_FORMAT_B8G8R8A8_UNORM`.
    #[cfg(windows)]
    #[error(
        "texture format {0} is neither DXGI_FORMAT_NV12 (103) nor DXGI_FORMAT_B8G8R8A8_UNORM (87)"
    )]
    UnsupportedTextureFormat(i32),
    /// The texture is an array, has mipmaps, or is multisampled; NVENC input
    /// must be a single-sampled 2D subresource.
    #[cfg(windows)]
    #[error(
        "texture has {array_size} array slices, {mip_levels} mip levels, and {sample_count} \
         samples; expected one of each"
    )]
    UnsupportedTextureLayout {
        /// `ArraySize` of the texture.
        array_size: u32,
        /// `MipLevels` of the texture.
        mip_levels: u32,
        /// `SampleDesc.Count` of the texture.
        sample_count: u32,
    },
    /// The sequence header returned by the encoder could not be split into SPS
    /// and PPS.
    #[error("invalid sequence header")]
    SequenceHeader(#[from] ParameterSetError),
    /// `nvEncGetSequenceParams` reported a payload larger than the
    /// `NV_MAX_SEQ_HDR_LEN` (512) byte buffer it was given.
    #[cfg(windows)]
    #[error("NVENC reported a {0}-byte sequence header, larger than the 512-byte buffer")]
    SequenceHeaderTooLarge(u32),
}

impl EncodeError {
    /// Whether this error indicates the hardware encoder is permanently
    /// unavailable on this machine (missing driver, unsupported API version,
    /// missing exports) rather than a transient failure worth retrying.
    #[must_use]
    pub const fn is_fatal(&self) -> bool {
        #[cfg(windows)]
        {
            match self {
                Self::NoNvidiaDriver(_)
                | Self::DriverTooOld { .. }
                | Self::MissingExport(_)
                | Self::MissingFunction(_)
                | Self::NoAmdDriver(_)
                | Self::AmfMissingExport(_)
                | Self::AmfDriverTooOld { .. } => true,
                Self::Amf { status, .. } => matches!(
                    status.code(),
                    crate::amf::AMF_CODEC_NOT_SUPPORTED | crate::amf::AMF_ENCODER_NOT_PRESENT
                ),
                _ => false,
            }
        }
        #[cfg(target_os = "macos")]
        {
            matches!(self, Self::NoHardwareEncoder(_))
        }
    }
}
