//! DXGI Desktop Duplication capture for blink.
//!
//! `create_device` makes the hardware D3D11 device that capture and the
//! encoder share, and `DesktopDuplicator` turns one output into a stream of
//! `CaptureEvent`s: NV12 textures on that device (BGRA where the video
//! processor cannot convert), acquired at most once per
//! slot of the target frame rate and stamped with the slot's `blink_ring`
//! `Timestamp` on the shared QPC timeline. Frames never leave
//! the GPU. The duplicator recovers from `DXGI_ERROR_ACCESS_LOST` on display
//! mode changes and reports size changes.
//!
//! Windows only. On other hosts the crate is a stub: [`create_device`] exists
//! but always returns `CaptureError::Unsupported`, so callers report that
//! capture is unavailable instead of silently doing nothing. Every `unsafe`
//! block needs a `// SAFETY:` comment and may contain only one unsafe
//! operation.

// The internal helper modules below are direct children of the crate root, so
// any restricted visibility on their items (`pub(crate)` or `pub(super)`, which
// are the same here) trips `clippy::redundant_pub_crate`, while plain `pub`
// trips the denied `unreachable_pub`. `expect` documents that conflict.
#[cfg(any(windows, test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod decision;
#[cfg(any(windows, test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod schedule;

#[cfg(windows)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod convert;
#[cfg(windows)]
mod device;
#[cfg(windows)]
mod duplicator;
#[cfg_attr(
    windows,
    expect(
        clippy::redundant_pub_crate,
        reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
    )
)]
mod error;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(not(any(windows, target_os = "macos")))]
mod unsupported;

#[cfg(windows)]
pub use device::{AdapterInfo, CaptureDevice, GpuVendor, create_device};
#[cfg(windows)]
pub use duplicator::{CaptureEvent, CapturedFrame, DesktopDuplicator, TEXTURE_POOL_SIZE};
pub use error::CaptureError;
#[cfg(target_os = "macos")]
pub use mac::{
    AdapterInfo, CaptureDevice, CaptureEvent, CapturedFrame, DesktopDuplicator, TEXTURE_POOL_SIZE,
    create_device,
};
#[cfg(not(any(windows, target_os = "macos")))]
pub use unsupported::{CaptureDevice, create_device};
