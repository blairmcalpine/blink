//! Thread priority and background mode for blink's own threads.

use std::marker::PhantomData;

#[cfg(windows)]
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_MODE_BACKGROUND_END,
    THREAD_PRIORITY, THREAD_PRIORITY_BELOW_NORMAL,
};

use crate::SysError;
#[cfg(windows)]
use crate::error::Context as _;

/// A scheduling priority for one of blink's threads. Every level sits below
/// the game's threads, per the CPU rules in `docs/ARCHITECTURE.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ThreadPriority {
    /// Below normal priority: capture, encode, audio, the tray thread, and the
    /// clip cutter.
    BelowNormal,
}

/// Sets the calling thread's scheduling priority.
///
/// # Errors
///
/// `SysError::Windows` or `SysError::Os` if the OS call fails.
pub fn set_current_thread_priority(priority: ThreadPriority) -> Result<(), SysError> {
    #[cfg(windows)]
    {
        let level = match priority {
            ThreadPriority::BelowNormal => THREAD_PRIORITY_BELOW_NORMAL,
        };
        set_priority(level).context("set the thread priority")
    }
    #[cfg(target_os = "macos")]
    {
        let qos = match priority {
            ThreadPriority::BelowNormal => libc::qos_class_t::QOS_CLASS_UTILITY,
        };
        set_qos(qos, "set the thread QoS class")
    }
}

#[cfg(windows)]
fn set_priority(level: THREAD_PRIORITY) -> windows::core::Result<()> {
    // SAFETY: returns a pseudo-handle for the calling thread; no arguments.
    let thread = unsafe { GetCurrentThread() };
    // SAFETY: the pseudo-handle is always valid for the calling thread, and
    // `level` is one of the documented priority or mode constants.
    unsafe { SetThreadPriority(thread, level) }
}

#[cfg(target_os = "macos")]
fn set_qos(qos: libc::qos_class_t, context: &'static str) -> Result<(), SysError> {
    // SAFETY: sets QoS class on the calling thread with zero relative priority.
    let status = unsafe { libc::pthread_set_qos_class_self_np(qos, 0) };
    if status == 0 {
        Ok(())
    } else {
        Err(SysError::Os {
            context,
            source: std::io::Error::from_raw_os_error(status),
        })
    }
}

#[cfg(target_os = "macos")]
const IOPOL_TYPE_DISK: libc::c_int = 0;
#[cfg(target_os = "macos")]
const IOPOL_SCOPE_THREAD: libc::c_int = 1;
#[cfg(target_os = "macos")]
const IOPOL_THROTTLE: libc::c_int = 3;

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn qos_class_self() -> libc::qos_class_t;
    fn getiopolicy_np(iotype: libc::c_int, scope: libc::c_int) -> libc::c_int;
    fn setiopolicy_np(iotype: libc::c_int, scope: libc::c_int, policy: libc::c_int) -> libc::c_int;
}

#[cfg(target_os = "macos")]
fn set_io_policy(policy: libc::c_int, context: &'static str) -> Result<(), SysError> {
    // SAFETY: sets disk I/O policy for the calling thread only.
    let status = unsafe { setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_THREAD, policy) };
    if status == 0 {
        Ok(())
    } else {
        Err(SysError::Os {
            context,
            source: std::io::Error::last_os_error(),
        })
    }
}

/// The calling thread in background processing mode.
///
/// Background mode gives the thread very low CPU, I/O, and memory priority,
/// for disk-heavy work such as writing a clip. Leaving the mode (on drop)
/// restores the thread's previous priority.
///
/// Not `Send`: the mode belongs to the thread that entered it.
#[derive(Debug)]
pub struct BackgroundMode {
    #[cfg(target_os = "macos")]
    previous_qos: libc::qos_class_t,
    #[cfg(target_os = "macos")]
    previous_io_policy: libc::c_int,
    _thread_bound: PhantomData<*const ()>,
}

impl BackgroundMode {
    /// Enters background mode on the calling thread.
    ///
    /// # Errors
    ///
    /// `SysError::Windows` or `SysError::Os` if the OS call fails.
    pub fn enter() -> Result<Self, SysError> {
        #[cfg(windows)]
        {
            set_priority(THREAD_MODE_BACKGROUND_BEGIN).context("enter thread background mode")?;
            Ok(Self {
                _thread_bound: PhantomData,
            })
        }
        #[cfg(target_os = "macos")]
        {
            // SAFETY: reads the calling thread's current QoS class.
            let previous_qos = unsafe { qos_class_self() };
            // SAFETY: reads the calling thread's current disk I/O policy.
            let previous_io_policy = unsafe { getiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_THREAD) };
            set_qos(
                libc::qos_class_t::QOS_CLASS_BACKGROUND,
                "enter background QoS",
            )?;
            set_io_policy(IOPOL_THROTTLE, "throttle thread disk I/O")?;
            Ok(Self {
                previous_qos,
                previous_io_policy,
                _thread_bound: PhantomData,
            })
        }
    }
}

impl Drop for BackgroundMode {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Err(error) = set_priority(THREAD_MODE_BACKGROUND_END) {
            tracing::warn!(error = %crate::ErrorChain(&error), "failed to leave thread background mode");
        }
        #[cfg(target_os = "macos")]
        {
            if let Err(error) = set_qos(self.previous_qos, "restore thread QoS") {
                tracing::debug!(error = %crate::ErrorChain(&error), "could not restore thread QoS");
            }
            if self.previous_io_policy >= 0
                && let Err(error) =
                    set_io_policy(self.previous_io_policy, "restore thread disk I/O policy")
            {
                tracing::debug!(error = %crate::ErrorChain(&error), "could not restore thread disk I/O policy");
            }
        }
    }
}
