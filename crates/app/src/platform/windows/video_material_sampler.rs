//! Video samples feed only the SDR control materials.
use crate::{
    PlayerWindow,
    background::CoalescedUiCallback,
    platform::{
        self,
        video_materials::{native_blur, set_video_material_sample},
    },
    repeating_timer::RepeatingTimer,
};
use riina_core::{Phase, Playback, sync::lock};
use slint::ComponentHandle;
use std::{
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) fn install_windows_material_policy_monitor(app: &PlayerWindow) -> Rc<RepeatingTimer> {
    let timer = Rc::new(RepeatingTimer::default());
    let weak = app.as_weak();
    timer.start(
        slint::TimerMode::Repeated,
        super::materials::MATERIAL_POLICY_INTERVAL,
        move || {
            let Some(app) = weak.upgrade() else { return };
            let enabled = crate::platform::native_materials_enabled();
            if let Some(accent) = crate::platform::windows_accent_color()
                && app.appearance().get_windows_accent_color() != accent
            {
                app.appearance().set_windows_accent_color(accent);
            }
            if let Some(foreground) = crate::platform::windows_accent_foreground()
                && app.appearance().get_windows_accent_foreground() != foreground
            {
                app.appearance().set_windows_accent_foreground(foreground);
            }
            if app.appearance().get_system_materials_enabled() != enabled {
                app.appearance().set_system_materials_enabled(enabled);
                if !enabled {
                    set_video_material_sample(&app, slint::Image::default(), false);
                }
            }
        },
    );
    timer
}

/// Shows the video window's blurred picture behind visible controls. Without a
/// capture the controls keep their plain translucent background.
#[derive(Clone)]
pub(crate) struct MaterialSampler {
    capture: Option<platform::NativeVideoMaterialCapture>,
    active: Arc<AtomicBool>,
}

impl MaterialSampler {
    pub(crate) fn install(
        app: &PlayerWindow,
        latest: crate::PlaybackStore,
        capture: Option<platform::NativeVideoMaterialCapture>,
    ) -> Self {
        let active = Arc::new(AtomicBool::new(false));
        if let Some(capture) = &capture {
            let weak = app.as_weak();
            let active = active.clone();
            let newest = Arc::new(Mutex::new(None));
            let delivery = CoalescedUiCallback::default();
            capture.connect(move |pixels| {
                *lock(&newest) = Some(pixels);
                delivery.post(|| {
                    let (weak, active, newest) = (weak.clone(), active.clone(), newest.clone());
                    move || {
                        let pixels = lock(&newest).take();
                        if let (Some(app), Some(pixels)) = (weak.upgrade(), pixels)
                            // The controls can hide while this callback is queued.
                            && active.load(Ordering::Acquire)
                        {
                            let image = native_blur::slint_image_from_sampled_pixels(pixels);
                            set_video_material_sample(&app, image, true);
                        }
                    }
                });
            });
        }
        let sampler = Self { capture, active };
        let weak = app.as_weak();
        let visible = sampler.clone();
        app.on_native_video_material_visibility_changed(move |_| {
            if let Some(app) = weak.upgrade() {
                let state = lock(&latest).clone();
                visible.observe(&app, &state);
            }
        });
        sampler
    }

    pub(crate) fn observe(&self, app: &PlayerWindow, state: &Playback) {
        let active = app.get_native_video_material_visible() && playback_active(state);
        if self.active.swap(active, Ordering::AcqRel) == active {
            return;
        }
        if let Some(capture) = &self.capture {
            capture.set_enabled(active);
        }
        if !active {
            set_video_material_sample(app, slint::Image::default(), false);
        }
    }
}

fn playback_active(state: &Playback) -> bool {
    state.video.is_some() && matches!(state.phase, Phase::Playing | Phase::Paused | Phase::Seeking)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_wanted_only_for_visible_sdr_video() -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        let sampler = MaterialSampler::install(&app, crate::PlaybackStore::default(), None);
        let active = || sampler.active.load(Ordering::Acquire);
        app.set_native_video(true);
        app.set_loaded(true);
        let mut state = Playback {
            phase: Phase::Playing,
            video: Some(serde_json::from_value(serde_json::json!({ "w": 320, "h": 180 })).unwrap()),
            ..Playback::default()
        };
        sampler.observe(&app, &state);
        assert!(active());

        set_video_material_sample(&app, slint::Image::default(), true);
        app.playback_video().set_hdr_source_detected(true);
        sampler.observe(&app, &state);
        assert!(!active());
        assert!(!app.rendered_video().get_video_material_sample_ready());

        app.playback_video().set_hdr_source_detected(false);
        state.phase = Phase::Loading;
        sampler.observe(&app, &state);
        assert!(!active());
        Ok(())
    }
}
