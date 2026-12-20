//! A named mutex/lockfile that keeps a second copy of the engine from starting.

#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
#[cfg(windows)]
use windows::Win32::System::Threading::CreateMutexW;
#[cfg(windows)]
use windows::core::HSTRING;

use crate::SysError;
#[cfg(windows)]
use crate::error::Context as _;
#[cfg(target_os = "macos")]
use crate::error::OsContext as _;

/// Ownership of a per-session lock, held while the process runs so a second
/// copy can tell that one is already running. Released on drop.
#[derive(Debug)]
pub struct SingleInstance {
    #[cfg(windows)]
    handle: HANDLE,
    #[cfg(target_os = "macos")]
    _file: std::fs::File,
}

impl SingleInstance {
    /// Creates (or opens) the named lock `name`, such as `Local\blink-engine`.
    /// Returns `None` when another process already holds it.
    ///
    /// # Errors
    ///
    /// `SysError::Windows` or `SysError::Os` if the lock cannot be created
    /// or acquired.
    pub fn acquire(name: &str) -> Result<Option<Self>, SysError> {
        #[cfg(windows)]
        {
            let name = HSTRING::from(name);
            // SAFETY: default security attributes (null), no initial ownership
            // (the mutex is only used for its name), and `name` is a
            // NUL-terminated wide string that outlives the call.
            let handle = unsafe { CreateMutexW(None, false, &name) }
                .context("create the single-instance mutex")?;
            // SAFETY: no preconditions; it reads this thread's last error, which
            // CreateMutexW sets to ERROR_ALREADY_EXISTS when the name exists.
            let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
            let instance = Self { handle };
            Ok((!existed).then_some(instance))
        }
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::io::AsRawFd as _;

            let path = ipc_path(name, "lock");
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).os_context("create the blink runtime folder")?;
            }
            let file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&path)
                .os_context("open the single-instance lock file")?;
            // SAFETY: `file` holds a valid open file descriptor for the duration
            // of the call; `LOCK_EX | LOCK_NB` requests a non-blocking exclusive
            // advisory lock.
            let status = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
            if status == 0 {
                Ok(Some(Self { _file: file }))
            } else {
                let err = std::io::Error::last_os_error();
                if err.raw_os_error() == Some(libc::EWOULDBLOCK) {
                    Ok(None)
                } else {
                    Err(SysError::Os {
                        context: "lock the single-instance file",
                        source: err,
                    })
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn ipc_path(name: &str, ext: &str) -> std::path::PathBuf {
    let safe_name: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let base = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .map_or_else(std::env::temp_dir, |home| {
            home.join("Library")
                .join("Application Support")
                .join("blink")
        });
    base.join(format!("{safe_name}.{ext}"))
}

#[cfg(windows)]
impl Drop for SingleInstance {
    fn drop(&mut self) {
        // SAFETY: `handle` came from CreateMutexW and is closed exactly once.
        if let Err(error) = unsafe { CloseHandle(self.handle) } {
            tracing::warn!(
                error = %crate::ErrorChain(&error),
                "failed to close the single-instance mutex"
            );
        }
    }
}
