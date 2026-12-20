//! NVENC H.264 encoder backend (NVIDIA GPUs on Windows).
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
mod ffi;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a nested backend module conflicts with the denied unreachable_pub"
)]
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows NVENC encoder")
)]
mod params;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a nested backend module conflicts with the denied unreachable_pub"
)]
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows NVENC encoder")
)]
mod status;

#[cfg(windows)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a nested backend module conflicts with the denied unreachable_pub"
)]
pub(crate) use encoder::Encoder as NvencEncoder;
#[cfg(windows)]
pub use encoder::MAX_REGISTERED_TEXTURES;
pub use status::NvencStatus;
