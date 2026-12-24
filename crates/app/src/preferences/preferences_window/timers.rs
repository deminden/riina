//! Refresh desktop preferences and audio devices while Settings is visible.
use crate::repeating_timer::RepeatingTimer;
use crate::{PlaybackStore, PreferencesWindow, auxiliary_windows::visible_refresh};
use riina_core::audio_preferences::OutputDevice;
use slint::ComponentHandle;
use std::{rc::Rc, sync::Arc, time::Duration};

#[derive(Default)]
pub(super) struct VisibleSettings {
    motion: Rc<RepeatingTimer>,
    audio_devices: Rc<RepeatingTimer>,
}

impl VisibleSettings {
    pub(super) fn install_close(
        &self,
        window: &PreferencesWindow,
        closed: impl Fn(&PreferencesWindow) + 'static,
    ) {
        let weak = window.as_weak();
        let motion = Rc::downgrade(&self.motion);
        let audio_devices = Rc::downgrade(&self.audio_devices);
        window.window().on_close_requested(move || {
            if let Some(window) = weak.upgrade()
                && !window.general_settings().get_folder_dialog_open()
            {
                if let Some(motion) = motion.upgrade() {
                    motion.stop();
                }
                if let Some(audio_devices) = audio_devices.upgrade() {
                    audio_devices.stop();
                }
                window.invoke_finish_field_edit();
                window.invoke_close_plugin_settings();
                window.invoke_close_profile_font_picker();
                window.invoke_plugin_cancel_import();
                window.invoke_dismiss_settings_overlays();
                window.invoke_dismiss_native_subtitle_color();
                // Continue releasing session resources if the window is closing.
                let _ = window.hide();
                closed(&window);
            }
            slint::CloseRequestResponse::KeepWindowShown
        });
    }

    pub(super) fn start(
        &self,
        window: &PreferencesWindow,
        latest_playback: PlaybackStore,
        previous: Arc<Vec<OutputDevice>>,
    ) {
        #[cfg(target_os = "linux")]
        let mut native_theme = None;
        visible_refresh::run(
            window,
            &self.motion,
            Duration::from_millis(500),
            move |window| {
                #[cfg(target_os = "linux")]
                crate::appearance_preferences::refresh_settings_desktop_theme(
                    window,
                    &mut native_theme,
                );
                let reduce_motion = crate::platform::system_reduce_motion_enabled();
                if window.get_system_reduce_motion() != reduce_motion {
                    window.set_system_reduce_motion(reduce_motion);
                }
            },
        );
        crate::audio_preferences::observe_devices(
            window,
            &self.audio_devices,
            previous,
            move || {
                latest_playback
                    .lock()
                    .map(|playback| playback.audio_devices.clone())
                    .unwrap_or_default()
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::VisibleSettings;
    use crate::PreferencesWindow;
    use slint::{ComponentHandle, platform::WindowEvent};

    #[test]
    fn settings_refresh_stops_when_close_dismisses_the_window()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let window = PreferencesWindow::new()?;
        let timers = VisibleSettings::default();
        timers.install_close(&window, |_| {});
        assert!(!timers.motion.running());
        assert!(!timers.audio_devices.running());

        window.show()?;
        timers.start(&window, Default::default(), Default::default());
        assert!(timers.motion.running());
        assert!(timers.audio_devices.running());

        window.general_settings().set_folder_dialog_open(true);
        window.window().dispatch_event(WindowEvent::CloseRequested);
        assert!(window.window().is_visible());
        assert!(timers.motion.running());
        assert!(timers.audio_devices.running());

        window.general_settings().set_folder_dialog_open(false);
        window.window().dispatch_event(WindowEvent::CloseRequested);
        assert!(!window.window().is_visible());
        assert!(!timers.motion.running());
        assert!(!timers.audio_devices.running());
        Ok(())
    }
}
