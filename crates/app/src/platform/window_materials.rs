//! Native backdrops for auxiliary windows. Slint supplies the opaque fallback.

#[cfg(target_os = "windows")]
use super::windows::materials;
#[cfg(target_os = "windows")]
use crate::repeating_timer::RepeatingTimer;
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

/// The auxiliary surface a native material belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SurfaceRole {
    Welcome,
    Preferences,
    About,
    VideoFilters,
    History,
    LogViewer,
    OnlineSubtitles,
    FontPicker,
    #[cfg(target_os = "windows")]
    PictureInPicture,
}

/// Apply the native material for `role` behind the window's solid fallback.
#[cfg(target_os = "windows")]
pub(crate) fn apply_window_material<W: MaterialSurface>(window: &W, role: SurfaceRole) {
    let material = Material::for_role(role);
    if material.only_when_disabled && window.material_enabled() {
        return;
    }
    material.backdrop.enable(window);
}

/// Native window materials are not provided outside Windows; the solid
/// Slint surface is used.
#[cfg(not(target_os = "windows"))]
pub(crate) fn apply_window_material<W: MaterialSurface>(_window: &W, _role: SurfaceRole) {}

/// A Slint window whose material state the Windows backdrop code reads and
/// records.
#[cfg(target_os = "windows")]
pub(crate) trait MaterialSurface: ComponentHandle + 'static {
    fn material_enabled(&self) -> bool;
    fn set_material_enabled(&self, enabled: bool);
    /// Whether the window currently draws its dark appearance.
    fn dark_theme(&self) -> bool {
        false
    }
}

/// Every window accepts the no-op material outside Windows.
#[cfg(not(target_os = "windows"))]
pub(crate) trait MaterialSurface {}

#[cfg(not(target_os = "windows"))]
impl<W> MaterialSurface for W {}

#[cfg(target_os = "windows")]
macro_rules! material_surfaces {
    ($($window:ty: $get:ident, $set:ident $(, $dark:ident)?;)*) => {$(
        impl MaterialSurface for $window {
            fn material_enabled(&self) -> bool {
                self.$get()
            }
            fn set_material_enabled(&self, enabled: bool) {
                self.$set(enabled);
            }
            $(fn dark_theme(&self) -> bool {
                self.$dark()
            })?
        }
    )*};
}

#[cfg(target_os = "windows")]
material_surfaces! {
    crate::WelcomeWindow: get_mica_backdrop_enabled, set_mica_backdrop_enabled;
    crate::PreferencesWindow: get_mica_backdrop_enabled, set_mica_backdrop_enabled;
    crate::AboutWindow: get_acrylic_backdrop_enabled, set_acrylic_backdrop_enabled, get_dark_theme;
    crate::VideoFiltersWindow:
        get_acrylic_backdrop_enabled, set_acrylic_backdrop_enabled, get_dark_theme;
    crate::PlaybackHistoryWindow:
        get_acrylic_backdrop_enabled, set_acrylic_backdrop_enabled, get_dark_theme;
    crate::LogViewerWindow:
        get_acrylic_backdrop_enabled, set_acrylic_backdrop_enabled, get_dark_theme;
    crate::OnlineSubtitlesWindow:
        get_acrylic_backdrop_enabled, set_acrylic_backdrop_enabled, get_dark_theme;
    crate::FontPicker: get_acrylic_backdrop_enabled, set_acrylic_backdrop_enabled, get_dark_theme;
    crate::PictureInPictureWindow: get_acrylic_backdrop_enabled, set_acrylic_backdrop_enabled;
}

#[cfg(target_os = "windows")]
#[derive(Clone, Copy)]
struct Material {
    backdrop: Backdrop,
    /// Transient windows keep a material that is already applied.
    only_when_disabled: bool,
}

#[cfg(target_os = "windows")]
impl Material {
    const fn for_role(role: SurfaceRole) -> Self {
        use MaterialTheme::{Dark, FollowWindow, System};
        let (title, kind, theme, only_when_disabled) = match role {
            SurfaceRole::Welcome => ("Welcome", Kind::Mica, Dark, false),
            SurfaceRole::Preferences => ("Preferences", Kind::Mica, System, false),
            SurfaceRole::About => ("About", Kind::Acrylic, FollowWindow, false),
            SurfaceRole::VideoFilters => ("Video Filters", Kind::Acrylic, FollowWindow, true),
            SurfaceRole::History => ("Playback History", Kind::Acrylic, FollowWindow, true),
            SurfaceRole::LogViewer => ("Log Viewer", Kind::Acrylic, FollowWindow, true),
            SurfaceRole::OnlineSubtitles => ("Online Subtitles", Kind::Acrylic, FollowWindow, true),
            SurfaceRole::FontPicker => ("Font Picker", Kind::Acrylic, FollowWindow, true),
            SurfaceRole::PictureInPicture => ("Picture in Picture", Kind::Acrylic, Dark, true),
        };
        Self {
            backdrop: Backdrop { title, kind, theme },
            only_when_disabled,
        }
    }
}

/// The window theme requested for the native frame and material.
#[cfg(target_os = "windows")]
#[derive(Clone, Copy)]
enum MaterialTheme {
    /// Leave the theme to the system.
    System,
    Dark,
    /// Follow the window's own dark appearance.
    FollowWindow,
}

#[cfg(target_os = "windows")]
impl MaterialTheme {
    fn for_window(self, window: &impl MaterialSurface) -> Option<Theme> {
        match self {
            Self::System => None,
            Self::Dark => Some(Theme::Dark),
            Self::FollowWindow if window.dark_theme() => Some(Theme::Dark),
            Self::FollowWindow => Some(Theme::Light),
        }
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
        let applied = if !enabled {
            materials::clear_system_backdrop(window)
        } else {
            match self {
                Self::Mica => materials::apply_main_window_mica(window),
                Self::Acrylic => materials::apply_transient_window_acrylic(window),
            }
        };
        applied.map_err(String::from)
    }
}

#[cfg(target_os = "windows")]
#[derive(Clone, Copy)]
struct Backdrop {
    title: &'static str,
    kind: Kind,
    theme: MaterialTheme,
}

#[cfg(target_os = "windows")]
impl Backdrop {
    fn enable<W: MaterialSurface>(self, window: &W) {
        let weak = window.as_weak();
        let title = self.title;
        if let Err(error) = slint::spawn_local(async move {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let policy_enabled = self.kind.is_allowed();
            let mut ready = window.material_enabled() == policy_enabled;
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
            native.set_theme(self.theme.for_window(&window));
            if window.material_enabled() != policy_enabled {
                match self.kind.apply(&native, policy_enabled) {
                    Ok(()) => {
                        window.set_material_enabled(policy_enabled);
                        ready = true;
                    }
                    Err(error) => {
                        if !policy_enabled {
                            window.set_material_enabled(false);
                        }
                        ready = false;
                        crate::diagnostics::warn!(
                            "Windows {title} backdrop unavailable; keeping its solid surface: {error}"
                        );
                    }
                }
            }
            self.watch(
                &window,
                identity,
                AppliedMaterial {
                    policy: policy_enabled,
                    ready,
                },
            );
        }) {
            crate::diagnostics::warn!("Could not schedule the Windows {title} material: {error}");
        }
    }

    fn watch<W: MaterialSurface>(self, window: &W, identity: isize, applied: AppliedMaterial) {
        let AppliedMaterial {
            mut policy,
            mut ready,
        } = applied;
        let weak = window.as_weak();
        let mut last_theme = self.theme.for_window(window);
        let mut retry_delay = POLICY_POLL;
        let mut retry_after = Instant::now();
        let mut last_error = None::<String>;
        let monitor = Box::new(move |policy_enabled| {
            let Some(window) = weak.upgrade() else {
                return false;
            };
            let theme = self.theme.for_window(&window);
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
            if (ready && window.material_enabled() == policy) || Instant::now() < retry_after {
                return true;
            }
            let mut update = None;
            window.window().with_winit_window(|native| {
                update = Some(self.kind.apply(native, policy));
            });
            if let Some(Ok(())) = update {
                window.set_material_enabled(policy);
                ready = true;
                retry_delay = POLICY_POLL;
                last_error = None;
                return true;
            }
            if !policy {
                window.set_material_enabled(false);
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

/// The backdrop policy last applied to a window and whether applying it worked.
#[cfg(target_os = "windows")]
struct AppliedMaterial {
    policy: bool,
    ready: bool,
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
    static TIMER: RefCell<Option<RepeatingTimer>> = const { RefCell::new(None) };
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
        let timer = timer_slot.get_or_insert_with(RepeatingTimer::default);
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
