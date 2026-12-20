//! Audio capture errors.

/// Errors from starting or running audio capture.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum AudioError {
    /// Audio capture is not implemented on this platform.
    #[cfg(not(any(windows, target_os = "macos")))]
    #[error("audio capture is not available on this platform")]
    Unsupported,
    /// A macOS audio framework call failed.
    #[cfg(target_os = "macos")]
    #[error("failed to {context}: {message}")]
    Mac {
        /// What was being attempted.
        context: &'static str,
        /// Error detail or `OSStatus`.
        message: String,
    },
    /// A Windows API call failed.
    #[cfg(windows)]
    #[error("failed to {context}")]
    Windows {
        /// What was being attempted.
        context: &'static str,
        /// The underlying COM error.
        #[source]
        source: windows::core::Error,
    },
    /// A Windows call reported success but returned no object.
    #[cfg(windows)]
    #[error("{call} succeeded but returned no {what}")]
    NullOutput {
        /// The Windows function.
        call: &'static str,
        /// The output that was missing.
        what: &'static str,
    },
    /// The selected endpoint exists in Windows' device registry but is not
    /// currently active (for example unplugged or disabled).
    #[cfg(windows)]
    #[error("selected audio endpoint is not active (state {state:#x})")]
    DeviceInactive {
        /// `DEVICE_STATE_*` bitmask reported by `IMMDevice::GetState`.
        state: u32,
    },
    /// The selected endpoint has the wrong direction (for example an output
    /// device ID configured as the microphone).
    #[cfg(windows)]
    #[error("selected audio endpoint has the wrong data flow direction")]
    WrongDeviceFlow,
    /// The QPC clock could not be read.
    #[cfg(any(windows, target_os = "macos"))]
    #[error(transparent)]
    Clock(#[from] blink_sys::SysError),
    /// The endpoint accepted none of the capture formats blink can consume
    /// (48 kHz stereo float or 16-bit PCM, converted by the audio engine or
    /// native), and resampling is out of scope.
    #[error(
        "unsupported endpoint mix format: {sample_rate} Hz, {channels} channels, {bits} bits (tag {tag:#06x})"
    )]
    UnsupportedMixFormat {
        /// `WAVEFORMATEX::wFormatTag` of the mix format.
        tag: u16,
        /// Mix format sample rate.
        sample_rate: u32,
        /// Mix format channel count.
        channels: u16,
        /// Mix format container bits per sample.
        bits: u16,
    },
    /// The AAC encoder's output type does not describe 48 kHz stereo AAC-LC.
    #[error("AAC encoder reported an unexpected AudioSpecificConfig {0:02x?}")]
    InvalidAudioSpecificConfig(Vec<u8>),
    /// The encoder produced a frame larger than its output buffer, or a PCM
    /// chunk did not fit an input buffer.
    #[error("AAC encoder buffer of {0} bytes does not fit the expected layout")]
    InvalidEncoderBuffer(usize),
    /// The audio thread could not be spawned.
    #[error("failed to spawn the audio thread")]
    Spawn(#[source] std::io::Error),
    /// The audio thread exited before reporting whether startup succeeded.
    #[error("audio thread exited during startup")]
    StartupLost,
    /// The audio thread panicked.
    #[error("audio thread panicked")]
    ThreadPanicked,
}
