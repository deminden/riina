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
        || desktop_theme()
            .or_else(|| window.with_winit_window(|native| native.theme()).flatten())
            .is_none_or(|theme| theme == Theme::Dark);
    mode.dark_for(system_is_dark)
}

fn desktop_theme() -> Option<Theme> {
    #[cfg(target_os = "linux")]
    {
        crate::platform::desktop_dark_preference()
            .map(|dark| if dark { Theme::Dark } else { Theme::Light })
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Use the appearance of the Settings window independently of other windows.
pub(crate) fn apply_settings_desktop_theme(window: &crate::PreferencesWindow, theme: Theme) {
    let dark = theme == Theme::Dark;
    if window.get_dark_appearance() != dark {
        window.invoke_set_desktop_dark(dark);
    }
}

/// Apply the Linux settings portal to the Settings client and native decorations.
#[cfg(target_os = "linux")]
pub(crate) fn refresh_settings_desktop_theme(
    window: &crate::PreferencesWindow,
    native_theme: &mut Option<Theme>,
) {
    // Keep Settings readable with the original light fallback when no portal reports an appearance.
    let theme = desktop_theme().unwrap_or(Theme::Light);
    apply_settings_desktop_theme(window, theme);
    if *native_theme != Some(theme)
        && window
            .window()
            .with_winit_window(|native| native.set_theme(Some(theme)))
            .is_some()
    {
        *native_theme = Some(theme);
    }
}

/// Apply explicit themes on choice changes, and refresh native appearance and
/// motion preferences while following system changes.
pub(crate) fn connect(app: &PlayerWindow) -> Rc<slint::Timer> {
    let last_override = Cell::new(None);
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
            let system_theme = desktop_theme();
            let theme_override = match mode {
                ThemeMaterial::Dark => Some(Theme::Dark),
                ThemeMaterial::Light => Some(Theme::Light),
                ThemeMaterial::System => system_theme,
            };
            let previous_dark = app.global::<riina_ui::PlayerAppearance>().get_dark_theme();
            app.window().with_winit_window(|window| {
                if last_override.replace(Some(theme_override)) != Some(theme_override)
                    || (mode == ThemeMaterial::System && !cfg!(target_os = "linux"))
                {
                    window.set_theme(theme_override);
                }
                let system_is_dark = system_theme
                    .or_else(|| window.theme())
                    .map(|theme| theme == Theme::Dark)
                    .unwrap_or(cfg!(target_os = "linux") || previous_dark);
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
