//! Win32 plumbing shared by blink's crates.
//!
//! The capture, audio, and app crates all need a few small Windows services
//! that have nothing to do with capture or audio themselves: the shared QPC
//! clock ([`QpcClock`], `qpc_now`), thread priority
//! (`set_current_thread_priority`, `BackgroundMode`), a single-instance mutex
//! (`SingleInstance`), a named event a second copy sets to wake the first
//! (`NamedEvent`), a message pump for the tray thread (`pump_messages`),
//! asynchronous playback of short in-memory sounds (`play_wav`), and
//! starting blink at sign-in (`read_autostart`, `write_autostart`, which own
//! blink's per-user Run value). They live here once, as safe wrappers, so
//! `blink-app` (which forbids `unsafe`) can use them and the FFI crates do
//! not duplicate them.
//!
//! A few portable helpers live here for the same reason, because every crate
//! that needs them already depends on this one: [`Backoff`], the retry delay
//! every reconnect loop uses; [`ErrorChain`], which renders an error with its
//! sources for logs and dialogs; and [`rename_replacing`] and
//! [`rename_no_replace`], which retry the sharing violations antivirus causes
//! on Windows.
//!
//! On other hosts only the portable items exist ([`QpcClock`]'s arithmetic,
//! [`SysError`], [`Autostart`], and the helpers above), so the workspace
//! still builds and their logic is unit tested everywhere. Every `unsafe` block needs a
//! `// SAFETY:` comment and may contain only one unsafe operation.

mod autostart;
mod backoff;
mod clock;
#[cfg_attr(
    any(windows, target_os = "macos"),
    expect(
        clippy::redundant_pub_crate,
        reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
    )
)]
mod error;
mod error_chain;
#[cfg(any(windows, target_os = "macos"))]
mod event;
mod fs;
#[cfg(any(windows, target_os = "macos"))]
#[cfg_attr(
    target_os = "macos",
    expect(
        clippy::redundant_pub_crate,
        reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
    )
)]
mod instance;
#[cfg(any(windows, target_os = "macos"))]
mod messages;
#[cfg(windows)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod registry;
#[cfg(any(windows, target_os = "macos", test))]
mod sound;
#[cfg(any(windows, target_os = "macos"))]
mod thread;

pub use autostart::{Autostart, SILENT_FLAG};
#[cfg(any(windows, target_os = "macos"))]
pub use autostart::{read_autostart, write_autostart};
pub use backoff::Backoff;
pub use clock::QpcClock;
#[cfg(any(windows, target_os = "macos"))]
pub use clock::{qpc_counter, qpc_now};
pub use error::SysError;
pub use error_chain::ErrorChain;
#[cfg(any(windows, target_os = "macos"))]
pub use event::NamedEvent;
pub use fs::{open_folder, rename_no_replace, rename_replacing};
#[cfg(any(windows, target_os = "macos"))]
pub use instance::SingleInstance;
#[cfg(any(windows, target_os = "macos"))]
pub use messages::pump_messages;
#[cfg(target_os = "macos")]
pub use messages::take_reopen_request;
#[cfg(any(windows, target_os = "macos"))]
pub use sound::play_wav;
#[cfg(any(windows, target_os = "macos"))]
pub use thread::{BackgroundMode, ThreadPriority, set_current_thread_priority};
