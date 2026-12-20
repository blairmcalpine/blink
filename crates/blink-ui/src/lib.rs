//! The blink settings window.
//!
//! `blink-app` calls [`run`] when started as `blink.exe --settings`, a
//! separate short-lived child process, so the engine process links eframe but
//! never initializes it. The window edits the config file and exits; the
//! engine reloads the config when that child process exits. There is no
//! other IPC. Whether blink starts at sign-in is not in the config: the
//! window reads and writes it through an [`AutostartSetting`] from the
//! caller.
//!
//! The window is a small egui form on eframe's OpenGL (glow) renderer. It
//! repaints only on input, never continuously; the text cursor does not
//! blink, so a focused text field stays idle too. It opens the file with
//! [`Config::load_unvalidated`] so out-of-range values show inline errors
//! instead of failing, validates the draft every frame with
//! [`Config::errors`], disables Save while any error remains, and writes with
//! [`Config::save_atomic`].

#![forbid(unsafe_code)]

#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod app;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod audio;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod autostart;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod draft;
pub mod icon;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod keys;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod theme;
#[expect(
    clippy::redundant_pub_crate,
    reason = "restricted visibility in a root-level module conflicts with the denied unreachable_pub"
)]
mod updater;

use std::cell::Cell;
use std::path::Path;
use std::sync::Arc;

pub use audio::{AudioDevice, AudioDevices};
pub use autostart::AutostartSetting;
use blink_config::{Config, ConfigError};
use eframe::egui;
use thiserror::Error;
pub use updater::AppUpdater;

/// How the settings window closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The user saved a changed, valid config to the file.
    Saved,
    /// The window closed without writing the file: the user cancelled,
    /// closed the window, or saved without changing the config (a changed
    /// [`AutostartSetting`] alone does not write the file).
    Cancelled,
    /// A seamless update was downloaded and launched; the engine should exit
    /// so the helper can replace the app and restart it.
    UpdateStarted,
}

/// Errors that keep the settings window from running.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum UiError {
    /// The config file exists but could not be read or parsed. The settings
    /// window does not open, so a file it cannot represent is never
    /// overwritten; an error dialog tells the user instead.
    #[error("failed to open the config for editing")]
    Load(#[from] ConfigError),
    /// eframe could not create the window or its OpenGL context.
    #[error("failed to show the window")]
    Window(#[from] eframe::Error),
}

/// Shows the settings window for the config at `config_path` and blocks
/// until it closes. A missing file opens with the defaults and is created on
/// save. This is `blink.exe --settings`.
///
/// With `autostart`, the window also has a "Start blink when I sign in"
/// checkbox, written on Save before the config. `audio_devices` populates the
/// output and input device drop-down menus (listed once before opening).
///
/// Call this at most once per process, from the main thread: it starts the
/// windowing event loop, which macOS requires on the main thread and winit
/// allows only once.
///
/// # Errors
///
/// Returns [`UiError::Load`] when the file cannot be read or parsed, after
/// showing a native error dialog where one is available (Windows, macOS).
/// Returns [`UiError::Window`] when the window cannot be shown. A failed
/// save is not an error: the window stays open and shows it.
pub fn run(
    config_path: &Path,
    autostart: Option<&dyn AutostartSetting>,
    audio_devices: AudioDevices,
    updater: Option<Arc<dyn AppUpdater>>,
) -> Result<Outcome, UiError> {
    let config = match Config::load_unvalidated(config_path) {
        Ok(config) => config,
        Err(err) => {
            show_load_error(config_path, &err);
            return Err(err.into());
        }
    };
    let outcome = Cell::new(Outcome::Cancelled);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("blink settings")
            .with_inner_size(app::INITIAL_SIZE)
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(window_icon()),
        renderer: eframe::Renderer::Glow,
        centered: true,
        ..eframe::NativeOptions::default()
    };
    let mut app = app::SettingsApp::new(config_path.to_owned(), config, &outcome)
        .with_audio_devices(audio_devices);
    if let Some(setting) = autostart {
        app = app.with_autostart(setting);
    }
    if let Some(updater) = updater {
        app = app.with_updater(updater);
    }
    let create: eframe::AppCreator<'_> = Box::new(|cc| {
        configure(&cc.egui_ctx);
        theme::install_system_font(&cc.egui_ctx);
        Ok(Box::new(app))
    });
    eframe::run_native("blink settings", options, create)?;
    let outcome = outcome.get();
    tracing::info!(?outcome, "settings window closed");
    Ok(outcome)
}

/// The blink icon for the window's title bar and taskbar button, in place
/// of eframe's default egui logo.
fn window_icon() -> egui::IconData {
    const SIZE: u32 = 64;
    egui::IconData {
        rgba: icon::rgba(SIZE),
        width: SIZE,
        height: SIZE,
    }
}

/// Applies the window's theme and turns off egui behaviour that does not fit
/// a small fixed-width form.
fn configure(ctx: &egui::Context) {
    theme::apply(ctx);
    ctx.options_mut(|options| {
        // Ctrl+plus and Ctrl+minus zoom would clip the window's fixed width.
        options.zoom_with_keyboard = false;
        // Ctrl+Q (Cmd+Q on macOS) would close the window and silently
        // discard edits, and could not be recorded as a hotkey.
        options.quit_shortcuts.clear();
    });
    // A blinking cursor repaints twice a second while a text field has focus.
    ctx.all_styles_mut(|style| style.visuals.text_cursor.blink = false);
}

/// Tells the user why the window will not open. The error itself is logged
/// by the caller, which gets it back from [`run`].
fn show_load_error(config_path: &Path, err: &ConfigError) {
    #[cfg(any(windows, target_os = "macos"))]
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("blink settings")
        .set_description(format!(
            "blink cannot open its settings file:\n{}\n\n{}\n\nFix or delete the file, \
             then open Settings again.",
            config_path.display(),
            blink_sys::ErrorChain(err)
        ))
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = (config_path, err);
}

#[cfg(test)]
mod tests {
    use blink_sys::ErrorChain;

    use super::*;

    #[test]
    fn configure_disables_zoom_quit_and_cursor_blink() {
        let ctx = egui::Context::default();
        configure(&ctx);
        ctx.options(|options| {
            assert!(!options.zoom_with_keyboard);
            assert_eq!(options.quit_shortcuts, []);
        });
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            assert!(!ctx.style_of(theme).visuals.text_cursor.blink);
        }
    }

    #[test]
    fn load_errors_render_with_their_source_chain() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "clip_seconds = \"long\"\n").unwrap();
        let err = Config::load_unvalidated(&path).unwrap_err();
        let message = ErrorChain(&err).to_string();
        let prefix = format!("failed to parse config {}", path.display());
        assert!(message.starts_with(&prefix), "{message}");
        assert!(message.contains(": "), "{message}");
    }
}
