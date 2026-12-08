//! The numeric UI positions of enums shown in pop-up menus and segmented
//! controls. Settings and menus store these positions, so they must not move.
use crate::{
    ActionAfterLaunch, DefaultRepeatMode, ThemeMaterial,
    control_preferences::{MouseAction, PinchAction, ScrollAction, SeekType},
    hdr_preferences::Algorithm,
    osc_preferences::{ArrowAction, TimePrecision},
    pip_preferences::WindowBehavior,
    subtitle_controls::{AutoLoadMode, BorderStyle},
    window_resize::{ManualSizeCommand, ResizeOption, ResizeTiming},
};

macro_rules! assert_positions {
    ($name:ident: $($variant:ident),+ $(,)?) => {{
        let order = [$($name::$variant),+];
        for (position, variant) in order.into_iter().enumerate() {
            let index = i32::try_from(position).unwrap();
            assert_eq!(variant.index(), index, "{}::{variant:?}", stringify!($name));
            assert_eq!($name::from_index(index), Some(variant), "{} {index}", stringify!($name));
        }
        assert_eq!($name::from_index(-1), None, "{} -1", stringify!($name));
        let past = i32::try_from(order.len()).unwrap();
        assert_eq!($name::from_index(past), None, "{} {past}", stringify!($name));
    }};
}

#[test]
fn menu_positions_keep_their_stored_values() {
    assert_positions!(MouseAction: None, Fullscreen, Pause, HideOsc, PictureInPicture, AbLoop, ResetSpeed);
    assert_positions!(ScrollAction: Volume, Seek, None, PlaybackSpeed);
    assert_positions!(PinchAction: AdjustWindowSize, Fullscreen, None);
    assert_positions!(SeekType: Keyframe, Exact, Auto);
    assert_positions!(Algorithm: Auto, Clip, Mobius, Reinhard, Hable, Bt2390, Gamma, Linear);
    assert_positions!(DefaultRepeatMode: Playlist, File);
    assert_positions!(ArrowAction: Speed, Playlist, Seek);
    assert_positions!(TimePrecision: Seconds, Tenths, Hundredths, Milliseconds);
    assert_positions!(WindowBehavior: DoNothing, Hide, Minimize);
    assert_positions!(ActionAfterLaunch: WelcomeWindow, OpenPanel, None);
    assert_positions!(ThemeMaterial: Dark, Light, System);
    assert_positions!(AutoLoadMode: Disabled, Filename, Intelligent);
    assert_positions!(BorderStyle: OutlineAndShadow, OpaqueBox, BackgroundBox);
    assert_positions!(ResizeOption: FitScreen, VideoSize05, VideoSize10, VideoSize15, VideoSize20);
    assert_positions!(ResizeTiming: Always, WhenOpenedManually, Never);
}

#[test]
fn manual_size_commands_keep_their_menu_tags() {
    let order = [
        ManualSizeCommand::Half,
        ManualSizeCommand::Normal,
        ManualSizeCommand::Double,
        ManualSizeCommand::FitScreen,
        ManualSizeCommand::Bigger,
        ManualSizeCommand::Smaller,
    ];
    for (position, command) in order.into_iter().enumerate() {
        let index = i32::try_from(position).unwrap();
        assert_eq!(ManualSizeCommand::from_index(index), Some(command));
    }
    assert_eq!(ManualSizeCommand::from_index(-1), None);
    assert_eq!(ManualSizeCommand::from_index(6), None);
}
