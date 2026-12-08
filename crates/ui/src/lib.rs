//! Generated Slint components shared by the player and headless widget tests.

extern crate self as slint;
extern crate slint as slint_runtime;

pub(crate) use slint_runtime::*;
#[doc(hidden)]
pub use slint_runtime::{ComponentHandle, Global, ModelExt};

mod caption_text;
mod globals;
mod menu_tree;
mod models;
pub use caption_text::bind_caption_text;
pub use models::{row_model, rows, string_model, strings};
mod player_menu;
pub use player_menu::{PlayerMenuCatalog, PlayerMenuItem};
mod playback_menu;
mod playlist_viewport;
mod settings_search;
pub use playback_menu::{
    IdlePlaybackAction, PlaybackMenuCatalog, PlaybackMenuOptions, PlaybackMenuRow,
    menu_alternate_title,
};
pub use playlist_viewport::bind_playlist_viewports;
pub use settings_search::layout_settings_search_results;

// Slint's generated code uses this namespace for its item-tree menu provider.
// Keep all other imports on the pinned runtime.
pub(crate) mod private_unstable_api {
    pub(crate) use slint_runtime::private_unstable_api::*;

    pub(crate) mod re_exports {
        pub(crate) use crate::menu_tree::MenuFromItemTree;
        pub(crate) use slint_runtime::private_unstable_api::re_exports::*;
    }
}

#[expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "These operations are emitted by the Slint widget generator"
)]
mod generated {
    slint_runtime::include_modules!();
}

pub use generated::*;

/// Use the same desktop interval as Slint's pointer recognizer for delayed actions.
pub fn double_click_interval(window: &slint_runtime::Window) -> std::time::Duration {
    i_slint_core::window::WindowInner::from_pub(window)
        .context()
        .platform()
        .click_interval()
}

/// Bind the shared track lists to stable engine IDs when their rows change.
pub fn bind_track_list_lookup(player: &PlayerWindow) {
    player
        .global::<PlayerSidebarActions>()
        .on_find_track_index(|rows, token| {
            rows.iter()
                .position(|row| row.token == token)
                .and_then(|index| i32::try_from(index).ok())
                .unwrap_or(-1)
        });
}
