//! AMD AMF H.264 encoder backend (AMD GPUs on Windows).
//!
//! `ffi`, `params`, and `status` are pure layouts and logic so they compile
//! and run unit tests on every host.

#[cfg(windows)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a nested backend module conflicts with the denied unreachable_pub"
)]
mod encoder;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a nested backend module conflicts with the denied unreachable_pub"
)]
#[cfg_attr(
    not(windows),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
mod ffi;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a nested backend module conflicts with the denied unreachable_pub"
)]
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
mod params;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a nested backend module conflicts with the denied unreachable_pub"
)]
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
mod status;

#[cfg(windows)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a nested backend module conflicts with the denied unreachable_pub"
)]
pub(crate) use encoder::Encoder as AmfEncoder;
#[cfg(windows)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a nested backend module conflicts with the denied unreachable_pub"
)]
pub(crate) use ffi::{AMF_CODEC_NOT_SUPPORTED, AMF_ENCODER_NOT_PRESENT};
pub use status::AmfResult;
