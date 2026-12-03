use super::OffscreenPlatform;
use riina_ui::{PlayerAppearance, PlayerPreferences, PlayerRenderedVideo, PlayerSidebarState};
use slint::{ComponentHandle, Image, PhysicalSize, Rgb8Pixel, SharedPixelBuffer};
use std::error::Error;

#[test]
fn shared_dark_sidebar_retains_flat_video_luminance_with_and_without_blur()
-> Result<(), Box<dyn Error>> {
    slint::platform::set_platform(Box::new(OffscreenPlatform::default()))?;
    let player = riina_ui::PlayerWindow::new()?;
    let window = player.window();
    window.set_size(PhysicalSize::new(720, 440));
    player.set_native_video(false);
    player.set_engine_ready(true);
    player.set_loaded(true);
    player
        .global::<PlayerPreferences>()
        .set_disable_animations(true);
    player.global::<PlayerSidebarState>().set_sidebar(5);
    player.show()?;

    let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(
        player.get_render_width() as u32,
        player.get_render_height() as u32,
    );
    buffer.make_mut_slice().fill(Rgb8Pixel::new(52, 199, 89));
    let video = player.global::<PlayerRenderedVideo>();
    let frame = Image::from_rgb8(buffer);
    video.set_video_frame(frame.clone());
    video.set_video_blurred_frame(frame);

    let sidebar_pixel = || -> Result<[u8; 3], Box<dyn Error>> {
        slint::platform::update_timers_and_animations();
        let frame = window.take_snapshot()?;
        // The pane's bottom-right gutter is outside the cards and text.
        let pixel = frame.as_slice()[420 * frame.width() as usize + 714];
        Ok([pixel.r, pixel.g, pixel.b])
    };

    for ready in [true, false] {
        video.set_video_material_sample_ready(ready);
        if !ready {
            video.set_video_blurred_frame(Image::default());
        }
        let pixel = sidebar_pixel()?;
        // 52% linear luminance on the normalized REF-24 backdrop.
        assert!(
            pixel
                .into_iter()
                .zip([43, 148, 69])
                .all(|(actual, target)| actual.abs_diff(target) <= 2),
            "unexpected dark sidebar color {pixel:?} with sample-ready={ready}"
        );
    }

    player
        .global::<PlayerAppearance>()
        .set_system_materials_enabled(false);
    assert_eq!(sidebar_pixel()?, [21, 21, 25]);
    player.hide()?;
    Ok(())
}
