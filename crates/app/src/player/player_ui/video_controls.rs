//! Video geometry, decoder and equalizer actions use validated typed intents.
use super::{PlayerContext, bind, video_filter_compatibility};
use crate::{PlayerWindow, player::is_editing_or_asking};
use riina_core::{
    Command,
    crop::{MENU_CUSTOM_INDEX, Preset},
    video_controls::{ASPECT_MENU_PRESETS, AspectRatio, Equalizer, HardwareDecoder, Rotation},
    video_reflection::Axis,
};

pub(super) fn install(app: &PlayerWindow, context: &PlayerContext) {
    install_aspect_and_crop(app, context);
    install_rotation_and_picture(app, context);
}

fn install_aspect_and_crop(app: &PlayerWindow, context: &PlayerContext) {
    let menu = app.menu_actions();
    let sidebar = app.sidebar_actions();
    bind!(context, sidebar, on_set_video_aspect, |ctx, text| {
        if !text.is_empty() {
            ctx.activity();
            ctx.send(Command::VideoAspect(AspectRatio::from_text(&text)));
        }
    });
    bind!(
        context,
        menu,
        on_set_menu_video_aspect,
        upgrade(|_ctx, app, index| {
            if menu_action_allowed(&app, app.playback_video().get_video_aspect_known())
                && let Some(label) = item_at(&ASPECT_MENU_PRESETS, index)
            {
                app.sidebar_actions().invoke_set_video_aspect(label.into());
            }
        })
    );
    bind!(
        context,
        sidebar,
        on_set_video_crop,
        upgrade(|ctx, app, index| {
            if index == 6 {
                app.invoke_begin_custom_crop();
            } else {
                apply_crop_preset(&app, &ctx, index, &Preset::ALL);
            }
        })
    );
    bind!(
        context,
        menu,
        on_toggle_delogo,
        upgrade(|ctx, app| {
            if !app.get_delogo_enabled() || is_editing_or_asking(&app) {
                return;
            }
            ctx.activity();
            if app.get_delogo_active() {
                ctx.send(Command::RemoveDelogo);
            } else {
                app.invoke_begin_delogo();
            }
        })
    );
    bind!(
        context,
        menu,
        on_set_menu_video_crop,
        upgrade(|ctx, app, index| {
            if !menu_action_allowed(&app, app.playback_video().get_video_crop_known()) {
                return;
            }
            if index == MENU_CUSTOM_INDEX as i32 {
                app.invoke_begin_custom_crop();
            } else {
                apply_crop_preset(&app, &ctx, index, &Preset::MENU_ALL);
            }
        })
    );
}

fn item_at<T: Copy>(items: &[T], index: i32) -> Option<T> {
    items.get(usize::try_from(index).ok()?).copied()
}

/// Whether a video menu choice may act now. `known` says that mpv has reported
/// the value the choice would change.
fn menu_action_allowed(app: &PlayerWindow, known: bool) -> bool {
    refresh_video_menu(app);
    app.get_loaded() && known && !is_editing_or_asking(app)
}

/// Crop to the preset at `index`, where index 0 removes the crop.
fn apply_crop_preset(app: &PlayerWindow, context: &PlayerContext, index: i32, presets: &[Preset]) {
    let preset = if index == 0 {
        None
    } else if let Some(preset) = item_at(presets, index - 1) {
        Some(preset)
    } else {
        return;
    };
    context.activity();
    send_filter_change(app, context, Command::VideoCrop(preset));
}

fn send_filter_change(app: &PlayerWindow, context: &PlayerContext, command: Command) {
    if let Err(error) = video_filter_compatibility::send(app, context.commands(), command) {
        crate::diagnostics::report(app, error);
    }
}

fn install_rotation_and_picture(app: &PlayerWindow, context: &PlayerContext) {
    let sidebar = app.sidebar_actions();
    bind!(context, sidebar, on_set_video_rotation, |ctx, degrees| {
        rotate(&ctx, degrees);
    });
    bind!(
        context,
        app.menu_actions(),
        on_set_menu_video_rotation,
        upgrade(|ctx, app, degrees| {
            if menu_action_allowed(&app, app.playback_video().get_video_rotation_known()) {
                rotate(&ctx, degrees);
            }
        })
    );
    bind!(
        context,
        sidebar,
        on_set_hardware_decoding,
        upgrade(|ctx, app, enabled| {
            let mode = if enabled {
                crate::codec_preferences::hardware_decoder(
                    app.player_preferences().get_hardware_decoder_index(),
                )
                .unwrap_or(HardwareDecoder::Auto)
            } else {
                HardwareDecoder::Disabled
            };
            ctx.activity();
            ctx.send(Command::HardwareDecoding(mode));
        })
    );
    bind!(
        context,
        sidebar,
        on_set_video_equalizer,
        |ctx, index, value| {
            if let Some(option) = item_at(&Equalizer::ALL, index)
                && (-100.0..=100.0).contains(&value)
            {
                ctx.activity();
                // NSSlider's integer action uses whole units. The backend validates
                // the range again so every caller obeys the same portable contract.
                ctx.send(Command::VideoEqualizer {
                    option,
                    value: value as i64,
                });
            }
        }
    );
}

fn rotate(context: &PlayerContext, degrees: i32) {
    if let Some(rotation) = Rotation::from_degrees(degrees.into()) {
        context.activity();
        context.send(Command::VideoRotation(rotation));
    }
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
        ASPECT_MENU_PRESETS.map(slint::SharedString::from).to_vec(),
    ));
}

pub(super) fn install_reflection(app: &PlayerWindow, context: &PlayerContext) {
    bind!(
        context,
        app.menu_actions(),
        on_toggle_video_reflection,
        upgrade(|ctx, app, horizontal| {
            if menu_action_allowed(&app, app.get_reflection_known()) {
                let axis = if horizontal {
                    Axis::Horizontal
                } else {
                    Axis::Vertical
                };
                send_filter_change(&app, &ctx, Command::ToggleVideoReflection(axis));
            }
        })
    );
}

pub(super) fn install_deinterlace(app: &PlayerWindow, context: &PlayerContext) {
    bind!(
        context,
        app.menu_actions(),
        on_toggle_deinterlace,
        upgrade(|ctx, app| {
            if menu_action_allowed(&app, app.get_deinterlace_known()) {
                ctx.activity();
                ctx.send(Command::ToggleDeinterlace);
            }
        })
    );
}
