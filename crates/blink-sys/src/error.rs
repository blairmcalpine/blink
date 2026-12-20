//! Errors from the Win32 wrappers.

/// Errors from the clock, thread, and instance wrappers.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SysError {
    /// A Windows API call failed.
    #[cfg(windows)]
    #[error("failed to {context}")]
    Windows {
        /// What was being attempted.
        context: &'static str,
        /// The underlying Windows error.
        #[source]
        source: windows::core::Error,
    },
    /// A macOS system call failed.
    #[cfg(target_os = "macos")]
    #[error("failed to {context}")]
    Os {
        /// What was being attempted.
        context: &'static str,
        /// The underlying OS error.
        #[source]
        source: std::io::Error,
    },
    /// `QueryPerformanceFrequency` returned a non-positive frequency.
    #[error("invalid QPC frequency {0}")]
    InvalidQpcFrequency(i64),
    /// A sound to play is not a well-formed WAV file image.
    #[cfg(any(windows, target_os = "macos"))]
    #[error("the sound is not a well-formed WAV image")]
    InvalidWav,
    /// The OS could not play a sound.
    #[cfg(any(windows, target_os = "macos"))]
    #[error("could not play the sound")]
    PlaySound,
}

/// Attaches context to a `std::io::Result` on macOS.
#[cfg(target_os = "macos")]
pub(crate) trait OsContext<T> {
    fn os_context(self, context: &'static str) -> Result<T, SysError>;
}

#[cfg(target_os = "macos")]
impl<T> OsContext<T> for std::io::Result<T> {
    fn os_context(self, context: &'static str) -> Result<T, SysError> {
        self.map_err(|source| SysError::Os { context, source })
    }
}

/// Attaches context to a `windows` result.
#[cfg(windows)]
pub(crate) trait Context<T> {
    fn context(self, context: &'static str) -> Result<T, SysError>;
}

#[cfg(windows)]
impl<T> Context<T> for windows::core::Result<T> {
    fn context(self, context: &'static str) -> Result<T, SysError> {
        self.map_err(|source| SysError::Windows { context, source })
    }
}
