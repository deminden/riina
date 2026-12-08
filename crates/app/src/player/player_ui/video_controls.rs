//! Video geometry, decoder and equalizer actions use validated typed intents.
use super::video_filter_compatibility;
use crate::PlayerWindow;
use crate::ui_binding::bind;
use riina_core::Command;
use riina_mpv::CommandSender;

pub(super) fn install(app: &PlayerWindow, player: &CommandSender) {
    install_aspect_and_crop(app, player);
    install_rotation_and_picture(app, player);
}

fn install_aspect_and_crop(app: &PlayerWindow, player: &CommandSender) {
    bind!(
        window(app),
        app.sidebar_actions(),
        on_set_video_aspect,
        [player],
        |app, text| {
            if text.is_empty() {
                return;
            }
            let aspect = riina_core::video_controls::AspectRatio::from_text(text.as_str());
            app.control_actions().invoke_activity();
            if let Err(error) = player.send(Command::VideoAspect(aspect)) {
                crate::diagnostics::report(&app, error);
            }
        }
    );
    bind!(
        window(app),
        app.menu_actions(),
        on_set_menu_video_aspect,
        [],
        |app, index| {
            refresh_video_menu(&app);
            if !app.get_loaded()
                || !app.playback_video().get_video_aspect_known()
                || app.crop_state().get_crop_editing()
                || app.dialog_state().get_dialog_open()
            {
                return;
            }
            if let Some(label) = usize::try_from(index)
                .ok()
                .and_then(|index| riina_core::video_controls::ASPECT_MENU_PRESETS.get(index))
            {
                app.sidebar_actions()
                    .invoke_set_video_aspect((*label).into());
            }
        }
    );
    bind!(
        window(app),
        app.sidebar_actions(),
        on_set_video_crop,
        [player],
        |app, index| {
            if index == 6 {
                app.invoke_begin_custom_crop();
                return;
            }
            let preset = if index == 0 {
                None
            } else if let Some(preset) = usize::try_from(index - 1)
                .ok()
                .and_then(|index| riina_core::crop::Preset::ALL.get(index))
                .copied()
            {
                Some(preset)
            } else {
                return;
            };
            app.control_actions().invoke_activity();
            if let Err(error) =
                video_filter_compatibility::send(&app, &player, Command::VideoCrop(preset))
            {
                crate::diagnostics::report(&app, error);
            }
        }
    );
    bind!(
        window(app),
        app.menu_actions(),
        on_toggle_delogo,
        [player],
        |app| {
            if !app.get_delogo_enabled()
                || app.crop_state().get_crop_editing()
                || app.dialog_state().get_dialog_open()
            {
                return;
            }
            app.control_actions().invoke_activity();
            if app.get_delogo_active() {
                if let Err(error) = player.send(Command::RemoveDelogo) {
                    crate::diagnostics::report(&app, error);
                }
            } else {
                app.invoke_begin_delogo();
            }
        }
    );
    bind!(
        window(app),
        app.menu_actions(),
        on_set_menu_video_crop,
        [player],
        |app, index| {
            refresh_video_menu(&app);
            if !app.get_loaded()
                || !app.playback_video().get_video_crop_known()
                || app.crop_state().get_crop_editing()
                || app.dialog_state().get_dialog_open()
            {
                return;
            }
            if index == riina_core::crop::MENU_CUSTOM_INDEX as i32 {
                app.invoke_begin_custom_crop();
                return;
            }
            let preset = if index == 0 {
                None
            } else if let Some(preset) = usize::try_from(index - 1)
                .ok()
                .and_then(|index| riina_core::crop::Preset::MENU_ALL.get(index))
                .copied()
            {
                Some(preset)
            } else {
                return;
            };
            app.control_actions().invoke_activity();
            if let Err(error) =
                video_filter_compatibility::send(&app, &player, Command::VideoCrop(preset))
            {
                crate::diagnostics::report(&app, error);
            }
        }
    );
}

fn install_rotation_and_picture(app: &PlayerWindow, player: &CommandSender) {
    bind!(
        window(app),
        app.sidebar_actions(),
        on_set_video_rotation,
        [player],
        |app, degrees| {
            if let Some(rotation) =
                riina_core::video_controls::Rotation::from_degrees(degrees.into())
            {
                app.control_actions().invoke_activity();
                if let Err(error) = player.send(Command::VideoRotation(rotation)) {
                    crate::diagnostics::report(&app, error);
                }
            }
        }
    );
    bind!(
        window(app),
        app.menu_actions(),
        on_set_menu_video_rotation,
        [player],
        |app, degrees| {
            refresh_video_menu(&app);
            if !app.get_loaded()
                || !app.playback_video().get_video_rotation_known()
                || app.crop_state().get_crop_editing()
                || app.dialog_state().get_dialog_open()
            {
                return;
            }
            let Some(rotation) = riina_core::video_controls::Rotation::from_degrees(degrees.into())
            else {
                return;
            };
            app.control_actions().invoke_activity();
            if let Err(error) = player.send(Command::VideoRotation(rotation)) {
                crate::diagnostics::report(&app, error);
            }
        }
    );
    bind!(
        window(app),
        app.sidebar_actions(),
        on_set_hardware_decoding,
        [player],
        |app, enabled| {
            app.control_actions().invoke_activity();
            let mode = if enabled {
                crate::codec_preferences::hardware_decoder(
                    app.player_preferences().get_hardware_decoder_index(),
                )
                .unwrap_or(riina_core::video_controls::HardwareDecoder::Auto)
            } else {
                riina_core::video_controls::HardwareDecoder::Disabled
            };
            if let Err(error) = player.send(Command::HardwareDecoding(mode)) {
                crate::diagnostics::report(&app, error);
            }
        }
    );
    bind!(
        window(app),
        app.sidebar_actions(),
        on_set_video_equalizer,
        [player],
        |app, index, value| {
            let option = usize::try_from(index).ok().and_then(|index| {
                riina_core::video_controls::Equalizer::ALL
                    .get(index)
                    .copied()
            });
            if let Some(option) = option
                && value.is_finite()
                && (-100.0..=100.0).contains(&value)
            {
                app.control_actions().invoke_activity();
                // NSSlider's integer action uses whole units. The backend validates
                // the range again so every caller obeys the same portable contract.
                if let Err(error) = player.send(Command::VideoEqualizer {
                    option,
                    value: value as i64,
                }) {
                    crate::diagnostics::report(&app, error);
                }
            }
        }
    );
}

pub(super) fn refresh_video_menu(app: &PlayerWindow) {
    // Native check items toggle before dispatch. A no-op or rejected command
    // cannot dirty the observed selection, so renew the model identity to make
    // Slint rebuild the menu from confirmed state rather than that local toggle.
    let video = app.playback_video();
    video.set_video_crop_menu_labels(riina_ui::row_model(
        riina_core::crop::MENU_LABELS
            .map(slint::SharedString::from)
            .to_vec(),
    ));
    video.set_video_aspect_menu_labels(riina_ui::row_model(
        riina_core::video_controls::ASPECT_MENU_PRESETS
            .map(slint::SharedString::from)
            .to_vec(),
    ));
}

pub(super) fn install_reflection(app: &PlayerWindow, player: &CommandSender) {
    bind!(
        window(app),
        app.menu_actions(),
        on_toggle_video_reflection,
        [player],
        |app, horizontal| {
            refresh_video_menu(&app);
            if !app.get_loaded()
                || !app.get_reflection_known()
                || app.crop_state().get_crop_editing()
                || app.dialog_state().get_dialog_open()
            {
                return;
            }
            let axis = if horizontal {
                riina_core::video_reflection::Axis::Horizontal
            } else {
                riina_core::video_reflection::Axis::Vertical
            };
            if let Err(error) = video_filter_compatibility::send(
                &app,
                &player,
                Command::ToggleVideoReflection(axis),
            ) {
                crate::diagnostics::report(&app, error);
            }
        }
    );
}

pub(super) fn install_deinterlace(app: &PlayerWindow, player: &CommandSender) {
    bind!(
        window(app),
        app.menu_actions(),
        on_toggle_deinterlace,
        [player],
        |app| {
            refresh_video_menu(&app);
            if !app.get_loaded()
                || !app.get_deinterlace_known()
                || app.crop_state().get_crop_editing()
                || app.dialog_state().get_dialog_open()
            {
                return;
            }
            app.control_actions().invoke_activity();
            if let Err(error) = player.send(Command::ToggleDeinterlace) {
                crate::diagnostics::report(&app, error);
            }
        }
    );
}
