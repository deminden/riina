//! Native policy for an application with no visible player.
use crate::player_ui::{ApplicationServices, StopDisposition};
use std::rc::Rc;

pub(crate) const HAS_IDLE_MENU: bool = cfg!(target_os = "macos");
/// The application can start with documents before any window exists.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) const WINDOWLESS_COLD_OPEN: bool = cfg!(target_os = "linux");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LastWindowAction {
    Quit,
    IdleMenu,
    Welcome,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClosedWindow {
    Player,
    Welcome,
    Retired,
}

/// Whether an application without windows keeps running behind an idle menu.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum IdleMenu {
    Available,
    Unavailable,
}

impl IdleMenu {
    /// This platform's behaviour.
    pub(crate) const NATIVE: Self = if HAS_IDLE_MENU {
        Self::Available
    } else {
        Self::Unavailable
    };
}

pub(crate) const fn last_window_action(
    quit_when_empty: bool,
    closed: ClosedWindow,
    idle_menu: IdleMenu,
) -> LastWindowAction {
    if quit_when_empty {
        LastWindowAction::Quit
    } else if matches!(idle_menu, IdleMenu::Available) {
        LastWindowAction::IdleMenu
    } else if matches!(closed, ClosedWindow::Player) {
        LastWindowAction::Welcome
    } else {
        LastWindowAction::Quit
    }
}

pub(crate) fn bind_auxiliary_close(services: &ApplicationServices, callback: Rc<dyn Fn()>) {
    services.open_url.closed.bind(callback.clone());
    services.open_errors.closed.bind(callback.clone());
    if HAS_IDLE_MENU {
        services.about.closed.bind(callback.clone());
        services.logs.closed.bind(callback.clone());
        services.updates.closed.bind(callback.clone());
        services.highlights.closed.bind(callback.clone());
        #[cfg(target_os = "macos")]
        {
            services.settings.profile().closed.bind(callback.clone());
            services.plugins.bind_application_close(callback.clone());
        }
    }
    services.filters.closed.bind(callback);
}

pub(crate) fn auxiliary_is_visible(services: &ApplicationServices) -> bool {
    if services.history.is_visible()
        || services.filters.is_visible()
        || services.open_url.is_visible()
        || services.open_errors.is_active()
    {
        return true;
    }
    if HAS_IDLE_MENU
        && (services.about.is_visible()
            || services.logs.is_visible()
            || services.updates.is_visible()
            || services.highlights.is_visible())
    {
        return true;
    }
    #[cfg(target_os = "macos")]
    {
        services.settings.profile().is_visible() || services.plugins.auxiliary_is_visible()
    }
    #[cfg(not(target_os = "macos"))]
    false
}

pub(crate) fn hide_auxiliary_tools(services: &ApplicationServices) {
    services.history.hide();
    services.inspector.hide();
    services.logs.hide();
    services.filters.hide();
    services.open_url.hide_for_quit();
    if HAS_IDLE_MENU {
        services.about.hide();
        services.updates.hide_for_quit();
        services.highlights.hide();
        #[cfg(target_os = "macos")]
        {
            super::browser_activation::clear_dock_menu();
            services.settings.profile().hide();
            services.plugins.hide_for_quit();
        }
    }
}

pub(crate) fn apply_stop_disposition(
    services: &ApplicationServices,
    app: &crate::PlayerWindow,
    disposition: StopDisposition,
) -> bool {
    match disposition {
        StopDisposition::Finished => return true,
        StopDisposition::OpenCancelled { stream_attempt } => {
            services
                .open_url
                .recover_retired_player(app, stream_attempt);
        }
        StopDisposition::OpenFailed {
            stream_attempt,
            detail,
        } => {
            if !stream_attempt.is_some_and(|id| services.open_url.recover_retired_player(app, id)) {
                services
                    .open_errors
                    .report(detail, app.appearance().get_dark_theme());
            }
        }
    }
    false
}

pub(crate) fn after_last_player_closed(services: &ApplicationServices) {
    #[cfg(target_os = "macos")]
    services.plugins.request_windowless();
    // Unused on this target.
    #[cfg(not(target_os = "macos"))]
    let _ = services;
}

pub(crate) fn show_idle_menu() {
    #[cfg(target_os = "macos")]
    super::browser_activation::show_idle_menu();
}

#[cfg(target_os = "macos")]
pub(crate) fn show_about(
    services: &ApplicationServices,
    preferences: &riina_core::Preferences,
) -> Result<(), slint::PlatformError> {
    use slint::ComponentHandle;

    let about = &services.about;
    let window = about.window_for(None)?;
    about.stop_refresh();
    about.probe.use_application(&window);
    crate::about_window::reveal(&window)?;
    window.set_dark_theme(crate::appearance_preferences::window_is_dark(
        window.window(),
        preferences.theme_material,
    ));
    about.probe.request(&window);
    Ok(())
}

#[cfg(target_os = "macos")]
pub(crate) fn show_highlights(
    services: &ApplicationServices,
    preferences: &riina_core::Preferences,
) -> Result<(), slint::PlatformError> {
    use slint::ComponentHandle;

    let dark = preferences.theme_material.dark_for(true);
    let window = services.highlights.show(None, None, dark)?;
    window.set_dark_theme(crate::appearance_preferences::window_is_dark(
        window.window(),
        preferences.theme_material,
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::ComponentHandle;

    #[test]
    fn desktop_close_returns_to_welcome_only_after_a_player_close() {
        use ClosedWindow::{Player, Retired, Welcome};

        for (quit, closed, idle_menu, expected) in [
            (
                false,
                Player,
                IdleMenu::Unavailable,
                LastWindowAction::Welcome,
            ),
            (
                false,
                Welcome,
                IdleMenu::Unavailable,
                LastWindowAction::Quit,
            ),
            (
                false,
                Retired,
                IdleMenu::Unavailable,
                LastWindowAction::Quit,
            ),
            (true, Player, IdleMenu::Unavailable, LastWindowAction::Quit),
            (
                false,
                Welcome,
                IdleMenu::Available,
                LastWindowAction::IdleMenu,
            ),
            (true, Player, IdleMenu::Available, LastWindowAction::Quit),
        ] {
            assert_eq!(last_window_action(quit, closed, idle_menu), expected);
        }
    }

    #[test]
    fn about_participates_in_the_idle_menu_lifecycle() -> Result<(), slint::PlatformError> {
        i_slint_backend_testing::init_no_event_loop();
        let services = ApplicationServices::default();
        let window = services.about.window_for(None)?;
        assert!(!auxiliary_is_visible(&services));

        window.show()?;
        assert_eq!(auxiliary_is_visible(&services), HAS_IDLE_MENU);
        hide_auxiliary_tools(&services);
        assert_eq!(window.window().is_visible(), !HAS_IDLE_MENU);
        assert!(!auxiliary_is_visible(&services));
        window.hide()
    }
}
