//! Own native video-material refresh for the player's presentation lifetime.
use crate::{PlaybackStore, PlayerWindow, platform::NativePresentation};
use riina_core::{
    Playback,
    color_output::{ColorOutput, DisplayColor, Surface},
};
use riina_mpv::CommandSender;

#[cfg(any(target_os = "windows", test))]
pub(super) mod native_blur;

// At the measured 915-point player width, sigma 10 on this 320px sample scales
// to about 29 points on the displayed material.
pub(crate) const WINDOWS_NATIVE_MATERIAL_BLUR_SIGMA: f32 = 10.0;
pub(crate) const WINDOWS_NATIVE_MATERIAL_SAMPLE_WIDTH: f32 = 320.0;
pub(crate) const WINDOWS_NATIVE_MATERIAL_SAMPLE_HEIGHT: f32 = 180.0;

/// The display mode that the player last observed.
pub(crate) fn display_color(app: &PlayerWindow) -> DisplayColor {
    let video = app.playback_video();
    if video.get_hdr_display_active() {
        DisplayColor::Hdr
    } else if video.get_display_color_managed() {
        DisplayColor::Managed
    } else {
        DisplayColor::Unmanaged
    }
}

pub(crate) fn set_display_color(app: &PlayerWindow, color: DisplayColor) {
    let video = app.playback_video();
    video.set_hdr_display_active(color == DisplayColor::Hdr);
    video.set_display_color_managed(color == DisplayColor::Managed);
}

/// Combine the player's surface, its display and the saved profile preference.
pub(crate) fn color_output(app: &PlayerWindow, hdr_requested: bool) -> ColorOutput {
    ColorOutput {
        surface: if app.get_native_video() {
            Surface::Native(display_color(app))
        } else {
            Surface::Shared
        },
        load_icc_profile: app.player_preferences().get_load_icc_profile(),
        hdr: hdr_requested && app.playback_video().get_hdr_display_active(),
    }
}

pub(crate) struct Monitor {
    #[cfg(target_os = "windows")]
    sample: Option<super::windows::video_material_sampler::MaterialTimer>,
    #[cfg(target_os = "windows")]
    _policy: std::rc::Rc<crate::repeating_timer::RepeatingTimer>,
    #[cfg(target_os = "macos")]
    _policy: Option<super::macos::DisplayMaterialObserver>,
}

impl Monitor {
    #[cfg(target_os = "windows")]
    pub(crate) fn install(
        app: &PlayerWindow,
        native: Option<&NativePresentation>,
        commands: &CommandSender,
        playback: &PlaybackStore,
    ) -> Self {
        use super::windows::video_material_sampler::{
            install_native_video_material_sampler, install_windows_material_policy_monitor,
        };
        let sample = native.map(|native| {
            install_native_video_material_sampler(
                app,
                commands.clone(),
                playback.clone(),
                native.material_capture(),
            )
        });
        let policy = install_windows_material_policy_monitor(app);
        Self {
            sample,
            _policy: policy,
        }
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn install(
        app: &PlayerWindow,
        _: Option<&NativePresentation>,
        _: &CommandSender,
        _: &PlaybackStore,
    ) -> Self {
        Self {
            _policy: super::macos::DisplayMaterialObserver::install(app),
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    pub(crate) fn install(
        _: &PlayerWindow,
        _: Option<&NativePresentation>,
        _: &CommandSender,
        _: &PlaybackStore,
    ) -> Self {
        Self {}
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn observe(&self, app: &PlayerWindow, state: &Playback) {
        if let Some(sample) = &self.sample {
            sample.observe(app, state);
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub(crate) fn observe(&self, _: &PlayerWindow, _: &Playback) {}
}

pub(crate) fn set_video_material_sample(app: &PlayerWindow, image: slint::Image, ready: bool) {
    app.rendered_video().set_video_blurred_frame(image);
    app.rendered_video().set_video_material_sample_ready(ready);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) fn apply_system_policy(app: &PlayerWindow, enabled: bool) {
    let appearance = app.appearance();
    if appearance.get_system_materials_enabled() != enabled {
        appearance.set_system_materials_enabled(enabled);
        // A paused player needs a redraw to retire or recreate its blur sample.
        slint::ComponentHandle::window(app).request_redraw();
    }
}
