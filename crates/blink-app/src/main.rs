//! The blink binary.
//!
//! `blink` runs the recorder: a capture-plus-encode thread feeding NVENC
//! packets into the clip ring, an audio thread, a save thread, and the tray
//! and hotkey thread that drives them (see `engine`). Launching `blink`
//! directly opens the settings window once started, or asks the running
//! recorder to open its settings window if blink is already running.
//! `blink --silent` starts the recorder in the background without opening
//! settings, as autostart entries do. `blink --settings` runs the settings
//! window instead, as a separate short-lived process, so the recorder never
//! loads a UI toolkit.
//!
//! The recorder only runs on Windows and macOS; elsewhere the binary still
//! builds, and `--settings` works for UI development.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

// The modules below are direct children of the crate root, so restricted
// visibility on their items (`pub(crate)`) trips `clippy::redundant_pub_crate`,
// while plain `pub` trips the denied `unreachable_pub`. `expect` documents
// that conflict. The pure modules are only used by the Windows engine and by
// tests.
#[cfg(any(windows, target_os = "macos", test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod chime;
#[cfg(any(windows, target_os = "macos", test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod clip;
#[cfg(any(windows, target_os = "macos", test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod cut;
#[cfg(any(windows, target_os = "macos", test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod decide;
#[cfg(any(windows, target_os = "macos"))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod engine;
#[cfg(any(windows, target_os = "macos", test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod icon;
#[cfg(any(windows, target_os = "macos", test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod keys;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod logging;
#[cfg(any(windows, target_os = "macos", test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod mapping;
#[cfg(any(windows, target_os = "macos", test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod pipeline;
#[cfg(any(windows, target_os = "macos", test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod reload;
#[cfg(any(windows, target_os = "macos", test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod shared;
#[cfg(any(windows, target_os = "macos", test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod status;
#[cfg(any(windows, target_os = "macos", test))]
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod update;

use std::ffi::OsStr;
use std::process::ExitCode;

use blink_sys::{ErrorChain, SILENT_FLAG};

/// The argument that runs the settings window instead of the recorder.
const SETTINGS_FLAG: &str = "--settings";

/// Exit code returned by `--settings` when a seamless update has been staged
/// and the engine should exit so the helper can swap and relaunch blink.
#[cfg(any(windows, target_os = "macos"))]
const UPDATE_EXIT_CODE: u8 = 75;

/// Environment variable passing the running engine's PID to `--settings`.
#[cfg(any(windows, target_os = "macos"))]
const ENGINE_PID_ENV: &str = "BLINK_ENGINE_PID";

#[cfg(target_os = "macos")]
static MAIN_THREAD_ID: std::sync::OnceLock<std::thread::ThreadId> = std::sync::OnceLock::new();

fn main() -> ExitCode {
    #[cfg(target_os = "macos")]
    let _ = MAIN_THREAD_ID.set(std::thread::current().id());
    let mut settings = false;
    let mut silent = false;
    let mut unknown = Vec::new();
    for arg in std::env::args_os().skip(1) {
        if arg == OsStr::new(SETTINGS_FLAG) {
            settings = true;
        } else if arg == OsStr::new(SILENT_FLAG) {
            silent = true;
        } else {
            unknown.push(arg);
        }
    }

    let _log = logging::init(if settings { "blink-settings" } else { "blink" });
    logging::install_panic_hook(notify_crash);
    if !unknown.is_empty() {
        tracing::warn!(?unknown, "ignoring unknown arguments");
    }
    if settings {
        run_settings()
    } else {
        run_recorder(!silent)
    }
}

/// Runs the settings window on the default config file.
fn run_settings() -> ExitCode {
    let Some(path) = blink_config::default_config_path() else {
        tracing::error!("cannot locate the per-user config folder");
        return ExitCode::FAILURE;
    };
    #[cfg(any(windows, target_os = "macos"))]
    let run_key = RunKey::for_this_exe();
    #[cfg(any(windows, target_os = "macos"))]
    let autostart = run_key
        .as_ref()
        .map(|key| -> &dyn blink_ui::AutostartSetting { key });
    // Starting at sign-in is only implemented on Windows and macOS.
    #[cfg(not(any(windows, target_os = "macos")))]
    let autostart = None;
    let audio_devices = query_audio_devices();
    #[cfg(any(windows, target_os = "macos"))]
    let updater: Option<std::sync::Arc<dyn blink_ui::AppUpdater>> =
        Some(std::sync::Arc::new(engine::SettingsUpdater::default()));
    #[cfg(not(any(windows, target_os = "macos")))]
    let updater = None;
    match blink_ui::run(&path, autostart, audio_devices, updater) {
        Ok(blink_ui::Outcome::Saved) => {
            tracing::info!(path = %path.display(), "settings saved");
            ExitCode::SUCCESS
        }
        Ok(blink_ui::Outcome::Cancelled) => {
            tracing::info!("settings closed without saving");
            ExitCode::SUCCESS
        }
        Ok(blink_ui::Outcome::UpdateStarted) => {
            tracing::info!("settings closed to install update");
            #[cfg(any(windows, target_os = "macos"))]
            return ExitCode::from(UPDATE_EXIT_CODE);
            #[cfg(not(any(windows, target_os = "macos")))]
            ExitCode::SUCCESS
        }
        Err(error) => {
            tracing::error!(error = %ErrorChain(&error), "settings window failed");
            ExitCode::FAILURE
        }
    }
}

/// Starting this blink executable at sign-in.
#[cfg(any(windows, target_os = "macos"))]
struct RunKey {
    exe: std::path::PathBuf,
}

#[cfg(any(windows, target_os = "macos"))]
impl RunKey {
    /// `None`, with a warning, when the running executable's path is
    /// unknown; the settings window then has no startup row.
    fn for_this_exe() -> Option<Self> {
        std::env::current_exe()
            .inspect_err(|error| {
                tracing::warn!(error = %ErrorChain(error), "cannot locate blink executable for the startup setting");
            })
            .ok()
            .map(|exe| Self { exe })
    }
}

#[cfg(any(windows, target_os = "macos"))]
impl blink_ui::AutostartSetting for RunKey {
    fn read(&self) -> Result<blink_sys::Autostart, Box<dyn std::error::Error + Send + Sync>> {
        Ok(blink_sys::read_autostart(&self.exe)?)
    }

    fn write(&self, enabled: bool) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        Ok(blink_sys::write_autostart(&self.exe, enabled)?)
    }
}

/// Lists active output and input endpoints once before opening the settings
/// window. Runs only in the short-lived `--settings` process, never in the
/// capture engine.
#[cfg(any(windows, target_os = "macos"))]
fn query_audio_devices() -> blink_ui::AudioDevices {
    let mut error = None;
    let outputs = list_ui_devices(blink_audio::AudioDeviceKind::Output, &mut error);
    let inputs = list_ui_devices(blink_audio::AudioDeviceKind::Input, &mut error);
    blink_ui::AudioDevices {
        outputs,
        inputs,
        error,
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn list_ui_devices(
    kind: blink_audio::AudioDeviceKind,
    first_error: &mut Option<String>,
) -> Vec<blink_ui::AudioDevice> {
    match blink_audio::list_devices(kind) {
        // `blink-ui` defines its own plain `AudioDevice` type so it stays
        // independent of the FFI `blink-audio` crate.
        Ok(devices) => devices
            .into_iter()
            .map(|device| blink_ui::AudioDevice {
                id: device.id,
                name: device.name,
                is_default: device.is_default,
                is_bluetooth_hands_free: device.is_bluetooth_hands_free,
            })
            .collect(),
        Err(error) => {
            tracing::warn!(
                ?kind,
                error = %ErrorChain(&error),
                "cannot list audio devices for settings"
            );
            first_error.get_or_insert_with(|| "Could not list system audio devices.".to_owned());
            Vec::new()
        }
    }
}

/// Audio device enumeration is only available on Windows and macOS; elsewhere
/// settings still opens with System default selectable.
#[cfg(not(any(windows, target_os = "macos")))]
fn query_audio_devices() -> blink_ui::AudioDevices {
    blink_ui::AudioDevices::default()
}
/// Tells the user the process crashed; release builds have no console.
/// On macOS, `rfd` dialogs panic off the main thread, so worker crashes log
/// to `crash.log` without opening a dialog.
#[cfg(any(windows, target_os = "macos"))]
fn notify_crash(message: &str) {
    #[cfg(target_os = "macos")]
    if MAIN_THREAD_ID.get().copied() != Some(std::thread::current().id()) {
        return;
    }
    engine::show_error(message);
}

/// Other hosts have the panic on stderr already.
#[cfg(not(any(windows, target_os = "macos")))]
const fn notify_crash(_message: &str) {}

#[cfg(any(windows, target_os = "macos"))]
fn run_recorder(open_settings: bool) -> ExitCode {
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "blink starting");
    match engine::run(open_settings) {
        Ok(code) => code,
        Err(error) => {
            let message = ErrorChain(error.as_ref()).to_string();
            tracing::error!(error = message, "blink stopped");
            engine::show_error(&message);
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn run_recorder(_open_settings: bool) -> ExitCode {
    tracing::error!(
        "blink records on Windows and macOS only; \
         `blink {SETTINGS_FLAG}` opens the settings window on this host"
    );
    ExitCode::FAILURE
}
