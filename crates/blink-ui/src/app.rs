//! The settings window: an [`eframe::App`] that edits a [`Draft`] in place
//! and validates it every frame.

use blink_sys::ErrorChain;
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;

use blink_config::{
    AUDIO_BITRATES_KBPS, AUDIO_VOLUME_RANGE, CLIP_SECONDS_RANGE, Config,
    STRETCH_TO_DIMENSION_RANGE, VIDEO_BITRATE_KBPS_RANGE,
};
use eframe::egui;

use crate::Outcome;
use crate::audio::{self, AudioDevice, AudioDevices};
use crate::autostart::{AutostartSetting, Toggle};
use crate::draft::{Draft, Errors, SaveDecision, decide, fps_choices};
use crate::keys::{Recorder, Step};
use crate::theme;
use crate::updater::{AppUpdater, UpdateSlot, UpdateState};

/// Whether this platform has a native folder picker for Browse.
const CAN_BROWSE: bool = cfg!(any(windows, target_os = "macos"));

/// The window's width, in points. Its height follows the form.
const WINDOW_WIDTH: f32 = 460.0;

/// Margin around the form and the action bar, in points.
const WINDOW_MARGIN: i8 = 16;

/// Shared label column width, in points, across all sections.
const LABEL_COLUMN_WIDTH: f32 = 110.0;

/// Fixed width for the audio device drop-down menus so long Windows endpoint
/// names truncate cleanly without stretching the grid column.
const DEVICE_MENU_WIDTH: f32 = 280.0;

/// The size the window opens at, before the first frame measures the form.
pub(crate) const INITIAL_SIZE: [f32; 2] = [WINDOW_WIDTH, 465.0];

/// Something the window asks of its host after a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Request {
    /// Show the folder picker for the output folder.
    Browse,
}

pub(crate) struct SettingsApp<'a> {
    config_path: PathBuf,
    /// The config as opened, so an unchanged Save skips the write.
    loaded: Config,
    draft: Draft,
    fps_options: Vec<u32>,
    recorder: Recorder,
    /// A problem with the draft that validation cannot see, such as a failed
    /// write, and the draft it was for. Shown until the draft changes.
    status: Option<(Draft, String)>,
    outcome: &'a Cell<Outcome>,
    /// The start-at-sign-in row, when the host can read and write it.
    autostart: Option<Toggle<'a>>,
    /// Active audio endpoints listed once when the window opened.
    audio_devices: AudioDevices,
    /// Optional one-shot update checker/installer invoked on window open.
    updater: Option<UpdateSlot>,
}

impl<'a> SettingsApp<'a> {
    pub(crate) fn new(config_path: PathBuf, loaded: Config, outcome: &'a Cell<Outcome>) -> Self {
        Self {
            config_path,
            draft: Draft::from_config(&loaded),
            fps_options: fps_choices(loaded.fps),
            loaded,
            recorder: Recorder::default(),
            status: None,
            outcome,
            autostart: None,
            audio_devices: AudioDevices::default(),
            updater: None,
        }
    }

    /// Adds the start-at-sign-in row, reading its current state now.
    pub(crate) fn with_autostart(mut self, setting: &'a dyn AutostartSetting) -> Self {
        self.autostart = Some(Toggle::new(setting));
        self
    }

    /// Supplies the active audio endpoints to offer in the device menus.
    pub(crate) fn with_audio_devices(mut self, devices: AudioDevices) -> Self {
        self.audio_devices = devices;
        self
    }

    /// Supplies the updater checked once when the window opens.
    pub(crate) fn with_updater(mut self, updater: Arc<dyn AppUpdater>) -> Self {
        self.updater = Some(UpdateSlot::new(updater));
        self
    }

    /// Draws one frame.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui) -> Option<Request> {
        self.record_keys(ui.ctx());
        if let Some(updater) = &mut self.updater {
            updater.start_check_once(ui.ctx());
            updater.poll();
            if matches!(updater.state(), UpdateState::Installed) {
                self.outcome.set(Outcome::UpdateStarted);
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        let errors = Errors::of(&self.draft.to_config());

        let bar = egui::Frame::new()
            .fill(ui.visuals().panel_fill)
            .inner_margin(egui::Margin::symmetric(WINDOW_MARGIN, 12));
        let actions = egui::Panel::bottom("actions").frame(bar).show(ui, |ui| {
            let status = self
                .status
                .as_ref()
                .filter(|(draft, _)| *draft == self.draft)
                .map(|(_, message)| message);
            for message in errors.other.iter().chain(status) {
                ui.colored_label(ui.visuals().error_fg_color, message);
            }
            let buttons = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
            let layout = egui::Layout::right_to_left(egui::Align::Center);
            ui.allocate_ui_with_layout(buttons, layout, |ui| {
                let size = egui::vec2(72.0, 0.0);
                let save = egui::Button::new(egui::RichText::new("Save").color(theme::ON_ACCENT))
                    .fill(theme::ACCENT)
                    .stroke(egui::Stroke::NONE)
                    .min_size(size);
                if ui.add_enabled(errors.is_empty(), save).clicked() {
                    self.save(ui.ctx());
                }
                if ui.add(egui::Button::new("Cancel").min_size(size)).clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                // Keep the update control in the already-allocated left side
                // of the bottom bar so appearing never shifts layout or height.
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    self.update_control(ui);
                });
            });
        });

        let frame = egui::Frame::central_panel(ui.style()).inner_margin(WINDOW_MARGIN);
        let margin = frame.inner_margin.bottomf();
        let form = egui::CentralPanel::default()
            .frame(frame)
            .show(ui, |ui| ui.scope(|ui| self.fields(ui, &errors)));

        fit_height(
            ui.ctx(),
            form.inner.response.rect.bottom() + margin + actions.response.rect.height(),
        );
        form.inner.inner.then_some(Request::Browse)
    }

    /// Renders the inline update button/status inside the fixed-height bottom
    /// bar so discovering an update never causes layout shift or resize.
    fn update_control(&mut self, ui: &mut egui::Ui) {
        let Some(updater) = &mut self.updater else {
            return;
        };
        let mut start_install = false;
        match updater.state() {
            UpdateState::Idle | UpdateState::Installed => {}
            UpdateState::Available { version } => {
                ui.label(
                    egui::RichText::new(format!("v{version} available"))
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
                if ui.small_button("Update").clicked() {
                    start_install = true;
                }
            }
            UpdateState::Installing { version } => {
                ui.label(
                    egui::RichText::new(format!("Updating to v{version}…"))
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            }
            UpdateState::Error { message, .. } => {
                ui.colored_label(ui.visuals().error_fg_color, "Update failed")
                    .on_hover_text(message);
                if ui.small_button("Retry").clicked() {
                    start_install = true;
                }
            }
        }
        if start_install {
            updater.start_install(ui.ctx());
        }
    }

    /// Lays out the form sections. Returns whether Browse was clicked.
    fn fields(&mut self, ui: &mut egui::Ui, errors: &Errors) -> bool {
        let browse = section(ui, "Clips", |ui| self.clip_fields(ui, errors));
        ui.separator();
        section(ui, "Video", |ui| self.video_fields(ui, errors));
        ui.separator();
        section(ui, "Audio", |ui| self.audio_fields(ui, errors));
        ui.separator();
        section(ui, "General", |ui| self.general_fields(ui));
        browse
    }

    /// Lays out the clip settings. Returns whether Browse was clicked.
    fn clip_fields(&mut self, ui: &mut egui::Ui, errors: &Errors) -> bool {
        let draft = &mut self.draft;
        let mut browse = false;

        row(ui, "Output folder", errors.output_dir.as_deref(), |ui| {
            let layout = egui::Layout::right_to_left(egui::Align::Center);
            ui.with_layout(layout, |ui| {
                browse = CAN_BROWSE && ui.button("Browse…").clicked();
                ui.add(
                    egui::TextEdit::singleline(&mut draft.output_dir)
                        .desired_width(ui.available_width()),
                );
            });
        });

        row(ui, "Clip length", errors.clip_seconds.as_deref(), |ui| {
            ui.add(number(&mut draft.clip_seconds, &CLIP_SECONDS_RANGE, 1.0).suffix(" s"));
        });

        let problem = self.recorder.problem().map(crate::keys::Problem::message);
        row(ui, "Hotkey", problem.or(errors.hotkey.as_deref()), |ui| {
            if self.recorder.is_recording() {
                ui.strong("Press keys… (Esc cancels)");
                if ui.button("Stop").clicked() {
                    self.recorder.stop();
                }
            } else {
                ui.strong(draft.hotkey.to_string());
                if ui.button("Record").clicked() {
                    ui.memory_mut(egui::Memory::stop_text_input);
                    self.recorder.start();
                }
            }
        });
        browse
    }

    /// Lays out the video settings.
    fn video_fields(&mut self, ui: &mut egui::Ui, errors: &Errors) {
        let draft = &mut self.draft;
        row(ui, "Frame rate", errors.fps.as_deref(), |ui| {
            menu(ui, "fps", &mut draft.fps, &self.fps_options, "fps");
        });

        row(ui, "Video bitrate", errors.video_bitrate.as_deref(), |ui| {
            let range = &VIDEO_BITRATE_KBPS_RANGE;
            ui.add(number(&mut draft.video_bitrate_kbps, range, 100.0).suffix(" kbit/s"));
        });

        row(ui, "Stretch to", errors.stretch_to.as_deref(), |ui| {
            ui.checkbox(&mut draft.stretch_enabled, "On");
            ui.add_enabled_ui(draft.stretch_enabled, |ui| {
                let range = &STRETCH_TO_DIMENSION_RANGE;
                ui.add(number(&mut draft.stretch.width, range, 1.0));
                ui.label("×");
                ui.add(number(&mut draft.stretch.height, range, 1.0));
            });
        });
    }

    /// Lays out app-wide settings, including Startup when supported.
    fn general_fields(&mut self, ui: &mut egui::Ui) {
        row(ui, "Save sound", None, |ui| {
            ui.checkbox(
                &mut self.draft.save_sound,
                "Play a sound when a clip is saved",
            );
        });
        if let Some(toggle) = &mut self.autostart {
            let error = toggle.error();
            row(ui, "Startup", error.as_deref(), |ui| {
                ui.add_enabled_ui(toggle.is_readable(), |ui| {
                    let checkbox = ui.checkbox(&mut toggle.checked, "Start blink when I sign in");
                    if checkbox.changed() {
                        self.status = None;
                    }
                });
            });
            if let Some(note) = toggle.note() {
                note_row(ui, note);
            }
        }
    }

    /// Lays out the system audio and microphone rows.
    fn audio_fields(&mut self, ui: &mut egui::Ui, errors: &Errors) {
        let draft = &mut self.draft;
        let devices_known = self.audio_devices.error.is_none();
        row(ui, "System audio", errors.audio_bitrate.as_deref(), |ui| {
            ui.checkbox(&mut draft.audio_enabled, "Record system audio");
            ui.add_enabled_ui(draft.audio_enabled, |ui| {
                let bitrate = &mut draft.audio_bitrate_kbps;
                menu(ui, "audio_bitrate", bitrate, &AUDIO_BITRATES_KBPS, "kbit/s");
            });
        });

        row(ui, "Output device", errors.audio_device.as_deref(), |ui| {
            ui.add_enabled_ui(draft.audio_enabled, |ui| {
                device_menu(
                    ui,
                    "audio_device",
                    &mut draft.audio_device,
                    &self.audio_devices.outputs,
                    devices_known,
                );
            });
        });
        if let Some(error) = &self.audio_devices.error {
            note_row(ui, error);
        }
        if draft.audio_enabled
            && audio::is_bluetooth_hands_free_selected(
                draft.audio_device.as_deref(),
                &self.audio_devices.outputs,
            )
        {
            note_row(
                ui,
                "Using a Bluetooth hands-free output switches the headset to low-quality mono audio.",
            );
        }

        row(ui, "Output volume", errors.audio_volume.as_deref(), |ui| {
            ui.add_enabled_ui(draft.audio_enabled, |ui| {
                volume_slider(ui, &mut draft.audio_volume);
            });
        });

        row(ui, "Microphone", None, |ui| {
            ui.add_enabled_ui(draft.audio_enabled, |ui| {
                ui.checkbox(&mut draft.mic_enabled, "Record microphone")
                    .on_disabled_hover_text("Turn on system audio to record the microphone.");
            });
        });

        let mic_active = draft.audio_enabled && draft.mic_enabled;
        row(ui, "Input device", errors.mic_device.as_deref(), |ui| {
            ui.add_enabled_ui(mic_active, |ui| {
                device_menu(
                    ui,
                    "mic_device",
                    &mut draft.mic_device,
                    &self.audio_devices.inputs,
                    devices_known,
                );
            });
        });
        if mic_active
            && audio::is_bluetooth_hands_free_selected(
                draft.mic_device.as_deref(),
                &self.audio_devices.inputs,
            )
        {
            note_row(
                ui,
                "Using a Bluetooth headset mic switches the headset to low-quality mono audio.",
            );
        }

        row(ui, "Input volume", errors.mic_volume.as_deref(), |ui| {
            ui.add_enabled_ui(mic_active, |ui| {
                volume_slider(ui, &mut draft.mic_volume);
            });
        });
    }

    /// Routes this frame's key events to the recorder while it records, so
    /// widgets never see them.
    fn record_keys(&mut self, ctx: &egui::Context) {
        if !self.recorder.is_recording() {
            return;
        }
        let draft = &mut self.draft;
        let recorder = &mut self.recorder;
        ctx.input_mut(|input| {
            input.events.retain(|event| match recorder.on_event(event) {
                Step::Pass => true,
                Step::Consumed => false,
                Step::Recorded(hotkey) => {
                    draft.hotkey = hotkey;
                    false
                }
            });
        });
    }

    fn save(&mut self, ctx: &egui::Context) {
        let decision = decide(&self.draft, &self.loaded);
        let mut startup_changed = false;
        if decision != SaveDecision::Invalid
            && let Some(toggle) = &mut self.autostart
        {
            match toggle.apply() {
                Ok(changed) => startup_changed = changed,
                Err(message) => {
                    tracing::error!(error = %message, "failed to change whether blink starts at sign-in");
                    self.status = Some((
                        self.draft.clone(),
                        format!("Could not change startup: {message}"),
                    ));
                    return;
                }
            }
        }
        match decision {
            SaveDecision::Invalid => {}
            SaveDecision::Unchanged => {
                tracing::info!("settings unchanged; not rewriting the config");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            SaveDecision::Write(config) => match config.save_atomic(&self.config_path) {
                Ok(()) => {
                    tracing::info!(path = %self.config_path.display(), "saved settings");
                    self.outcome.set(Outcome::Saved);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(err) => {
                    let message = ErrorChain(&err).to_string();
                    tracing::error!(error = %message, "failed to save settings");
                    let what = if startup_changed {
                        "Could not save (the startup setting was changed)"
                    } else {
                        "Could not save"
                    };
                    self.status = Some((self.draft.clone(), format!("{what}: {message}")));
                }
            },
        }
    }

    /// Uses a folder from the picker. The output folder is edited as text, so
    /// a path that is not valid Unicode is refused rather than mangled.
    fn pick(&mut self, folder: PathBuf) {
        match folder.into_os_string().into_string() {
            Ok(folder) => self.draft.output_dir = folder,
            Err(folder) => {
                tracing::warn!(folder = ?folder, "picked folder is not valid Unicode");
                self.status = Some((
                    self.draft.clone(),
                    "That folder's name cannot be used. Choose another folder.".to_owned(),
                ));
            }
        }
    }

    /// Shows the native folder picker, which blocks until it closes.
    #[cfg(any(windows, target_os = "macos"))]
    fn browse(&mut self, frame: &eframe::Frame) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Choose the clip folder")
            .set_parent(frame);
        let current = PathBuf::from(self.draft.output_dir.trim());
        if current.is_dir() {
            dialog = dialog.set_directory(current);
        }
        if let Some(folder) = dialog.pick_folder() {
            self.pick(folder);
        }
    }

    /// No native picker here; the Browse button is hidden.
    #[cfg(not(any(windows, target_os = "macos")))]
    const fn browse(&mut self, _frame: &eframe::Frame) {}
}

impl eframe::App for SettingsApp<'_> {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.show(ui) == Some(Request::Browse) {
            self.browse(frame);
        }
    }
}

/// Resizes the window to `height` points when the form grows or shrinks,
/// such as when an error row appears.
fn fit_height(ctx: &egui::Context, height: f32) {
    let height = height.ceil();
    if (ctx.viewport_rect().height() - height).abs() >= 1.0 {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
            WINDOW_WIDTH,
            height,
        )));
    }
}

/// A full-width heading above a grid that shares its label column width with
/// the other sections.
fn section<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.heading(title);
    egui::Grid::new(title)
        .num_columns(2)
        .min_col_width(LABEL_COLUMN_WIDTH)
        .spacing([12.0, 6.0])
        .show(ui, add)
        .inner
}

/// One labelled grid row, with the field's error on a row of its own below.
fn row(ui: &mut egui::Ui, label: &str, error: Option<&str>, add: impl FnOnce(&mut egui::Ui)) {
    ui.weak(label);
    ui.horizontal(add);
    ui.end_row();
    if let Some(error) = error {
        ui.label("");
        ui.colored_label(ui.visuals().error_fg_color, error);
        ui.end_row();
    }
}

/// A number field limited to `range` when edited, but showing an out-of-range
/// value from the file as is, so its error is visible.
fn number<'v>(
    value: &'v mut u32,
    range: &std::ops::RangeInclusive<u32>,
    speed: f64,
) -> egui::DragValue<'v> {
    egui::DragValue::new(value)
        .range(range.clone())
        .clamp_existing_to_range(false)
        .speed(speed)
}

/// A weak helper note placed under the previous row's control column,
/// wrapped to the menu width so long notes never widen the fixed-width form.
fn note_row(ui: &mut egui::Ui, note: &str) {
    ui.label("");
    ui.scope(|ui| {
        ui.set_max_width(DEVICE_MENU_WIDTH);
        ui.weak(note);
    });
    ui.end_row();
}

/// A volume slider over [`AUDIO_VOLUME_RANGE`] that keeps out-of-range values
/// from the file intact so their validation error stays visible.
fn volume_slider(ui: &mut egui::Ui, value: &mut u32) {
    ui.scope(|ui| {
        ui.visuals_mut().selection.bg_fill = theme::ACCENT;
        ui.add(
            egui::Slider::new(value, AUDIO_VOLUME_RANGE)
                .clamping(egui::SliderClamping::Edits)
                .suffix("%"),
        );
    });
}

/// A drop-down menu of audio endpoints, always offering System default first
/// and preserving a saved ID that is missing from `devices` until the user
/// picks another.
fn device_menu(
    ui: &mut egui::Ui,
    id: &str,
    selection: &mut Option<String>,
    devices: &[AudioDevice],
    devices_known: bool,
) {
    let selected_text = audio::selected_label(selection.as_deref(), devices, devices_known);
    let default_text = audio::default_label(devices);
    let missing_label =
        audio::missing_selection_label(selection.as_deref(), devices, devices_known);
    egui::ComboBox::from_id_salt(id)
        .width(DEVICE_MENU_WIDTH)
        .truncate()
        .selected_text(selected_text)
        .show_ui(ui, |ui| {
            ui.selectable_value(selection, None, &default_text);
            if let Some(label) = missing_label
                && let Some(current_id) = selection.clone()
            {
                ui.selectable_value(selection, Some(current_id), label);
            }
            for device in devices {
                let label = audio::display_name(device, devices);
                ui.selectable_value(selection, Some(device.id.clone()), label);
            }
        });
}

/// A drop-down menu over `options`. A current value missing from `options`
/// is still shown as the selection.
fn menu(ui: &mut egui::Ui, id: &str, value: &mut u32, options: &[u32], unit: &str) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(format!("{value} {unit}"))
        .show_ui(ui, |ui| {
            for &option in options {
                ui.selectable_value(value, option, format!("{option} {unit}"));
            }
        });
}

#[cfg(test)]
mod tests {
    use std::fs;

    use blink_sys::Autostart;

    use super::*;
    use crate::autostart::tests::Fake;
    use crate::draft::tests::sample;

    /// A context styled like the settings window.
    fn themed() -> egui::Context {
        let ctx = egui::Context::default();
        crate::configure(&ctx);
        ctx
    }

    /// The settings file in the scratch directory `dir`.
    fn config(dir: &tempfile::TempDir) -> PathBuf {
        dir.path().join("config.toml")
    }

    /// Runs one headless egui frame with `events`, without a window or GPU.
    fn frame(
        ctx: &egui::Context,
        app: &mut SettingsApp<'_>,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            events,
            ..egui::RawInput::default()
        };
        discard_textures(ctx.run_ui(input, |ui| {
            app.show(ui);
        }))
    }

    /// Presses Save during one headless frame.
    fn save(app: &mut SettingsApp<'_>) -> egui::FullOutput {
        let ctx = themed();
        discard_textures(ctx.run_ui(egui::RawInput::default(), |ui| app.save(ui.ctx())))
    }

    /// There is no renderer to upload the font atlas to.
    fn discard_textures(mut output: egui::FullOutput) -> egui::FullOutput {
        output.textures_delta.clear();
        output
    }

    fn closed(output: &egui::FullOutput) -> bool {
        output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .is_some_and(|viewport| viewport.commands.contains(&egui::ViewportCommand::Close))
    }

    fn press(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn recording_through_egui_input_sets_the_hotkey() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let mut app = SettingsApp::new(config(&dir), sample(), &outcome);
        let ctx = themed();
        frame(&ctx, &mut app, Vec::new());

        app.recorder.start();
        let ctrl = egui::Modifiers::CTRL;
        frame(
            &ctx,
            &mut app,
            vec![
                press(egui::Key::ControlLeft, ctrl),
                egui::Event::Text("x".to_owned()),
                press(egui::Key::Minus, ctrl),
            ],
        );
        assert!(app.recorder.is_recording());
        assert_eq!(
            app.recorder.problem(),
            Some(crate::keys::Problem::Unsupported)
        );

        frame(&ctx, &mut app, vec![press(egui::Key::F7, ctrl)]);
        assert!(!app.recorder.is_recording());
        assert_eq!(app.draft.hotkey, "Ctrl+F7".parse().unwrap());
    }

    #[test]
    fn escape_while_recording_keeps_the_old_hotkey() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let mut app = SettingsApp::new(config(&dir), sample(), &outcome);
        let ctx = themed();
        app.recorder.start();
        frame(
            &ctx,
            &mut app,
            vec![press(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        assert!(!app.recorder.is_recording());
        assert_eq!(app.draft.hotkey, sample().hotkey);
    }

    #[test]
    fn save_writes_edits_and_reports_saved() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let mut app = SettingsApp::new(config(&dir), sample(), &outcome);
        app.draft.fps = 60;
        app.draft.stretch_enabled = false;
        app.draft.save_sound = true;
        let output = save(&mut app);
        assert!(closed(&output));

        assert_eq!(outcome.get(), Outcome::Saved);
        assert_eq!(
            Config::load(&config(&dir)).unwrap(),
            Config {
                fps: 60,
                stretch_to: None,
                save_sound: true,
                ..sample()
            }
        );
    }

    #[test]
    fn unchanged_save_closes_without_writing() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let mut app = SettingsApp::new(config(&dir), sample(), &outcome);
        let output = save(&mut app);
        assert!(closed(&output));
        assert_eq!(outcome.get(), Outcome::Cancelled);
        assert!(!config(&dir).exists());
    }

    #[test]
    fn invalid_settings_are_not_saved() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let loaded = Config {
            clip_seconds: 1,
            ..sample()
        };
        let mut app = SettingsApp::new(config(&dir), loaded, &outcome);
        assert_eq!(app.draft.clip_seconds, 1);
        let output = save(&mut app);
        assert!(!closed(&output));
        assert_eq!(outcome.get(), Outcome::Cancelled);
        assert!(!config(&dir).exists());
    }

    #[test]
    fn menus_offer_only_valid_values() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let loaded = Config {
            fps: 1_000,
            ..sample()
        };
        let app = SettingsApp::new(config(&dir), loaded, &outcome);
        assert_eq!(app.fps_options, [30, 60, 120, 144, 240]);
        assert_eq!(app.draft.fps, 1_000);
    }

    #[test]
    fn picked_folder_replaces_the_output_dir() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let mut app = SettingsApp::new(config(&dir), sample(), &outcome);
        app.pick(dir.path().to_owned());
        assert_eq!(app.draft.output_dir, dir.path().display().to_string());
        assert!(app.status.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn non_unicode_folder_is_refused_not_mangled() {
        use std::os::unix::ffi::OsStringExt;

        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let mut app = SettingsApp::new(config(&dir), sample(), &outcome);
        let before = app.draft.output_dir.clone();
        app.pick(PathBuf::from(std::ffi::OsString::from_vec(vec![
            b'/', 0xff,
        ])));
        assert_eq!(app.draft.output_dir, before);
        let (draft, message) = app.status.as_ref().unwrap();
        assert_eq!(*draft, app.draft);
        assert!(message.contains("cannot be used"), "{message}");
    }

    #[test]
    fn save_failure_keeps_the_window_open_until_the_draft_changes() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(config(&dir)).unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let mut app = SettingsApp::new(config(&dir), sample(), &outcome);
        app.draft.fps = 30;
        let output = save(&mut app);
        assert!(!closed(&output));
        assert_eq!(outcome.get(), Outcome::Cancelled);
        let (draft, message) = app.status.as_ref().unwrap();
        assert_eq!(*draft, app.draft);
        assert!(
            message.starts_with("Could not save: failed to write config"),
            "{message}"
        );
    }

    #[test]
    fn save_applies_the_autostart_checkbox_without_rewriting_the_config() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let fake = Fake::new(Autostart::On);
        let mut app = SettingsApp::new(config(&dir), sample(), &outcome).with_autostart(&fake);
        app.autostart.as_mut().unwrap().checked = false;
        let output = save(&mut app);
        assert!(closed(&output));
        assert_eq!(*fake.writes.borrow(), [false]);
        assert_eq!(outcome.get(), Outcome::Cancelled);
        assert!(!config(&dir).exists());
    }

    #[test]
    fn failed_autostart_write_keeps_the_window_open_and_the_config_unwritten() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let fake = Fake {
            fail_writes: true,
            ..Fake::new(Autostart::Off)
        };
        let mut app = SettingsApp::new(config(&dir), sample(), &outcome).with_autostart(&fake);
        app.autostart.as_mut().unwrap().checked = true;
        app.draft.fps = 60;
        let output = save(&mut app);
        assert!(!closed(&output));
        assert!(!config(&dir).exists());
        let (_, message) = app.status.as_ref().unwrap();
        assert_eq!(message, "Could not change startup: access denied");
    }

    #[test]
    fn failed_config_save_says_the_startup_setting_already_changed() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(config(&dir)).unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let fake = Fake::new(Autostart::Off);
        let mut app = SettingsApp::new(config(&dir), sample(), &outcome).with_autostart(&fake);
        app.autostart.as_mut().unwrap().checked = true;
        app.draft.fps = 30;
        let output = save(&mut app);
        assert!(!closed(&output));
        assert_eq!(*fake.writes.borrow(), [true]);
        let (_, message) = app.status.as_ref().unwrap();
        assert!(
            message.starts_with("Could not save (the startup setting was changed): "),
            "{message}"
        );
    }

    #[test]
    fn invalid_settings_leave_autostart_alone() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let fake = Fake::new(Autostart::Off);
        let loaded = Config {
            clip_seconds: 1,
            ..sample()
        };
        let mut app = SettingsApp::new(config(&dir), loaded, &outcome).with_autostart(&fake);
        app.autostart.as_mut().unwrap().checked = true;
        save(&mut app);
        assert!(fake.writes.borrow().is_empty());
    }

    #[test]
    fn autostart_row_draws_its_note_without_repainting() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let fake = Fake::new(Autostart::DisabledByWindows);
        let mut app = SettingsApp::new(config(&dir), sample(), &outcome).with_autostart(&fake);
        let ctx = themed();
        let (size, output) = settle(&ctx, &mut app);
        assert!((250.0..600.0).contains(&size.y), "{size:?}");
        let viewport = output.viewport_output.get(&egui::ViewportId::ROOT).unwrap();
        assert_eq!(viewport.repaint_delay, std::time::Duration::MAX);
    }

    #[test]
    fn audio_controls_settle_and_preserve_unavailable_devices_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let devices = AudioDevices {
            outputs: vec![
                AudioDevice {
                    id: "speakers".to_owned(),
                    name: "Speakers (USB)".to_owned(),
                    is_default: true,
                    is_bluetooth_hands_free: false,
                },
                AudioDevice {
                    id: "bt-out-hfp".to_owned(),
                    name: "Headset Hands-Free AG Audio".to_owned(),
                    is_default: false,
                    is_bluetooth_hands_free: true,
                },
            ],
            inputs: vec![AudioDevice {
                id: "bt-hfp".to_owned(),
                name: "Headset Hands-Free".to_owned(),
                is_default: false,
                is_bluetooth_hands_free: true,
            }],
            error: None,
        };
        let loaded = Config {
            audio_enabled: true,
            audio_device: Some("unplugged-headset".to_owned()),
            audio_volume: 75,
            mic_enabled: true,
            mic_device: Some("bt-hfp".to_owned()),
            mic_volume: 150,
            ..sample()
        };
        let mut app =
            SettingsApp::new(config(&dir), loaded.clone(), &outcome).with_audio_devices(devices);
        let ctx = themed();
        let (with_bt_note, output) = settle(&ctx, &mut app);
        let viewport = output.viewport_output.get(&egui::ViewportId::ROOT).unwrap();
        assert_eq!(viewport.repaint_delay, std::time::Duration::MAX);

        // Changing another field preserves the unavailable output device ID.
        app.draft.audio_volume = 90;
        let saved_output = save(&mut app);
        assert!(closed(&saved_output));
        assert_eq!(outcome.get(), Outcome::Saved);
        assert_eq!(
            Config::load(&config(&dir)).unwrap(),
            Config {
                audio_volume: 90,
                ..loaded
            }
        );

        // Switching mic back to System default hides the Bluetooth note.
        app.draft.mic_device = None;
        let (without_bt_note, _) = settle(&ctx, &mut app);
        assert!(
            without_bt_note.y < with_bt_note.y,
            "{without_bt_note:?} vs {with_bt_note:?}"
        );

        // Selecting a Bluetooth hands-free output shows an output note too.
        app.draft.audio_device = Some("bt-out-hfp".to_owned());
        let (with_bt_out_note, _) = settle(&ctx, &mut app);
        assert!(
            with_bt_out_note.y > without_bt_note.y,
            "{with_bt_out_note:?} vs {without_bt_note:?}"
        );
    }

    /// Runs headless frames like a window would: each requested inner size
    /// becomes the next frame's screen size. Returns the settled size and
    /// the last frame's output.
    fn settle(ctx: &egui::Context, app: &mut SettingsApp<'_>) -> (egui::Vec2, egui::FullOutput) {
        let mut size = egui::Vec2::from(INITIAL_SIZE);
        let mut output = None;
        for _ in 0..8 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..egui::RawInput::default()
            };
            let frame = discard_textures(ctx.run_ui(input, |ui| {
                app.show(ui);
            }));
            let resize = frame
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .and_then(|viewport| {
                    viewport.commands.iter().find_map(|command| match command {
                        egui::ViewportCommand::InnerSize(size) => Some(*size),
                        _ => None,
                    })
                });
            if let Some(resize) = resize {
                size = resize;
            }
            output = Some(frame);
        }
        (size, output.unwrap())
    }

    #[test]
    fn frames_settle_without_requesting_repaints() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let mut app = SettingsApp::new(config(&dir), sample(), &outcome);
        let ctx = themed();
        let (_, output) = settle(&ctx, &mut app);
        assert!(output.shapes.len() > 10, "{}", output.shapes.len());
        assert!(!closed(&output));
        let viewport = output.viewport_output.get(&egui::ViewportId::ROOT).unwrap();
        assert_eq!(viewport.repaint_delay, std::time::Duration::MAX);
        assert!(viewport.commands.is_empty(), "{:?}", viewport.commands);
    }

    #[test]
    fn settings_draw_in_section_order_with_aligned_controls() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let fake = Fake::new(Autostart::On);
        let mut app = SettingsApp::new(config(&dir), sample(), &outcome).with_autostart(&fake);
        let (_, output) = settle(&themed(), &mut app);
        let position = |label: &str| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing label: {label}"))
        };
        let rows = [
            "Clips",
            "Output folder",
            "Clip length",
            "Hotkey",
            "Video",
            "Frame rate",
            "Video bitrate",
            "Stretch to",
            "Audio",
            "System audio",
            "Output device",
            "Output volume",
            "Microphone",
            "Input device",
            "Input volume",
            "General",
            "Save sound",
            "Startup",
        ];
        for &[above, below] in rows.array_windows() {
            assert!(position(above).y < position(below).y, "{above} vs {below}");
        }

        let control_x = position("On").x;
        for label in ["Record system audio", "Play a sound when a clip is saved"] {
            assert!((position(label).x - control_x).abs() < 1.0, "{label}");
        }
    }

    #[test]
    fn window_height_follows_the_form() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = Cell::new(Outcome::Cancelled);
        let mut app = SettingsApp::new(config(&dir), sample(), &outcome);
        let ctx = themed();
        let (valid, _) = settle(&ctx, &mut app);
        assert!((valid.x - WINDOW_WIDTH).abs() < f32::EPSILON);
        assert!((250.0..550.0).contains(&valid.y), "{valid:?}");

        app.draft.clip_seconds = 1;
        let (invalid, _) = settle(&ctx, &mut app);
        assert!(invalid.y > valid.y, "{invalid:?} vs {valid:?}");
    }
}
