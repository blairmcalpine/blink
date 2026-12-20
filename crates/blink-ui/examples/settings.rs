//! Opens the settings window for manual testing, without `blink-app`:
//!
//! ```sh
//! cargo run -p blink-ui --example settings -- [CONFIG_PATH]
//! ```
//!
//! `CONFIG_PATH` defaults to the user's config file. The startup row is
//! backed by memory here, so toggling it only logs.

use std::cell::Cell;
use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

use blink_sys::Autostart;

/// A start-at-sign-in setting that lives only in this process.
struct InMemory(Cell<Autostart>);

impl blink_ui::AutostartSetting for InMemory {
    fn read(&self) -> Result<Autostart, Box<dyn Error + Send + Sync>> {
        Ok(self.0.get())
    }

    fn write(&self, enabled: bool) -> Result<(), Box<dyn Error + Send + Sync>> {
        tracing::info!(enabled, "would change whether blink starts at sign-in");
        self.0.set(if enabled {
            Autostart::On
        } else {
            Autostart::Off
        });
        Ok(())
    }
}

fn main() -> ExitCode {
    tracing_subscriber::fmt().init();
    let Some(path) = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(blink_config::default_config_path)
    else {
        tracing::error!("no config path given and the default is unknown");
        return ExitCode::FAILURE;
    };
    let autostart = InMemory(Cell::new(Autostart::On));
    let audio_devices = blink_ui::AudioDevices {
        outputs: vec![
            blink_ui::AudioDevice {
                id: "{0.0.0.00000000}.{speakers}".to_owned(),
                name: "Speakers (Realtek Audio)".to_owned(),
                is_default: true,
                is_bluetooth_hands_free: false,
            },
            blink_ui::AudioDevice {
                id: "{0.0.0.00000000}.{headset}".to_owned(),
                name: "Headphones (HyperX Cloud II)".to_owned(),
                is_default: false,
                is_bluetooth_hands_free: false,
            },
        ],
        inputs: vec![
            blink_ui::AudioDevice {
                id: "{0.0.1.00000000}.{usb-mic}".to_owned(),
                name: "Microphone (HyperX QuadCast)".to_owned(),
                is_default: true,
                is_bluetooth_hands_free: false,
            },
            blink_ui::AudioDevice {
                id: "{0.0.1.00000000}.{bt-hfp}".to_owned(),
                name: "Headset (WH-1000XM5 Hands-Free)".to_owned(),
                is_default: false,
                is_bluetooth_hands_free: true,
            },
        ],
        error: None,
    };
    match blink_ui::run(&path, Some(&autostart), audio_devices, None) {
        Ok(outcome) => {
            tracing::info!(?outcome, path = %path.display(), "done");
            ExitCode::SUCCESS
        }
        Err(err) => {
            tracing::error!(error = %blink_sys::ErrorChain(&err), "settings failed");
            ExitCode::FAILURE
        }
    }
}
