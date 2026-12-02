//! Keep the player palette aligned with the user's native appearance choice.

use crate::PlayerWindow;
use riina_core::ThemeMaterial;
use slint::{
    ComponentHandle, Global,
    winit_030::{WinitWindowAccessor, winit::window::Theme},
};
use std::{cell::Cell, rc::Rc, time::Duration};

/// Install the platform font in this component's own Slint global state.
pub(crate) fn install_system_typography<T: ComponentHandle>(component: &T)
where
    for<'a> crate::NativeTypography<'a>: Global<'a, T>,
{
    let family = crate::platform::system_font_family_name();
    component
        .global::<crate::NativeTypography>()
        .set_system_font_family(family.into());
}

pub(crate) fn window_is_dark(window: &slint::Window, mode: ThemeMaterial) -> bool {
    let system_is_dark = mode != ThemeMaterial::System
        || window
            .with_winit_window(|native| native.theme())
            .flatten()
            .is_none_or(|theme| theme == Theme::Dark);
    mode.dark_for(system_is_dark)
}

/// Apply explicit themes on choice changes, and refresh native appearance and
/// motion preferences while following system changes.
pub(crate) fn connect(app: &PlayerWindow) -> Rc<slint::Timer> {
    let last_mode = Rc::new(Cell::new(None::<ThemeMaterial>));
    let observed_mode = last_mode.clone();
    let weak = app.as_weak();
    let timer = Rc::new(slint::Timer::default());
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(500),
        move || {
            let Some(app) = weak.upgrade() else { return };
            #[cfg(target_os = "linux")]
            crate::platform::refresh_desktop_materials(&app);
            let reduce_motion = crate::platform::system_reduce_motion_enabled();
            if app
                .global::<riina_ui::PlayerAppearance>()
                .get_system_reduce_motion()
                != reduce_motion
            {
                app.global::<riina_ui::PlayerAppearance>()
                    .set_system_reduce_motion(reduce_motion);
            }
            let Some(mode) = ThemeMaterial::from_index(
                app.global::<riina_ui::PlayerAppearance>()
                    .get_appearance_mode(),
            ) else {
                return;
            };
            let apply_mode = observed_mode.get() != Some(mode);
            if apply_mode {
                observed_mode.set(Some(mode));
            }
            let previous_dark = app.global::<riina_ui::PlayerAppearance>().get_dark_theme();
            app.window().with_winit_window(|window| {
                if apply_mode || mode == ThemeMaterial::System {
                    let override_theme = match mode {
                        ThemeMaterial::Dark => Some(Theme::Dark),
                        ThemeMaterial::Light => Some(Theme::Light),
                        ThemeMaterial::System => None,
                    };
                    window.set_theme(override_theme);
                }
                let system_is_dark = window
                    .theme()
                    .map(|theme| theme == Theme::Dark)
                    .unwrap_or(previous_dark);
                let effective_dark = mode.dark_for(system_is_dark);
                if previous_dark != effective_dark {
                    app.global::<riina_ui::PlayerAppearance>()
                        .set_dark_theme(effective_dark);
                }
            });
        },
    );
    timer
}
