//! AMF result codes and runtime version helpers.

use core::fmt;

/// An `AMF_RESULT` value returned by an AMF call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AmfResult(i32);

/// `AMF_RESULT` names in enum order from `core/Result.h`.
const NAMES: [&str; 46] = [
    "AMF_OK",
    "AMF_FAIL",
    "AMF_UNEXPECTED",
    "AMF_ACCESS_DENIED",
    "AMF_INVALID_ARG",
    "AMF_OUT_OF_RANGE",
    "AMF_OUT_OF_MEMORY",
    "AMF_INVALID_POINTER",
    "AMF_NO_INTERFACE",
    "AMF_NOT_IMPLEMENTED",
    "AMF_NOT_SUPPORTED",
    "AMF_NOT_FOUND",
    "AMF_ALREADY_INITIALIZED",
    "AMF_NOT_INITIALIZED",
    "AMF_INVALID_FORMAT",
    "AMF_WRONG_STATE",
    "AMF_FILE_NOT_OPEN",
    "AMF_NO_DEVICE",
    "AMF_DIRECTX_FAILED",
    "AMF_OPENCL_FAILED",
    "AMF_GLX_FAILED",
    "AMF_XV_FAILED",
    "AMF_ALSA_FAILED",
    "AMF_EOF",
    "AMF_REPEAT",
    "AMF_INPUT_FULL",
    "AMF_RESOLUTION_CHANGED",
    "AMF_RESOLUTION_UPDATED",
    "AMF_INVALID_DATA_TYPE",
    "AMF_INVALID_RESOLUTION",
    "AMF_CODEC_NOT_SUPPORTED",
    "AMF_SURFACE_FORMAT_NOT_SUPPORTED",
    "AMF_SURFACE_MUST_BE_SHARED",
    "AMF_DECODER_NOT_PRESENT",
    "AMF_DECODER_SURFACE_ALLOCATION_FAILED",
    "AMF_DECODER_NO_FREE_SURFACES",
    "AMF_ENCODER_NOT_PRESENT",
    "AMF_DEM_ERROR",
    "AMF_DEM_PROPERTY_READONLY",
    "AMF_DEM_REMOTE_DISPLAY_CREATE_FAILED",
    "AMF_DEM_START_ENCODING_FAILED",
    "AMF_DEM_QUERY_OUTPUT_FAILED",
    "AMF_TAN_CLIPPING_WAS_REQUIRED",
    "AMF_TAN_UNSUPPORTED_VERSION",
    "AMF_NEED_MORE_INPUT",
    "AMF_VULKAN_FAILED",
];

impl AmfResult {
    /// `AMF_OK`.
    pub const OK: Self = Self(0);

    /// Wraps a raw `AMF_RESULT` value.
    #[must_use]
    pub const fn from_raw(code: i32) -> Self {
        Self(code)
    }

    /// The raw `AMF_RESULT` value.
    #[must_use]
    pub const fn code(self) -> i32 {
        self.0
    }

    /// Whether this is `AMF_OK`.
    #[must_use]
    pub const fn is_ok(self) -> bool {
        self.0 == 0
    }

    /// The enumerator name from `core/Result.h`, or `"unknown AMF_RESULT"`.
    #[must_use]
    pub fn name(self) -> &'static str {
        usize::try_from(self.0)
            .ok()
            .and_then(|index| NAMES.get(index))
            .copied()
            .unwrap_or("unknown AMF_RESULT")
    }
}

impl fmt::Display for AmfResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.name(), self.0)
    }
}

/// Unpacked AMF runtime version returned by `AMFQueryVersion`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct AmfVersion {
    pub(crate) major: u16,
    pub(crate) minor: u16,
    pub(crate) release: u16,
    pub(crate) build: u16,
}

impl AmfVersion {
    /// Unpacks a 64-bit `AMF_FULL_VERSION` word.
    pub(crate) fn from_packed(packed: u64) -> Self {
        Self {
            major: u16::try_from((packed >> 48) & 0xFFFF).unwrap_or(0),
            minor: u16::try_from((packed >> 32) & 0xFFFF).unwrap_or(0),
            release: u16::try_from((packed >> 16) & 0xFFFF).unwrap_or(0),
            build: u16::try_from(packed & 0xFFFF).unwrap_or(0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::amf::ffi::make_full_version;

    #[test]
    fn names_match_result_header_enum_order() {
        assert_eq!(AmfResult::OK.name(), "AMF_OK");
        assert_eq!(AmfResult::from_raw(10).name(), "AMF_NOT_SUPPORTED");
        assert_eq!(AmfResult::from_raw(24).name(), "AMF_REPEAT");
        assert_eq!(AmfResult::from_raw(25).name(), "AMF_INPUT_FULL");
        assert_eq!(AmfResult::from_raw(36).name(), "AMF_ENCODER_NOT_PRESENT");
        assert_eq!(AmfResult::from_raw(44).name(), "AMF_NEED_MORE_INPUT");
        assert_eq!(AmfResult::from_raw(45).name(), "AMF_VULKAN_FAILED");
        assert_eq!(AmfResult::from_raw(99).name(), "unknown AMF_RESULT");
        assert_eq!(AmfResult::from_raw(-1).name(), "unknown AMF_RESULT");
    }

    #[test]
    fn display_includes_name_and_code() {
        assert_eq!(AmfResult::from_raw(25).to_string(), "AMF_INPUT_FULL (25)");
        assert!(AmfResult::OK.is_ok());
        assert!(!AmfResult::from_raw(1).is_ok());
    }

    #[test]
    fn version_unpacks_and_orders() {
        let v = AmfVersion::from_packed(make_full_version(1, 4, 24, 0));
        assert_eq!(
            v,
            AmfVersion {
                major: 1,
                minor: 4,
                release: 24,
                build: 0,
            }
        );
        let newer = AmfVersion::from_packed(make_full_version(1, 5, 3, 0));
        assert!(newer > v);
    }
}
