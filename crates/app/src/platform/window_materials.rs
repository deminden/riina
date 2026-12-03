//! Native backdrops for auxiliary windows. Slint supplies the opaque fallback.

#[cfg(target_os = "windows")]
use super::windows::materials;
#[cfg(target_os = "windows")]
use slint::{
    ComponentHandle,
    winit_030::{
        WinitWindowAccessor,
        winit::window::{Theme, Window},
    },
};
#[cfg(target_os = "windows")]
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

pub(crate) fn enable_welcome_mica(window: &crate::WelcomeWindow) {
    #[cfg(target_os = "windows")]
    Backdrop {
        title: "Welcome",
        kind: Kind::Mica,
        is_enabled: crate::WelcomeWindow::get_mica_backdrop_enabled,
        set_enabled: crate::WelcomeWindow::set_mica_backdrop_enabled,
        theme: |_| Some(Theme::Dark),
    }
    .enable(window);
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

pub(crate) fn enable_preferences_mica(window: &crate::PreferencesWindow) {
    #[cfg(target_os = "windows")]
    Backdrop {
        title: "Preferences",
        kind: Kind::Mica,
        is_enabled: crate::PreferencesWindow::get_mica_backdrop_enabled,
        set_enabled: crate::PreferencesWindow::set_mica_backdrop_enabled,
        theme: |_| None,
    }
    .enable(window);
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

pub(crate) fn enable_about_acrylic(window: &crate::AboutWindow) {
    #[cfg(target_os = "windows")]
    Backdrop {
        title: "About",
        kind: Kind::Acrylic,
        is_enabled: crate::AboutWindow::get_acrylic_backdrop_enabled,
        set_enabled: crate::AboutWindow::set_acrylic_backdrop_enabled,
        theme: |window| Some(window_theme(window.get_dark_theme())),
    }
    .enable(window);
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

pub(crate) fn enable_video_filters_acrylic(window: &crate::VideoFiltersWindow) {
    #[cfg(target_os = "windows")]
    enable_acrylic_if_needed(
        window,
        "Video Filters",
        crate::VideoFiltersWindow::get_acrylic_backdrop_enabled,
        crate::VideoFiltersWindow::set_acrylic_backdrop_enabled,
        |window| Some(window_theme(window.get_dark_theme())),
    );
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

pub(crate) fn enable_history_acrylic(window: &crate::PlaybackHistoryWindow) {
    #[cfg(target_os = "windows")]
    enable_acrylic_if_needed(
        window,
        "Playback History",
        crate::PlaybackHistoryWindow::get_acrylic_backdrop_enabled,
        crate::PlaybackHistoryWindow::set_acrylic_backdrop_enabled,
        |_| Some(Theme::Light),
    );
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

pub(crate) fn enable_log_viewer_acrylic(window: &crate::LogViewerWindow) {
    #[cfg(target_os = "windows")]
    enable_acrylic_if_needed(
        window,
        "Log Viewer",
        crate::LogViewerWindow::get_acrylic_backdrop_enabled,
        crate::LogViewerWindow::set_acrylic_backdrop_enabled,
        |_| Some(Theme::Light),
    );
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

pub(crate) fn enable_online_subtitles_acrylic(window: &crate::OnlineSubtitlesWindow) {
    #[cfg(target_os = "windows")]
    enable_acrylic_if_needed(
        window,
        "Online Subtitles",
        crate::OnlineSubtitlesWindow::get_acrylic_backdrop_enabled,
        crate::OnlineSubtitlesWindow::set_acrylic_backdrop_enabled,
        |_| Some(Theme::Light),
    );
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

pub(crate) fn enable_font_picker_acrylic(window: &crate::FontPicker) {
    #[cfg(target_os = "windows")]
    enable_acrylic_if_needed(
        window,
        "Font Picker",
        crate::FontPicker::get_acrylic_backdrop_enabled,
        crate::FontPicker::set_acrylic_backdrop_enabled,
        |window| Some(window_theme(window.get_dark_theme())),
    );
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

#[cfg(target_os = "windows")]
pub(crate) fn enable_pip_acrylic(window: &crate::PictureInPictureWindow) {
    enable_acrylic_if_needed(
        window,
        "Picture in Picture",
        crate::PictureInPictureWindow::get_acrylic_backdrop_enabled,
        crate::PictureInPictureWindow::set_acrylic_backdrop_enabled,
        |_| Some(Theme::Dark),
    );
}

#[cfg(target_os = "windows")]
fn window_theme(dark: bool) -> Theme {
    if dark { Theme::Dark } else { Theme::Light }
}

#[cfg(target_os = "windows")]
fn enable_acrylic_if_needed<W: ComponentHandle + 'static>(
    window: &W,
    title: &'static str,
    is_enabled: fn(&W) -> bool,
    set_enabled: fn(&W, bool),
    theme: fn(&W) -> Option<Theme>,
) {
    if !is_enabled(window) {
        Backdrop {
            title,
            kind: Kind::Acrylic,
            is_enabled,
            set_enabled,
            theme,
        }
        .enable(window);
    }
}

#[cfg(target_os = "windows")]
#[derive(Clone, Copy)]
enum Kind {
    Mica,
    Acrylic,
}

#[cfg(target_os = "windows")]
impl Kind {
    fn is_allowed(self) -> bool {
        match self {
            Self::Mica => materials::native_mica_enabled(),
            Self::Acrylic => materials::native_materials_enabled(),
        }
    }

    fn apply(self, window: &Window, enabled: bool) -> Result<(), String> {
        if !enabled {
            return materials::clear_system_backdrop(window);
        }
        match self {
            Self::Mica => materials::apply_main_window_mica(window),
            Self::Acrylic => materials::apply_transient_window_acrylic(window),
        }
    }
}

#[cfg(target_os = "windows")]
struct Backdrop<W> {
    title: &'static str,
    kind: Kind,
    is_enabled: fn(&W) -> bool,
    set_enabled: fn(&W, bool),
    theme: fn(&W) -> Option<Theme>,
}

#[cfg(target_os = "windows")]
impl<W: ComponentHandle + 'static> Backdrop<W> {
    fn enable(self, window: &W) {
        let weak = window.as_weak();
        let title = self.title;
        if let Err(error) = slint::spawn_local(async move {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let policy_enabled = self.kind.is_allowed();
            let mut ready = (self.is_enabled)(&window) == policy_enabled;
            let native = match window.window().winit_window().await {
                Ok(native) => native,
                Err(error) => {
                    crate::diagnostics::warn!(
                        "Windows {title} window unavailable; keeping its solid surface: {error}"
                    );
                    return;
                }
            };
            let identity = match materials::window_identity(&native) {
                Ok(identity) => identity,
                Err(error) => {
                    crate::diagnostics::warn!(
                        "Could not identify the Windows {title} window: {error}"
                    );
                    return;
                }
            };
            native.set_theme((self.theme)(&window));
            if (self.is_enabled)(&window) != policy_enabled {
                match self.kind.apply(&native, policy_enabled) {
                    Ok(()) => {
                        (self.set_enabled)(&window, policy_enabled);
                        ready = true;
                    }
                    Err(error) => {
                        if !policy_enabled {
                            (self.set_enabled)(&window, false);
                        }
                        ready = false;
                        crate::diagnostics::warn!(
                            "Windows {title} backdrop unavailable; keeping its solid surface: {error}"
                        );
                    }
                }
            }
            self.watch(&window, identity, policy_enabled, ready);
        }) {
            crate::diagnostics::warn!("Could not schedule the Windows {title} material: {error}");
        }
    }

    fn watch(self, window: &W, identity: isize, mut policy: bool, mut ready: bool) {
        let weak = window.as_weak();
        let mut last_theme = (self.theme)(window);
        let mut retry_delay = POLICY_POLL;
        let mut retry_after = Instant::now();
        let mut last_error = None::<String>;
        let monitor = Box::new(move |policy_enabled| {
            let Some(window) = weak.upgrade() else {
                return false;
            };
            let theme = (self.theme)(&window);
            if theme != last_theme {
                window
                    .window()
                    .with_winit_window(|native| native.set_theme(theme));
                last_theme = theme;
            }
            if policy != policy_enabled {
                policy = policy_enabled;
                ready = false;
                retry_delay = POLICY_POLL;
                retry_after = Instant::now();
                last_error = None;
            }
            if (ready && (self.is_enabled)(&window) == policy) || Instant::now() < retry_after {
                return true;
            }
            let mut update = None;
            window.window().with_winit_window(|native| {
                update = Some(self.kind.apply(native, policy));
            });
            if let Some(Ok(())) = update {
                (self.set_enabled)(&window, policy);
                ready = true;
                retry_delay = POLICY_POLL;
                last_error = None;
                return true;
            }
            if !policy {
                (self.set_enabled)(&window, false);
            }
            ready = false;
            if let Some(Err(error)) = update
                && last_error.as_deref() != Some(error.as_str())
            {
                crate::diagnostics::warn!(
                    "Could not update Windows {} backdrop policy: {error}",
                    self.title
                );
                last_error = Some(error);
            }
            retry_after = Instant::now() + retry_delay;
            retry_delay = (retry_delay * 2).min(Duration::from_secs(30));
            true
        });
        register_monitor(identity, self.kind, monitor);
    }
}

#[cfg(target_os = "windows")]
const POLICY_POLL: Duration = Duration::from_millis(500);
#[cfg(target_os = "windows")]
type Monitor = Box<dyn FnMut(bool) -> bool>;
#[cfg(target_os = "windows")]
type RegisteredMonitor = (isize, Kind, Monitor);

#[cfg(target_os = "windows")]
thread_local! {
    static MONITORS: RefCell<Vec<RegisteredMonitor>> = const { RefCell::new(Vec::new()) };
    static TIMER: RefCell<Option<slint::Timer>> = const { RefCell::new(None) };
}

#[cfg(target_os = "windows")]
fn register_monitor(identity: isize, kind: Kind, monitor: Monitor) {
    MONITORS.with(|monitors| {
        let mut monitors = monitors.borrow_mut();
        monitors.retain(|(registered_identity, _, _)| *registered_identity != identity);
        monitors.push((identity, kind, monitor));
    });
    TIMER.with(|timer_slot| {
        let mut timer_slot = timer_slot.borrow_mut();
        let timer = timer_slot.get_or_insert_with(slint::Timer::default);
        timer.start(slint::TimerMode::Repeated, POLICY_POLL, || {
            MONITORS.with(|monitors| {
                monitors
                    .borrow_mut()
                    .retain_mut(|(_, kind, monitor)| monitor(kind.is_allowed()));
                if monitors.borrow().is_empty() {
                    TIMER.with(|timer| {
                        if let Some(timer) = timer.borrow().as_ref() {
                            timer.stop();
                        }
                    });
                }
            });
        });
    });
}
