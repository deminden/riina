use super::model::{PreferenceSection, SectionError};
use crate::{ControlSettingsState, PlayerWindow, PreferencesWindow};
use riina_core::Preferences;
use riina_core::control_preferences::{MouseAction, PinchAction, ScrollAction, SeekType, Settings};
use slint::ComponentHandle;

impl PreferenceSection for Settings {
    fn get(all: &Preferences) -> Self {
        all.controls.clone()
    }

    fn put(self, all: &mut Preferences) {
        all.controls = self;
    }

    fn read_window(window: &PreferencesWindow) -> Result<Self, SectionError> {
        current_window(window).map_err(SectionError::from)
    }

    fn write_window(&self, window: &PreferencesWindow) {
        install_window(window, self);
    }

    fn write_player(&self, app: &PlayerWindow) {
        install_player(app, self);
    }
}

pub(crate) struct ControlEdit {
    previous: Settings,
    selected: Settings,
}

impl ControlEdit {
    pub(crate) fn between(previous: &Settings, selected: &Settings) -> Option<Self> {
        (previous != selected).then(|| Self {
            previous: previous.clone(),
            selected: selected.clone(),
        })
    }

    pub(crate) fn adopt(&self, settings: &mut Settings) {
        macro_rules! copy_changed {
            ($($field:ident),+ $(,)?) => {
                $(if self.previous.$field != self.selected.$field {
                    settings.$field = self.selected.$field;
                })+
            };
        }
        copy_changed!(
            pinch_action,
            force_touch_action,
            single_click_action,
            double_click_action,
            right_click_action,
            middle_click_action,
            accepts_first_mouse,
            vertical_scroll_action,
            horizontal_scroll_action,
            disable_play_slider_scrolling,
            disable_volume_slider_scrolling,
            seek_type,
            relative_seek_amount,
            volume_sensitivity,
            speed_sensitivity,
        );
    }
}

const SINGLE_CLICK_CHOICES: [MouseAction; 3] =
    [MouseAction::None, MouseAction::Pause, MouseAction::HideOsc];
const DOUBLE_CLICK_CHOICES: [MouseAction; 6] = [
    MouseAction::None,
    MouseAction::Fullscreen,
    MouseAction::Pause,
    MouseAction::PictureInPicture,
    MouseAction::AbLoop,
    MouseAction::ResetSpeed,
];
const RIGHT_CLICK_CHOICES: [MouseAction; 6] = [
    MouseAction::None,
    MouseAction::Pause,
    MouseAction::HideOsc,
    MouseAction::PictureInPicture,
    MouseAction::AbLoop,
    MouseAction::ResetSpeed,
];
const FORCE_TOUCH_CHOICES: [MouseAction; 4] = [
    MouseAction::None,
    MouseAction::Fullscreen,
    MouseAction::Pause,
    MouseAction::HideOsc,
];

fn choice_index(action: MouseAction, choices: &[MouseAction]) -> i32 {
    choices
        .iter()
        .position(|choice| *choice == action)
        .unwrap_or(0) as i32
}

fn choice(index: i32, choices: &[MouseAction], label: &str) -> Result<MouseAction, String> {
    usize::try_from(index)
        .ok()
        .and_then(|index| choices.get(index))
        .copied()
        .ok_or_else(|| format!("Invalid {label} action"))
}

pub(crate) fn install_player(app: &PlayerWindow, settings: &Settings) {
    let player_preferences = app.global::<riina_ui::PlayerPreferences>();
    player_preferences.set_control_pinch_index(settings.pinch_action.index());
    player_preferences.set_control_force_touch_index(settings.force_touch_action.index());
    player_preferences.set_control_single_click_index(settings.single_click_action.index());
    player_preferences.set_control_double_click_index(settings.double_click_action.index());
    player_preferences.set_control_right_click_index(settings.right_click_action.index());
    player_preferences.set_control_middle_click_index(settings.middle_click_action.index());
    player_preferences.set_control_accepts_first_mouse(settings.accepts_first_mouse);
    player_preferences.set_control_vertical_scroll_index(settings.vertical_scroll_action.index());
    player_preferences
        .set_control_horizontal_scroll_index(settings.horizontal_scroll_action.index());
    player_preferences
        .set_control_disable_play_slider_scrolling(settings.disable_play_slider_scrolling);
    player_preferences
        .set_control_disable_volume_slider_scrolling(settings.disable_volume_slider_scrolling);
    player_preferences.set_control_seek_type_index(settings.seek_type.index());
    player_preferences.set_control_relative_seek_amount(i32::from(settings.relative_seek_amount));
    player_preferences.set_control_volume_sensitivity(i32::from(settings.volume_sensitivity));
    player_preferences.set_control_speed_sensitivity(i32::from(settings.speed_sensitivity));
}

pub(crate) fn current_player(app: &PlayerWindow) -> Result<Settings, String> {
    let player_preferences = app.global::<riina_ui::PlayerPreferences>();
    let settings = Settings {
        pinch_action: PinchAction::from_index(player_preferences.get_control_pinch_index())
            .ok_or_else(|| "Invalid pinch action".to_owned())?,
        force_touch_action: MouseAction::from_index(
            player_preferences.get_control_force_touch_index(),
        )
        .ok_or_else(|| "Invalid Force Touch action".to_owned())?,
        single_click_action: MouseAction::from_index(
            player_preferences.get_control_single_click_index(),
        )
        .ok_or_else(|| "Invalid single-click action".to_owned())?,
        double_click_action: MouseAction::from_index(
            player_preferences.get_control_double_click_index(),
        )
        .ok_or_else(|| "Invalid double-click action".to_owned())?,
        right_click_action: MouseAction::from_index(
            player_preferences.get_control_right_click_index(),
        )
        .ok_or_else(|| "Invalid right-click action".to_owned())?,
        middle_click_action: MouseAction::from_index(
            player_preferences.get_control_middle_click_index(),
        )
        .ok_or_else(|| "Invalid middle-click action".to_owned())?,
        accepts_first_mouse: player_preferences.get_control_accepts_first_mouse(),
        vertical_scroll_action: ScrollAction::from_index(
            player_preferences.get_control_vertical_scroll_index(),
        )
        .ok_or_else(|| "Invalid vertical-scroll action".to_owned())?,
        horizontal_scroll_action: ScrollAction::from_index(
            player_preferences.get_control_horizontal_scroll_index(),
        )
        .ok_or_else(|| "Invalid horizontal-scroll action".to_owned())?,
        disable_play_slider_scrolling: player_preferences
            .get_control_disable_play_slider_scrolling(),
        disable_volume_slider_scrolling: player_preferences
            .get_control_disable_volume_slider_scrolling(),
        seek_type: SeekType::from_index(player_preferences.get_control_seek_type_index())
            .ok_or_else(|| "Invalid seek type".to_owned())?,
        relative_seek_amount: u8::try_from(player_preferences.get_control_relative_seek_amount())
            .map_err(|_| "Invalid relative seek amount")?,
        volume_sensitivity: u8::try_from(player_preferences.get_control_volume_sensitivity())
            .map_err(|_| "Invalid volume sensitivity")?,
        speed_sensitivity: u8::try_from(player_preferences.get_control_speed_sensitivity())
            .map_err(|_| "Invalid speed sensitivity")?,
    };
    settings.validate().map_err(|error| error.to_string())?;
    Ok(settings)
}

pub(crate) fn install_window(window: &PreferencesWindow, settings: &Settings) {
    let controls = window.global::<ControlSettingsState>();
    controls.set_control_pinch_index(settings.pinch_action.index());
    controls.set_control_force_touch_choice(choice_index(
        settings.force_touch_action,
        &FORCE_TOUCH_CHOICES,
    ));
    controls.set_control_single_click_choice(choice_index(
        settings.single_click_action,
        &SINGLE_CLICK_CHOICES,
    ));
    controls.set_control_double_click_choice(choice_index(
        settings.double_click_action,
        &DOUBLE_CLICK_CHOICES,
    ));
    controls.set_control_right_click_choice(choice_index(
        settings.right_click_action,
        &RIGHT_CLICK_CHOICES,
    ));
    controls.set_control_middle_click_choice(settings.middle_click_action.index());
    controls.set_control_accepts_first_mouse(settings.accepts_first_mouse);
    controls.set_control_vertical_scroll_index(settings.vertical_scroll_action.index());
    controls.set_control_horizontal_scroll_index(settings.horizontal_scroll_action.index());
    controls.set_control_disable_play_slider_scrolling(settings.disable_play_slider_scrolling);
    controls.set_control_disable_volume_slider_scrolling(settings.disable_volume_slider_scrolling);
    controls.set_control_seek_type_index(settings.seek_type.index());
    controls.set_control_relative_seek_amount(i32::from(settings.relative_seek_amount));
    controls.set_control_volume_sensitivity(i32::from(settings.volume_sensitivity));
    controls.set_control_speed_sensitivity(i32::from(settings.speed_sensitivity));
}

pub(crate) fn current_window(window: &PreferencesWindow) -> Result<Settings, String> {
    let controls = window.global::<ControlSettingsState>();
    let settings = Settings {
        pinch_action: PinchAction::from_index(controls.get_control_pinch_index())
            .ok_or_else(|| "Invalid pinch action".to_owned())?,
        force_touch_action: choice(
            controls.get_control_force_touch_choice(),
            &FORCE_TOUCH_CHOICES,
            "Force Touch",
        )?,
        single_click_action: choice(
            controls.get_control_single_click_choice(),
            &SINGLE_CLICK_CHOICES,
            "single-click",
        )?,
        double_click_action: choice(
            controls.get_control_double_click_choice(),
            &DOUBLE_CLICK_CHOICES,
            "double-click",
        )?,
        right_click_action: choice(
            controls.get_control_right_click_choice(),
            &RIGHT_CLICK_CHOICES,
            "right-click",
        )?,
        middle_click_action: MouseAction::from_index(controls.get_control_middle_click_choice())
            .ok_or_else(|| "Invalid middle-click action".to_owned())?,
        accepts_first_mouse: controls.get_control_accepts_first_mouse(),
        vertical_scroll_action: ScrollAction::from_index(
            controls.get_control_vertical_scroll_index(),
        )
        .ok_or_else(|| "Invalid vertical-scroll action".to_owned())?,
        horizontal_scroll_action: ScrollAction::from_index(
            controls.get_control_horizontal_scroll_index(),
        )
        .ok_or_else(|| "Invalid horizontal-scroll action".to_owned())?,
        disable_play_slider_scrolling: controls.get_control_disable_play_slider_scrolling(),
        disable_volume_slider_scrolling: controls.get_control_disable_volume_slider_scrolling(),
        seek_type: SeekType::from_index(controls.get_control_seek_type_index())
            .ok_or_else(|| "Invalid seek type".to_owned())?,
        relative_seek_amount: u8::try_from(controls.get_control_relative_seek_amount())
            .map_err(|_| "Invalid relative seek amount")?,
        volume_sensitivity: u8::try_from(controls.get_control_volume_sensitivity())
            .map_err(|_| "Invalid volume sensitivity")?,
        speed_sensitivity: u8::try_from(controls.get_control_speed_sensitivity())
            .map_err(|_| "Invalid speed sensitivity")?,
    };
    settings.validate().map_err(|error| error.to_string())?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_choices_match_iina_available_tags() {
        assert_eq!(choice_index(MouseAction::Pause, &SINGLE_CLICK_CHOICES), 1);
        assert_eq!(choice_index(MouseAction::HideOsc, &RIGHT_CLICK_CHOICES), 2);
        assert_eq!(
            DOUBLE_CLICK_CHOICES.map(MouseAction::index),
            [0, 1, 2, 4, 5, 6]
        );
        for action in DOUBLE_CLICK_CHOICES {
            assert_eq!(
                choice(
                    choice_index(action, &DOUBLE_CLICK_CHOICES),
                    &DOUBLE_CLICK_CHOICES,
                    "double-click"
                )
                .unwrap(),
                action
            );
        }
        assert_eq!(
            choice(3, &FORCE_TOUCH_CHOICES, "Force Touch").unwrap(),
            MouseAction::HideOsc
        );
    }
}
