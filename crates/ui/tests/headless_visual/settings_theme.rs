use super::OffscreenPlatform;
use i_slint_core::{items::ColorScheme, window::WindowInner};
use riina_ui::{PreferencesWindow, UtilitySettingsState};
use slint::{ComponentHandle, PhysicalSize, Rgba8Pixel, SharedPixelBuffer, Window};
use std::error::Error;

fn snapshot(window: &Window) -> Result<SharedPixelBuffer<Rgba8Pixel>, slint::PlatformError> {
    slint::platform::update_timers_and_animations();
    window.take_snapshot()
}

fn rgb_at(frame: &SharedPixelBuffer<Rgba8Pixel>, x: usize, y: usize) -> [u8; 3] {
    let pixel = frame.as_slice()[y * frame.width() as usize + x];
    [pixel.r, pixel.g, pixel.b]
}

#[test]
fn desktop_appearance_recolors_settings_in_place() -> Result<(), Box<dyn Error>> {
    slint::platform::set_platform(Box::new(OffscreenPlatform::default()))?;
    let settings = PreferencesWindow::new()?;
    settings.set_disable_animations(true);
    settings.invoke_set_desktop_dark(false);
    settings.window().set_size(PhysicalSize::new(750, 670));
    settings.show()?;
    let independent = PreferencesWindow::new()?;
    let toolkit_context = WindowInner::from_pub(independent.window()).context();
    // A native theme event on another window can update the shared toolkit context.
    toolkit_context.set_color_scheme(ColorScheme::Dark);
    assert!(!settings.get_dark_appearance());
    assert!(!independent.get_dark_appearance());
    let light = snapshot(settings.window())?;
    for (x, y) in [(2, 45), (747, 4)] {
        assert!(
            rgb_at(&light, x, y)
                .into_iter()
                .all(|channel| channel > 230)
        );
    }

    settings.invoke_set_desktop_dark(true);
    toolkit_context.set_color_scheme(ColorScheme::Light);
    assert!(settings.get_dark_appearance());
    assert!(!independent.get_dark_appearance());
    // The Appearance control edits playback preferences.
    settings.set_appearance_index(1);
    let dark_general = snapshot(settings.window())?;
    assert!(
        (60..80).any(|y| {
            (15..35).any(|x| {
                rgb_at(&dark_general, x, y)
                    .into_iter()
                    .all(|channel| channel > 160)
            })
        }),
        "General's icon should be visible inside its dark navigation row"
    );

    for pane in 0..11 {
        settings.set_selected_pane(pane);
        let frame = snapshot(settings.window())?;
        let (pixels, remainder) = frame.as_bytes().as_chunks::<4>();
        assert!(remainder.is_empty());
        let bright = pixels
            .iter()
            .filter(|pixel| pixel[..3].iter().all(|channel| *channel >= 210))
            .count();
        assert!(
            bright < pixels.len() / 10,
            "pane {pane} contains too much light surface in dark appearance"
        );
        assert!(
            rgb_at(&frame, 2, 45)
                .into_iter()
                .all(|channel| channel < 80),
            "pane {pane} has a light sidebar"
        );
    }

    let utility = settings.global::<UtilitySettingsState>();
    utility.set_utilities_default_app_sheet_open(true);
    let dark_sheet = snapshot(settings.window())?;
    assert!(
        rgb_at(&dark_sheet, 570, 390)
            .into_iter()
            .all(|channel| channel < 80)
    );

    settings.invoke_set_desktop_dark(false);
    let light_sheet = snapshot(settings.window())?;
    assert!(
        rgb_at(&light_sheet, 570, 390)
            .into_iter()
            .all(|channel| channel > 220)
    );
    assert!(!settings.get_dark_appearance());
    assert!(utility.get_utilities_default_app_sheet_open());
    assert_eq!(settings.get_selected_pane(), 10);
    assert_eq!(settings.get_appearance_index(), 1);
    settings.hide()?;
    Ok(())
}
