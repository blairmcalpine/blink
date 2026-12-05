//! What a config reload has to do to the running engine.

use blink_config::Config;

use crate::mapping::RingSize;

/// The work needed to move the engine from one config to another.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent piece of reload work"
)]
pub(crate) struct ReloadPlan {
    /// Unregister the old hotkey and register the new one.
    pub(crate) rebind_hotkey: bool,
    /// Stop capture, encode, and audio, then start them with the new config.
    /// The ring is recreated as part of the restart.
    pub(crate) restart_pipeline: bool,
    /// Replace the ring with one sized for the new config while capture keeps
    /// running. Only set when the pipeline is not restarted anyway.
    pub(crate) replace_ring: bool,
    /// Later saves go to a new folder. Saves read the folder from the config,
    /// so this needs no work beyond storing the new config.
    pub(crate) output_dir_changed: bool,
    /// The save sound was turned on or off. The tray thread reads it from
    /// the config when a save finishes; turning it on also warms up
    /// playback.
    pub(crate) save_sound_changed: bool,
}

impl ReloadPlan {
    /// Compares every field, so a new [`Config`] field fails to compile here
    /// until its reload behavior is decided.
    pub(crate) fn between(old: &Config, new: &Config) -> Self {
        let Config {
            output_dir,
            clip_seconds: _,
            hotkey,
            fps,
            video_bitrate_kbps,
            audio_enabled,
            audio_bitrate_kbps,
            audio_device,
            audio_volume,
            mic_enabled,
            mic_device,
            mic_volume,
            stretch_to,
            save_sound,
        } = new;
        let old_mic_capturing = old.audio_enabled && old.mic_enabled && old.mic_volume > 0;
        let new_mic_capturing = *audio_enabled && *mic_enabled && *mic_volume > 0;
        let mic_changed = old_mic_capturing != new_mic_capturing
            || (new_mic_capturing
                && (*mic_device != old.mic_device || *mic_volume != old.mic_volume));
        let active_audio_changed = (*audio_enabled
            && (*audio_device != old.audio_device || *audio_volume != old.audio_volume))
            || mic_changed;
        let restart_pipeline = *fps != old.fps
            || *video_bitrate_kbps != old.video_bitrate_kbps
            || *audio_enabled != old.audio_enabled
            || *audio_bitrate_kbps != old.audio_bitrate_kbps
            || active_audio_changed
            || *stretch_to != old.stretch_to;
        Self {
            rebind_hotkey: *hotkey != old.hotkey,
            restart_pipeline,
            replace_ring: !restart_pipeline
                && RingSize::for_config(new) != RingSize::for_config(old),
            output_dir_changed: *output_dir != old.output_dir,
            save_sound_changed: *save_sound != old.save_sound,
        }
    }

    /// Whether the new config changes nothing.
    pub(crate) fn is_noop(self) -> bool {
        self == Self::default()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn plan(change: impl FnOnce(&mut Config)) -> ReloadPlan {
        let old = Config::default();
        let mut new = old.clone();
        change(&mut new);
        ReloadPlan::between(&old, &new)
    }

    const RESTART: ReloadPlan = ReloadPlan {
        rebind_hotkey: false,
        restart_pipeline: true,
        replace_ring: false,
        output_dir_changed: false,
        save_sound_changed: false,
    };

    #[test]
    fn identical_configs_need_nothing() {
        assert!(plan(|_| {}).is_noop());
    }

    #[test]
    fn capture_and_encode_settings_restart_the_pipeline() {
        assert_eq!(plan(|c| c.fps = 144), RESTART);
        assert_eq!(plan(|c| c.video_bitrate_kbps = 50_000), RESTART);
        assert_eq!(plan(|c| c.audio_enabled = !c.audio_enabled), RESTART);
        assert_eq!(plan(|c| c.audio_bitrate_kbps = 192), RESTART);
        assert_eq!(plan(|c| c.audio_device = Some("out-1".to_owned())), RESTART);
        assert_eq!(plan(|c| c.audio_volume = 75), RESTART);
        assert_eq!(plan(|c| c.mic_enabled = false), RESTART);
        assert_eq!(plan(|c| c.mic_device = Some("mic-1".to_owned())), RESTART);
        assert_eq!(plan(|c| c.mic_volume = 150), RESTART);
        assert_eq!(
            plan(|c| c.stretch_to = Some("1920x1080".parse().unwrap())),
            RESTART
        );
    }

    #[test]
    fn disabled_audio_and_mic_settings_are_inert() {
        let audio_off = Config {
            audio_enabled: false,
            ..Config::default()
        };
        let audio_off_edited = Config {
            audio_device: Some("out-1".to_owned()),
            audio_volume: 50,
            mic_enabled: false,
            mic_device: Some("mic-1".to_owned()),
            mic_volume: 150,
            ..audio_off.clone()
        };
        assert!(ReloadPlan::between(&audio_off, &audio_off_edited).is_noop());

        let mic_off = Config {
            audio_enabled: true,
            mic_enabled: false,
            ..Config::default()
        };
        let mic_off_edited = Config {
            mic_device: Some("mic-1".to_owned()),
            mic_volume: 150,
            ..mic_off.clone()
        };
        assert!(ReloadPlan::between(&mic_off, &mic_off_edited).is_noop());

        // A microphone muted to 0% is not opened, so changing mic_device while
        // muted is inert, while unmuting restarts the pipeline.
        let mic_muted = Config {
            audio_enabled: true,
            mic_enabled: true,
            mic_volume: 0,
            ..Config::default()
        };
        let mic_muted_device = Config {
            mic_device: Some("mic-1".to_owned()),
            ..mic_muted.clone()
        };
        assert!(ReloadPlan::between(&mic_muted, &mic_muted_device).is_noop());
        let mic_unmuted = Config {
            mic_volume: 50,
            ..mic_muted
        };
        assert_eq!(
            ReloadPlan::between(&mic_muted_device, &mic_unmuted),
            RESTART
        );

        // Toggling audio_enabled restarts even when devices/volumes also change.
        let reenabled = Config {
            audio_enabled: true,
            audio_device: Some("out-2".to_owned()),
            audio_volume: 80,
            ..audio_off
        };
        assert_eq!(ReloadPlan::between(&audio_off_edited, &reenabled), RESTART);
    }

    #[test]
    fn clip_length_replaces_the_ring_live() {
        assert_eq!(
            plan(|c| c.clip_seconds = 90),
            ReloadPlan {
                replace_ring: true,
                ..ReloadPlan::default()
            }
        );
    }

    #[test]
    fn a_restart_subsumes_the_ring_replacement() {
        let both = plan(|c| {
            c.clip_seconds = 90;
            c.fps = 30;
        });
        assert_eq!(both, RESTART);
    }

    #[test]
    fn hotkey_and_output_dir_apply_live() {
        assert_eq!(
            plan(|c| c.hotkey = "Ctrl+Shift+F9".parse().unwrap()),
            ReloadPlan {
                rebind_hotkey: true,
                ..ReloadPlan::default()
            }
        );
        assert_eq!(
            plan(|c| c.output_dir = PathBuf::from("/elsewhere")),
            ReloadPlan {
                output_dir_changed: true,
                ..ReloadPlan::default()
            }
        );
    }

    #[test]
    fn save_sound_toggle_applies_live() {
        assert_eq!(
            plan(|c| c.save_sound = !c.save_sound),
            ReloadPlan {
                save_sound_changed: true,
                ..ReloadPlan::default()
            }
        );
    }
}
