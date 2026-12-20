//! Update check and seamless install hook for the settings window.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use eframe::egui;

/// Host-provided updater invoked only when the `--settings` window opens.
pub trait AppUpdater: Send + Sync {
    /// Checks once for a newer release (called on a background thread when the
    /// settings window opens). Returns `Some(version)` when an update is
    /// available.
    fn check(&self) -> Option<String>;

    /// Downloads, verifies, and launches the seamless update helper.
    ///
    /// # Errors
    ///
    /// Returns a user-facing error message if downloading, verifying, or
    /// launching the helper fails.
    fn install(&self) -> Result<(), String>;
}

/// Current state of the settings window's update check/install flow.
pub(crate) enum UpdateState {
    Idle,
    Available { version: String },
    Installing { version: String },
    Installed,
    Error { version: String, message: String },
}

enum WorkerEvent {
    CheckDone(Option<String>),
    InstallDone(Result<(), String>),
}

/// Drives [`AppUpdater`] on short-lived worker threads without blocking egui.
pub(crate) struct UpdateSlot {
    updater: Arc<dyn AppUpdater>,
    state: UpdateState,
    rx: Option<Receiver<WorkerEvent>>,
    started_check: bool,
}

impl UpdateSlot {
    pub(crate) fn new(updater: Arc<dyn AppUpdater>) -> Self {
        Self {
            updater,
            state: UpdateState::Idle,
            rx: None,
            started_check: false,
        }
    }

    pub(crate) const fn state(&self) -> &UpdateState {
        &self.state
    }

    /// Starts the one-shot update check on the first frame so we have an
    /// `egui::Context` to repaint when the result arrives.
    pub(crate) fn start_check_once(&mut self, ctx: &egui::Context) {
        if self.started_check {
            return;
        }
        self.started_check = true;
        let updater = Arc::clone(&self.updater);
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("blink-settings-update-check".to_owned())
            .spawn(move || {
                let result = updater.check();
                let _ = tx.send(WorkerEvent::CheckDone(result));
                ctx.request_repaint();
            });
        if spawned.is_ok() {
            self.rx = Some(rx);
        }
    }

    /// Starts downloading and launching the seamless update helper.
    pub(crate) fn start_install(&mut self, ctx: &egui::Context) {
        let version = match &self.state {
            UpdateState::Available { version } | UpdateState::Error { version, .. } => {
                version.clone()
            }
            UpdateState::Idle | UpdateState::Installing { .. } | UpdateState::Installed => return,
        };
        self.state = UpdateState::Installing {
            version: version.clone(),
        };
        let updater = Arc::clone(&self.updater);
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("blink-settings-update-install".to_owned())
            .spawn(move || {
                let result = updater.install();
                let _ = tx.send(WorkerEvent::InstallDone(result));
                ctx.request_repaint();
            });
        if spawned.is_ok() {
            self.rx = Some(rx);
        } else {
            self.state = UpdateState::Error {
                version,
                message: "Could not start update download.".to_owned(),
            };
        }
    }

    /// Polls for completion of an active check or install.
    pub(crate) fn poll(&mut self) {
        let Some(rx) = &self.rx else {
            return;
        };
        match rx.try_recv() {
            Ok(WorkerEvent::CheckDone(Some(version))) => {
                self.rx = None;
                self.state = UpdateState::Available { version };
            }
            Ok(WorkerEvent::CheckDone(None)) => {
                self.rx = None;
                self.state = UpdateState::Idle;
            }
            Ok(WorkerEvent::InstallDone(Ok(()))) => {
                self.rx = None;
                self.state = UpdateState::Installed;
            }
            Ok(WorkerEvent::InstallDone(Err(message))) => {
                self.rx = None;
                let version = match &self.state {
                    UpdateState::Installing { version } => version.clone(),
                    UpdateState::Idle
                    | UpdateState::Available { .. }
                    | UpdateState::Installed
                    | UpdateState::Error { .. } => String::new(),
                };
                self.state = UpdateState::Error { version, message };
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx = None;
                if let UpdateState::Installing { version } = &self.state {
                    self.state = UpdateState::Error {
                        version: version.clone(),
                        message: "Update worker stopped unexpectedly.".to_owned(),
                    };
                }
            }
        }
    }
}
