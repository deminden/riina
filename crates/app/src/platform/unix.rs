//! macOS/Linux use the shared GL surface; native HDR presentation is still pending.
#[cfg(target_os = "linux")]
pub(crate) mod accessibility;
#[cfg(target_os = "linux")]
pub(super) mod compact_resize;
mod dialogs;
#[cfg(target_os = "linux")]
pub(super) mod display_blackout;
#[cfg(target_os = "linux")]
mod filename_order;
#[cfg(target_os = "linux")]
pub(super) mod fullscreen;
#[cfg(target_os = "linux")]
pub(super) mod offscreen_webview;
#[cfg(target_os = "linux")]
pub(super) mod pip;
#[cfg(target_os = "linux")]
pub(crate) mod plugin_shortcuts;
#[cfg(target_os = "linux")]
pub(super) mod recent_documents;
pub(crate) mod services;
#[cfg(target_os = "linux")]
pub(super) mod startup_smoke;
#[cfg(target_os = "linux")]
pub(super) mod text_recognition;
#[cfg(target_os = "linux")]
pub(crate) mod visibility;
#[cfg(target_os = "linux")]
pub(super) mod x11_work_area;
pub(crate) use dialogs::{save_file_dialog, select_files};

// Unix currently uses the shared GL renderer. A real presentation value keeps
// shared setup closures reachable to rustc while reserving native window APIs
// for a later adapter with a verified surface lifetime.
#[derive(Clone)]
pub(crate) struct NativePresentation;

impl NativePresentation {
    pub(crate) fn display_color(&self) -> riina_core::color_output::DisplayColor {
        riina_core::color_output::DisplayColor::Unmanaged
    }

    pub(crate) fn host(&self) -> slint::Weak<crate::NativeVideoHost> {
        slint::Weak::default()
    }

    pub(crate) fn start_engine(
        &self,
        _options: riina_mpv::StartupOptions,
        _notify: impl Fn(std::sync::Arc<riina_core::Playback>) + Send + 'static,
    ) -> Result<riina_mpv::Player, riina_mpv::EngineError> {
        Err(riina_mpv::EngineError::InvalidArgument {
            reason: "Native-window playback is unavailable on this platform",
        })
    }
}
