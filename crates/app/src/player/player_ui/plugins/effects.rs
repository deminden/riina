//! Project typed plugin messages onto the player or the native presenters.
use super::super::plugin_menus::{remove_plugin_menu_rows, replace_plugin_menu_rows};
use super::{
    plugin_sidebar_tab_added, plugin_sidebar_tab_removed, select_plugin_sidebar_tab, window,
};
use crate::{
    NativeVideoHost, PlayerWindow, platform,
    plugin_host::{PluginHostHandle, PluginHostMessage},
    video_osd,
};
use riina_core::{Command, plugin_sidebar::PluginSidebarEffect, sync::lock};
use riina_mpv::CommandSender;
use riina_ui::{PlaybackFeedbackText, PlayerCropState, PlayerOsdState};
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
};

pub(super) struct PluginEffects {
    pub(super) commands: Arc<Mutex<Option<CommandSender>>>,
    pub(super) window_host: Option<slint::Weak<NativeVideoHost>>,
    pub(super) overlay: platform::PluginOverlayDelivery,
    pub(super) sidebar: Rc<RefCell<platform::PluginSidebarPresenter>>,
    pub(super) sidebar_host: PluginHostHandle,
}

impl PluginEffects {
    pub(super) fn apply(&self, app: &PlayerWindow, message: PluginHostMessage) {
        match message {
            PluginHostMessage::Log(text) | PluginHostMessage::Status(text) => {
                app.set_status(text.into());
            }
            PluginHostMessage::PlayerCommand(
                command @ (Command::PlaylistNext
                | Command::PlaylistPrevious
                | Command::SelectPlaylistId(_)),
            ) => {
                if crate::player::surface::is_parked(app) {
                    return;
                }
                let sender = lock(&self.commands).clone();
                if let Some(sender) = sender
                    && let Err(error) =
                        crate::player::playlist_edits::navigate(app, &sender, command)
                {
                    crate::diagnostics::report(
                        app,
                        format!("Plugin playlist navigation failed: {error}"),
                    );
                }
            }
            PluginHostMessage::PlayerCommand(command) => {
                if crate::player::surface::is_parked(app)
                    && (command.replaces_media() || matches!(command, Command::AppendFiles(_)))
                {
                    // This window no longer accepts playback requests from its old realm.
                    return;
                }
                let command = if matches!(command, Command::Stop(_)) {
                    crate::media_open::stop_command(app)
                } else if command.replaces_media() {
                    crate::media_open::invalidate(app);
                    command
                } else {
                    if matches!(command, Command::AppendFiles(_))
                        && let Some(observer) = super::super::ObserverId::for_window(app)
                    {
                        observer.supersede_media();
                    }
                    command
                };
                self.send(app, command, "Plugin player command failed");
            }
            PluginHostMessage::ObserveMpvProperty(property) => {
                self.send(
                    app,
                    Command::ObserveMpvProperty(property),
                    "Could not observe mpv plugin property",
                );
            }
            PluginHostMessage::SetUiVisibility(disabled) => app
                .global::<riina_ui::PlayerControlsState>()
                .set_plugin_ui_disabled(disabled),
            PluginHostMessage::WindowAction(action) => {
                let host = self.window_host.clone();
                // Native frame and minimize requests can dispatch window events.
                // Leave the presenter timer before applying any window action.
                let _ = crate::background::to_ui(app.as_weak(), move |app| {
                    window::apply(&app, host.as_ref(), action);
                });
            }
            PluginHostMessage::ShowOsd {
                message,
                plugin_name,
            } => show_osd(app, message, plugin_name),
            PluginHostMessage::ShowAlert(title, text) => {
                rfd::MessageDialog::new()
                    .set_title(title)
                    .set_description(text)
                    .set_buttons(rfd::MessageButtons::Ok)
                    .show();
            }
            PluginHostMessage::SidebarTabAdded {
                plugin_identifier,
                label,
            } => {
                plugin_sidebar_tab_added(app, &plugin_identifier, &label);
            }
            PluginHostMessage::PluginMenuUpdated {
                plugin_identifier,
                plugin_name,
                global,
                items,
            } => {
                replace_plugin_menu_rows(app, &plugin_identifier, &plugin_name, global, &items);
            }
            PluginHostMessage::RemovePluginMenu(identifier) => {
                remove_plugin_menu_rows(app, &identifier);
                crate::online_subtitles_preferences::replace_plugin_providers(
                    app,
                    &identifier,
                    Vec::new(),
                );
            }
            PluginHostMessage::SubtitleProviders(identifier, providers) => {
                crate::online_subtitles_preferences::replace_plugin_providers(
                    app,
                    &identifier,
                    providers,
                );
            }
            message @ PluginHostMessage::Overlay { .. } => {
                if let Err(error) = self.overlay.apply(message) {
                    app.set_status(error.into());
                }
            }
            PluginHostMessage::RemoveOverlay(identifier) => self.overlay.remove(&identifier),
            message @ PluginHostMessage::Sidebar { .. } => self.present_sidebar(app, message),
            PluginHostMessage::RemoveSidebar(identifier) => {
                self.sidebar.borrow_mut().remove(&identifier);
                plugin_sidebar_tab_removed(app, &identifier);
            }
        }
    }

    fn send(&self, app: &PlayerWindow, command: Command, description: &str) {
        let result = lock(&self.commands)
            .as_ref()
            .map(|sender| sender.send(command));
        if let Some(Err(error)) = result {
            crate::diagnostics::report(app, format!("{description}: {error}"));
        }
    }

    fn present_sidebar(&self, app: &PlayerWindow, message: PluginHostMessage) {
        if let PluginHostMessage::Sidebar { route, effect, .. } = &message {
            match effect {
                PluginSidebarEffect::Show => select_plugin_sidebar_tab(app, &route.identifier),
                PluginSidebarEffect::Hide => {
                    if app.global::<riina_ui::PlayerSidebarState>().get_sidebar() == 7 {
                        app.global::<riina_ui::PlayerSidebarState>().set_sidebar(0);
                    }
                    if app
                        .global::<riina_ui::PlayerSidebarState>()
                        .get_leading_sidebar()
                        == 7
                    {
                        app.global::<riina_ui::PlayerSidebarState>()
                            .set_leading_sidebar(0);
                    }
                }
                _ => {}
            }
        }
        let result = app.window().with_winit_window(|parent| {
            self.sidebar.borrow_mut().apply_host_message(
                parent,
                &self.sidebar_host,
                message,
                platform::PluginSidebarPresenter::viewport(app),
            )
        });
        if let Some(Err(error)) = result {
            app.set_status(error.into());
        }
    }

    pub(super) fn update_presenters(&self, app: &PlayerWindow) {
        let selected = if app.global::<riina_ui::PlayerSidebarState>().get_sidebar() == 7
            || app
                .global::<riina_ui::PlayerSidebarState>()
                .get_leading_sidebar()
                == 7
        {
            let identifier = app
                .global::<riina_ui::PlayerSidebarState>()
                .get_plugin_sidebar_selected_identifier();
            (!identifier.is_empty()).then(|| identifier.to_string())
        } else {
            None
        };
        self.sidebar
            .borrow_mut()
            .update(platform::PluginSidebarPresenter::viewport(app), selected);
    }
}

fn show_osd(app: &PlayerWindow, message: String, plugin_name: String) {
    let osd = app.global::<PlayerOsdState>();
    if !app.get_loaded()
        || app.global::<PlayerCropState>().get_crop_editing()
        || osd.get_screenshot_preview_visible()
        || (osd.get_video_osd_visible() && osd.get_video_osd_required())
    {
        return;
    }
    let detail = app
        .global::<PlaybackFeedbackText>()
        .invoke_from_plugin(plugin_name.into());
    video_osd::present(
        app,
        message,
        detail,
        None,
        video_osd::Visibility::Normal,
        video_osd::CaptionLayout::Wrap,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn plugin_feedback_uses_the_player_osd_and_retains_its_name()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new()?;
        slint::select_bundled_translation("en")?;
        let osd = app.global::<PlayerOsdState>();
        let preferences = app.global::<riina_ui::PlayerPreferences>();
        let presentations = Rc::new(Cell::new(0));
        let observed = presentations.clone();
        app.global::<riina_ui::PlayerControlActions>()
            .on_show_video_osd(move || observed.set(observed.get() + 1));

        show_osd(&app, "Opening".into(), "Examples & tools".into());
        assert_eq!(presentations.get(), 0);
        app.set_loaded(true);
        show_osd(&app, "Ready".into(), "Examples & tools".into());
        assert_eq!(osd.get_video_osd_text(), "Ready");
        assert_eq!(osd.get_video_osd_detail(), "From plugin Examples & tools");
        assert_eq!(presentations.get(), 1);

        osd.set_screenshot_preview_visible(true);
        show_osd(&app, "Another message".into(), "Examples & tools".into());
        osd.set_screenshot_preview_visible(false);
        osd.set_video_osd_visible(true);
        osd.set_video_osd_required(true);
        show_osd(&app, "Another message".into(), "Examples & tools".into());
        osd.set_video_osd_visible(false);
        preferences.set_osd_enabled(false);
        show_osd(&app, "Disabled message".into(), "Examples & tools".into());
        assert_eq!(osd.get_video_osd_text(), "Ready");
        assert_eq!(presentations.get(), 1);
        Ok(())
    }
}
