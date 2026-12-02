use super::OffscreenPlatform;
use riina_ui::{
    PlayerAppearance, PlayerRenderedVideo, PlayerWindow, PlaylistPluginPopupState,
    PlaylistPopupBounds, PlaylistPopupPanel, PlaylistPopupRow,
};
use slint::{
    ComponentHandle, Image, ModelRc, PhysicalSize, Rgb8Pixel, SharedPixelBuffer, VecModel,
};
use std::error::Error;

#[test]
fn application_menu_blends_video_and_retains_solid_selection_in_both_themes()
-> Result<(), Box<dyn Error>> {
    slint::platform::set_platform(Box::new(OffscreenPlatform::default()))?;
    let player = PlayerWindow::new()?;
    player.set_native_video(false);
    player.set_loaded(true);
    let window = player.window();
    window.set_size(PhysicalSize::new(720, 440));
    player.show()?;
    slint::platform::update_timers_and_animations();

    let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(
        player.get_render_width() as u32,
        player.get_render_height() as u32,
    );
    buffer.make_mut_slice().fill(Rgb8Pixel::new(32, 64, 192));
    let video = player.global::<PlayerRenderedVideo>();
    video.set_video_frame(Image::from_rgb8(buffer.clone()));
    buffer.make_mut_slice().fill(Rgb8Pixel::new(32, 192, 64));
    video.set_video_blurred_frame(Image::from_rgb8(buffer));
    video.set_video_material_sample_ready(true);

    let popup = player.global::<PlaylistPluginPopupState>();
    let viewport = player.invoke_playlist_popup_bounds();
    let x = viewport.x + 70.0;
    let y = viewport.y + 76.0;
    let rows = ModelRc::new(VecModel::from(vec![
        PlaylistPopupRow {
            title: "Video".into(),
            height: 24.0,
            enabled: true,
            highlighted: true,
            ..Default::default()
        },
        PlaylistPopupRow {
            title: "Rotation".into(),
            height: 24.0,
            enabled: true,
            ..Default::default()
        },
    ]));
    popup.set_panels(ModelRc::new(VecModel::from(vec![PlaylistPopupPanel {
        bounds: PlaylistPopupBounds {
            x,
            y,
            width: 200.0,
            height: 56.0,
        },
        content_height: 48.0,
        rows,
        ..Default::default()
    }])));
    popup.set_shown(true);
    popup.set_player_menu(true);

    let menu_pixels = || -> Result<([u8; 3], [u8; 3]), Box<dyn Error>> {
        slint::platform::update_timers_and_animations();
        let image = window.take_snapshot()?;
        let pixel = |offset: usize| {
            let rgba = &image.as_slice()
                [((y as usize + offset) * image.width() as usize) + x as usize + 150];
            [rgba.r, rgba.g, rgba.b]
        };
        Ok((pixel(12), pixel(36)))
    };

    let appearance = player.global::<PlayerAppearance>();
    for (dark, fallback) in [(false, [248, 248, 250]), (true, [41, 41, 46])] {
        appearance.set_dark_theme(dark);
        appearance.set_system_materials_enabled(true);
        assert!(player.get_player_menu_uses_video_material());
        let (selection, material) = menu_pixels()?;
        assert_eq!(selection, [49, 109, 231]);
        assert!(
            i16::from(material[1]) - i16::from(material[0].max(material[2])) > 25,
            "{material:?}"
        );

        video.set_video_material_sample_ready(false);
        let (unblurred_selection, unblurred) = menu_pixels()?;
        assert_eq!(unblurred_selection, selection);
        assert!(
            i16::from(unblurred[2]) - i16::from(unblurred[0].max(unblurred[1])) > 25,
            "{unblurred:?}"
        );
        video.set_video_material_sample_ready(true);

        appearance.set_system_materials_enabled(false);
        assert!(!player.get_player_menu_uses_video_material());
        assert_eq!(menu_pixels()?, (selection, fallback));
    }

    appearance.set_system_materials_enabled(true);
    popup.set_player_menu(false);
    assert!(!player.get_player_menu_uses_video_material());
    let (context_selection, context_background) = menu_pixels()?;
    assert_ne!(context_selection, [49, 109, 231]);
    assert_eq!(context_background, [41, 41, 46]);
    player.hide()?;
    Ok(())
}
