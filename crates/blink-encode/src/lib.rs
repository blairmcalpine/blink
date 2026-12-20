//! Hardware H.264 encoding for blink.
//!
//! On Windows, [`Encoder`] dispatches to the active GPU vendor's hardware
//! encoder (NVIDIA NVENC via `nvEncodeAPI64.dll` or AMD AMF via
//! `amfrt64.dll`), encoding D3D11 NV12 (or BGRA) textures directly into Annex
//! B access units plus [`PacketMeta`](blink_ring::media::PacketMeta) for the
//! ring. On macOS, [`Encoder`] uses `VideoToolbox`. Nothing is read back to
//! the CPU except the compressed bitstream. `Encoder::video_format` gives the
//! SPS/PPS for `ClipRing::set_video_format`.
//!
//! On other hosts only the portable types ([`EncoderConfig`], [`Preset`],
//! [`NvencStatus`], [`AmfResult`], and the error enums they use) exist, so the
//! workspace still builds and their logic is unit tested. Every `unsafe` block
//! needs a `// SAFETY:` comment and may contain only one unsafe operation.

// The helper modules below are direct children of the crate root, so any
// restricted visibility on their items (`pub(crate)`) trips
// `clippy::redundant_pub_crate`, while plain `pub` trips the denied
// `unreachable_pub`. `expect` documents that conflict.
mod amf;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows encoder")
)]
mod annexb;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
#[cfg_attr(
    all(not(windows), not(target_os = "macos"), not(test)),
    expect(dead_code, reason = "used only by the hardware encoder")
)]
mod config;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
#[cfg_attr(
    all(not(windows), not(target_os = "macos"), not(test)),
    expect(dead_code, reason = "used only by the hardware encoder")
)]
mod idr;
mod nvenc;

#[cfg(any(windows, target_os = "macos"))]
mod error;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod windows;

pub use amf::AmfResult;
pub use annexb::ParameterSetError;
pub use config::{EncoderConfig, EncoderConfigError, Preset};
#[cfg(any(windows, target_os = "macos"))]
pub use error::EncodeError;
#[cfg(target_os = "macos")]
pub use mac::{EncodedFrame, Encoder, MAX_REGISTERED_TEXTURES};
pub use nvenc::NvencStatus;
#[cfg(windows)]
pub use windows::{EncodedFrame, Encoder, EncoderBackend, MAX_REGISTERED_TEXTURES};
