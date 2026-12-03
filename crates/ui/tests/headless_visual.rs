//! Pixel regressions for the generated components with a headless software renderer.
#![cfg(target_os = "windows")]

#[path = "headless_visual/player_menu.rs"]
mod player_menu;

#[path = "headless_visual/player_sidebar.rs"]
mod player_sidebar;

#[path = "headless_visual/settings_theme.rs"]
mod settings_theme;

use i_slint_renderer_software::{MinimalSoftwareWindow, RepaintBufferType};
use riina_ui::{
    CaptionText, CatalogRow, LiveTextRegion, PlaybackHistoryWindow, PlayerWindow,
    PreferencesSearchResult, PreferencesWindow, WelcomeWindow, bind_caption_text,
    layout_settings_search_results,
};
use slint::{
    ComponentHandle, Image, LogicalPosition, PhysicalSize, PlatformError, Rgb8Pixel,
    SharedPixelBuffer, Window,
    platform::{Platform, WindowAdapter, WindowEvent},
};
use std::{cell::Cell, error::Error, path::PathBuf, rc::Rc, time::Duration};

#[derive(Default)]
struct OffscreenPlatform {
    time: Rc<Cell<Duration>>,
}

impl Platform for OffscreenPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }

    fn duration_since_start(&self) -> Duration {
        self.time.get()
    }
}

struct Baselines {
    directory: PathBuf,
    update: bool,
    mismatch_directory: Option<PathBuf>,
    differences: Vec<String>,
}

impl Baselines {
    fn windows() -> Result<Self, Box<dyn Error>> {
        let directory = riina_test_support::workspace_root()?.join("tests/visual/headless/windows");
        let update =
            std::env::var_os("RIINA_UPDATE_HEADLESS_BASELINES").is_some_and(|value| value == "1");
        if update {
            std::fs::create_dir_all(&directory)?;
        }
        let mismatch_directory = std::env::var_os("RIINA_HEADLESS_MISMATCH_DIR").map(PathBuf::from);
        Ok(Self {
            directory,
            update,
            mismatch_directory,
            differences: Vec::new(),
        })
    }

    fn verify(
        &mut self,
        name: &str,
        window: &Window,
        size: PhysicalSize,
    ) -> Result<(), Box<dyn Error>> {
        window.set_size(size);
        slint::platform::update_timers_and_animations();
        let snapshot = window.take_snapshot()?;
        let path = self.directory.join(format!("{name}.png"));
        assert_eq!(
            (snapshot.width(), snapshot.height()),
            (size.width, size.height),
            "{name}"
        );
        let actual = snapshot.as_bytes();
        let (pixels, remainder) = actual.as_chunks::<4>();
        assert!(remainder.is_empty());
        assert!(
            pixels.iter().any(|pixel| pixel != &pixels[0]),
            "{name} rendered a uniform frame"
        );
        if self.update {
            image::save_buffer(
                &path,
                actual,
                size.width,
                size.height,
                image::ColorType::Rgba8,
            )?;
        } else {
            let comparison = match image::open(&path) {
                Ok(expected) => {
                    let expected = expected.into_rgba8();
                    if expected.dimensions() == (size.width, size.height) {
                        let (expected_pixels, _) = expected.as_raw().as_chunks::<4>();
                        let changed = expected_pixels
                            .iter()
                            .zip(pixels)
                            .filter(|(expected, actual)| expected != actual)
                            .count();
                        (changed != 0).then(|| format!("{changed} changed pixels"))
                    } else {
                        Some(format!(
                            "baseline is {} × {}, rendered {} × {}",
                            expected.width(),
                            expected.height(),
                            size.width,
                            size.height
                        ))
                    }
                }
                Err(error) => Some(format!("could not open baseline: {error}")),
            };
            if let Some(detail) = comparison {
                self.differences
                    .push(format!("{name}: {detail} ({})", path.display()));
                if let Some(directory) = &self.mismatch_directory {
                    std::fs::create_dir_all(directory)?;
                    image::save_buffer(
                        directory.join(format!("{name}.png")),
                        actual,
                        size.width,
                        size.height,
                        image::ColorType::Rgba8,
                    )?;
                }
            }
        }
        Ok(())
    }
    fn finish(self) {
        assert!(
            self.differences.is_empty(),
            "Visual baseline differences:\n{}",
            self.differences.join("\n")
        );
    }
}

#[derive(Clone, Copy)]
enum PlaybackState {
    Stopped,
    Playing,
    Paused,
}

#[derive(Clone, Copy)]
enum Layout {
    Standard,
    Compact,
    Docked,
    Music { chapters: bool },
    MusicResting,
    MusicVolume,
}

fn player(
    state: PlaybackState,
    dark: bool,
    sidebars: (i32, i32),
    layout: Layout,
) -> Result<PlayerWindow, PlatformError> {
    let window = PlayerWindow::new()?;
    bind_caption_text(&window);
    riina_ui::bind_playlist_viewports(&window);
    window
        .global::<riina_ui::PlayerAppearance>()
        .set_platform_windows(true);
    window.set_native_video(false);
    window
        .global::<riina_ui::PlayerPreferences>()
        .set_disable_animations(true);
    window
        .global::<riina_ui::PlayerAppearance>()
        .set_dark_theme(dark);
    window.set_engine_ready(true);
    window
        .global::<riina_ui::PlayerControlsState>()
        .set_controls_visible(true);
    window.set_loaded(!matches!(state, PlaybackState::Stopped));
    window.set_paused(!matches!(state, PlaybackState::Playing));
    window
        .global::<riina_ui::PlayerAppearance>()
        .set_compact_ui(matches!(layout, Layout::Compact));
    window
        .global::<riina_ui::PlayerLayoutState>()
        .set_docked_controls(matches!(layout, Layout::Docked));
    if matches!(layout, Layout::Docked) {
        window
            .global::<riina_ui::PlayerLayoutState>()
            .set_edge_to_edge_video(false);
        window
            .global::<riina_ui::PlayerLayoutState>()
            .set_osc_position(2);
    }
    if let Layout::Music { chapters } = layout {
        let music = window.global::<riina_ui::PlayerMusicModeState>();
        music.set_music_mode(true);
        music.set_music_mode_is_audio(true);
        music.set_music_mode_show_playlist(true);
        music.set_music_mode_artwork_height(90.0);
        if chapters {
            window
                .global::<riina_ui::PlayerSidebarState>()
                .set_remembered_playlist_pane(3);
        }
    }
    if matches!(layout, Layout::MusicResting | Layout::MusicVolume) {
        let music = window.global::<riina_ui::PlayerMusicModeState>();
        music.set_music_mode(true);
        music.set_music_mode_is_audio(true);
        let controls = window.global::<riina_ui::PlayerControlsState>();
        controls.set_controls_visible(false);
        controls.set_controls_rendered(false);
        if matches!(layout, Layout::MusicVolume) {
            music.set_music_mode_show_album_art(false);
            music.set_music_mode_volume_panel(riina_ui::MusicModeVolumePanel::Manual);
            window
                .global::<riina_ui::PlaybackAudioState>()
                .set_volume(75.0);
        }
    }
    window
        .global::<riina_ui::PlayerSidebarState>()
        .set_sidebar(sidebars.0);
    window
        .global::<riina_ui::PlayerSidebarState>()
        .set_leading_sidebar(sidebars.1);

    if window.get_loaded() {
        window.set_media_title("Headless test clip".into());
        window
            .global::<riina_ui::PlaybackTimelineState>()
            .set_position(18.0);
        window
            .global::<riina_ui::PlaybackTimelineState>()
            .set_duration(72.0);
        window
            .global::<riina_ui::PlaybackTimelineState>()
            .set_position_label("0:18".into());
        window
            .global::<riina_ui::PlaybackTimelineState>()
            .set_duration_label("1:12".into());
        window
            .global::<riina_ui::PlaybackAudioState>()
            .set_has_active_audio_track(true);
        window
            .global::<riina_ui::PlaybackTimelineState>()
            .set_seekable(true);
        window.set_status("".into());
        window
            .global::<riina_ui::PlaybackAudioState>()
            .set_audio_tracks(catalog(&["Stereo", "Commentary"]));
        window
            .global::<riina_ui::PlaybackVideoState>()
            .set_video_tracks(catalog(&["Video track"]));
        window
            .global::<riina_ui::PlaybackSubtitleState>()
            .set_subtitle_tracks(catalog(&["English", "French"]));
        window
            .global::<riina_ui::PlayerCatalogState>()
            .set_playlist(catalog(&["Headless test clip", "Next clip", "Final clip"]));
        let chapters = [
            ("Opening", "00:00 → 00:25"),
            ("Middle", "00:25 → 00:51"),
            ("Credits", "00:51 → End"),
        ];
        window
            .global::<riina_ui::PlayerCatalogState>()
            .set_chapters(slint::ModelRc::new(slint::VecModel::from(
                chapters
                    .into_iter()
                    .enumerate()
                    .map(|(index, (title, range))| CatalogRow {
                        token: index.to_string().into(),
                        label: title.into(),
                        detail: range.into(),
                        selected: index == 0,
                        ..Default::default()
                    })
                    .collect::<Vec<_>>(),
            )));
        window
            .global::<riina_ui::PlayerRenderedVideo>()
            .set_video_frame(test_picture());
    }
    window.show()?;
    Ok(window)
}

fn catalog(labels: &[&str]) -> slint::ModelRc<CatalogRow> {
    slint::ModelRc::new(slint::VecModel::from(
        labels
            .iter()
            .enumerate()
            .map(|(index, label)| CatalogRow {
                token: (index + 1).to_string().into(),
                label: (*label).into(),
                selected: index == 0,
                playing: index == 0,
                ..Default::default()
            })
            .collect::<Vec<_>>(),
    ))
}

fn test_picture() -> Image {
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(48, 27);
    for (i, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let x = (i % 48) as u8;
        let y = (i / 48) as u8;
        *pixel = Rgb8Pixel::new(35 + 3 * x, 52 + 5 * y, 113);
    }
    Image::from_rgb8(pixels)
}

#[test]
fn player_and_settings_match_their_pixels() -> Result<(), Box<dyn Error>> {
    slint::platform::set_platform(Box::new(OffscreenPlatform::default()))?;
    let mut baselines = Baselines::windows()?;
    player_frames(&mut baselines)?;
    player_overlay_frames(&mut baselines)?;
    timeline_preview_paints_outside_control_strips()?;
    playback_feedback_fits_between_sidebars()?;
    settings_frames(&mut baselines)?;
    settings_overlay_frames(&mut baselines)?;
    baselines.finish();
    Ok(())
}

#[test]
fn narrow_media_captions_keep_both_ends_and_whole_graphemes() -> Result<(), Box<dyn Error>> {
    slint::platform::set_platform(Box::new(OffscreenPlatform::default()))?;
    let player = player(PlaybackState::Paused, true, (0, 0), Layout::Standard)?;
    let welcome = WelcomeWindow::new()?;
    let history = PlaybackHistoryWindow::new()?;
    bind_caption_text(&welcome);
    bind_caption_text(&history);
    welcome.show()?;
    history.show()?;
    let caption = "First 👩🏽‍🚀 chapter with wide WWW glyphs and Cafe\u{301} Finale";
    for captions in [
        player.global::<CaptionText>(),
        welcome.global::<CaptionText>(),
        history.global::<CaptionText>(),
    ] {
        check_caption_fitting(&captions, caption)?;
    }
    Ok(())
}

fn check_caption_fitting(captions: &CaptionText<'_>, caption: &str) -> Result<(), Box<dyn Error>> {
    let fit = |text: &str, width| captions.invoke_fit(text.into(), width, 12., 400);
    assert_eq!(fit(caption, 1000.).as_str(), caption);
    assert!(fit(caption, 1.).is_empty());
    for width in [95., 127., 180., 240.] {
        let shortened = fit(caption, width);
        let (prefix, suffix) = shortened
            .split_once('…')
            .ok_or("caption should be shortened")?;
        assert!(prefix.starts_with("First"));
        assert!(suffix.ends_with("Finale"));
        assert!(caption.starts_with(prefix) && caption.ends_with(suffix));
        assert!(
            !prefix.ends_with(['👩', '🏽', '\u{200d}']) && !suffix.starts_with('\u{301}'),
            "must keep whole graphemes: {shortened}"
        );
        assert_eq!(fit(&shortened, width), shortened);
    }
    Ok(())
}

#[test]
fn macos_display_policy_makes_playback_surfaces_opaque() -> Result<(), Box<dyn Error>> {
    slint::platform::set_platform(Box::new(OffscreenPlatform::default()))?;
    let player = player(PlaybackState::Paused, true, (0, 0), Layout::Standard)?;
    let appearance = player.global::<riina_ui::PlayerAppearance>();
    appearance.set_platform_windows(false);
    appearance.set_platform_macos(true);

    let osd = player.global::<riina_ui::PlayerOsdState>();
    osd.set_screenshot_preview_visible(true);
    osd.set_screenshot_preview_width(130.0);
    osd.set_screenshot_preview_height(62.0);
    let window = player.window();
    let width = 960;
    window.set_size(PhysicalSize::new(width, 540));

    let material_choices = || {
        (
            appearance.get_active_liquid_glass_osc(),
            appearance.get_active_liquid_glass_sidebar(),
            appearance.get_active_liquid_glass_osd(),
        )
    };
    let preview_background = || -> Result<[u8; 3], PlatformError> {
        slint::platform::update_timers_and_animations();
        let snapshot = window.take_snapshot()?;
        // Sample the preview margin beside the image and below the heading.
        let offset = ((112 * width + 20) * 4) as usize;
        Ok(snapshot.as_bytes()[offset..offset + 3].try_into().unwrap())
    };

    assert_eq!(material_choices(), (true, true, true));
    let translucent = preview_background()?;
    appearance.set_system_materials_enabled(false);
    assert_eq!(material_choices(), (false, false, false));
    assert_eq!(preview_background()?, [24, 24, 24]);
    assert_ne!(translucent, [24, 24, 24]);

    appearance.set_liquid_glass_sidebar(false);
    appearance.set_system_materials_enabled(true);
    assert_eq!(material_choices(), (true, false, true));
    assert_eq!(preview_background()?, translucent);
    Ok(())
}

#[test]
fn music_metadata_finishes_a_pass_and_replays_on_activation() -> Result<(), Box<dyn Error>> {
    let time = Rc::new(Cell::new(Duration::ZERO));
    slint::platform::set_platform(Box::new(OffscreenPlatform { time: time.clone() }))?;
    let player = player(PlaybackState::Paused, true, (0, 0), Layout::MusicResting)?;
    player
        .global::<riina_ui::PlayerPreferences>()
        .set_disable_animations(false);
    let music = player.global::<riina_ui::PlayerMusicModeState>();
    music.set_music_mode_show_album_art(false);
    music.set_music_title("A long recording title that must scroll beyond the player width".into());
    music.set_music_artist("An overflowing artist name followed by the rest of the credits".into());
    let window = player.window();
    let width = 300;
    window.set_size(PhysicalSize::new(width, 72));
    slint::platform::update_timers_and_animations();

    let rows = || -> Result<Vec<u8>, PlatformError> {
        let snapshot = window.take_snapshot()?;
        let stride = width as usize * 4;
        Ok(snapshot.as_bytes()[7 * stride..44 * stride].to_vec())
    };
    let advance = |ticks| {
        for _ in 0..ticks {
            time.set(time.get() + Duration::from_millis(30));
            slint::platform::update_timers_and_animations();
        }
    };
    let start = rows()?;
    advance(6);
    assert_eq!(rows()?, start, "show the beginning before scrolling");
    advance(30);
    assert_ne!(
        rows()?,
        start,
        "long metadata scrolls in the compact player"
    );
    window.dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(150.0, 30.0),
    });
    advance(8);
    window.dispatch_event(WindowEvent::PointerExited);
    advance(7);
    assert_ne!(rows()?, start, "revealing metadata keeps its current pass");
    advance(800);
    assert_eq!(rows()?, start, "completion restores the beginning");
    advance(30);
    assert_eq!(rows()?, start, "a completed pass does not loop");

    player.invoke_player_activated();
    advance(6);
    assert_eq!(rows()?, start, "activation preserves the initial pause");
    advance(30);
    assert_ne!(rows()?, start, "activation starts another pass");

    player
        .global::<riina_ui::PlayerAppearance>()
        .set_system_reduce_motion(true);
    advance(30);
    assert_eq!(rows()?, start, "reduced motion returns to stationary text");
    Ok(())
}

fn hover_timeline(
    window: &PlayerWindow,
    size: PhysicalSize,
    fraction: f32,
) -> Result<usize, Box<dyn Error>> {
    let hovered = Rc::new(Cell::new(false));
    let observed = hovered.clone();
    window
        .global::<riina_ui::PlayerControlActions>()
        .on_timeline_hovered(move |time| observed.set(time >= 0.0));
    (0..size.height as usize)
        .step_by(3)
        .find(|y| {
            window.window().dispatch_event(WindowEvent::PointerMoved {
                position: LogicalPosition::new(size.width as f32 * fraction, *y as f32),
            });
            slint::platform::update_timers_and_animations();
            hovered.get()
        })
        .ok_or_else(|| "The preview pixel test could not hover the timeline".into())
}

fn timeline_preview_paints_outside_control_strips() -> Result<(), Box<dyn Error>> {
    let thumbnail_color = Rgb8Pixel::new(251, 37, 181);
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(32, 18);
    pixels.make_mut_slice().fill(thumbnail_color);
    let thumbnail = Image::from_rgb8(pixels);

    for music in [false, true] {
        let window = player(PlaybackState::Paused, true, (0, 0), Layout::Standard)?;
        let size = if music {
            window
                .global::<riina_ui::PlayerMusicModeState>()
                .set_music_mode(true);
            PhysicalSize::new(300, 390)
        } else {
            let layout = window.global::<riina_ui::PlayerLayoutState>();
            layout.set_control_bar_position_horizontal(0.5);
            layout.set_control_bar_position_vertical(0.67);
            PhysicalSize::new(800, 480)
        };
        let timeline = window.global::<riina_ui::PlaybackTimelineState>();
        timeline.set_timeline_preview_label("0:25".into());
        timeline.set_timeline_preview_chapter("Opening".into());
        timeline.set_thumbnail_preview_width(240.0);
        timeline.set_timeline_thumbnail_image(thumbnail.clone());
        window.window().set_size(size);
        slint::platform::update_timers_and_animations();
        let cursor_y = hover_timeline(&window, size, 0.5)?;

        let snapshot = window.window().take_snapshot()?;
        let (pixels, _) = snapshot.as_bytes().as_chunks::<4>();
        let video_rows = if music {
            0..300
        } else {
            cursor_y + 40..size.height as usize
        };
        let painted = pixels
            .chunks_exact(size.width as usize)
            .enumerate()
            .filter(|(row, _)| video_rows.contains(row))
            .flat_map(|(_, row)| row)
            .filter(|pixel| pixel[0] > 225 && pixel[1] < 70 && pixel[2] > 155)
            .count();
        assert!(
            painted > 2_000,
            "truncated preview with Music Mode={music}: {painted} pixels"
        );
        window.hide()?;
    }

    let narrow = player(PlaybackState::Paused, true, (0, 0), Layout::Standard)?;
    let size = PhysicalSize::new(320, 200);
    let timeline = narrow.global::<riina_ui::PlaybackTimelineState>();
    timeline.set_timeline_preview_label("0:25".into());
    timeline.set_thumbnail_preview_width(120.0);
    timeline.set_timeline_thumbnail_image(thumbnail);
    narrow.window().set_size(size);
    slint::platform::update_timers_and_animations();
    let base = narrow.window().take_snapshot()?;
    let pointer = 0.73;
    assert!(hover_timeline(&narrow, size, pointer)? > 90);
    let preview = narrow.window().take_snapshot()?;
    narrow.window().dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(0.0, 0.0),
    });
    let osd = narrow.global::<riina_ui::PlayerOsdState>();
    osd.set_video_osd_text("Current Speed: 1.25x".into());
    osd.set_video_osd_visible(true);
    slint::platform::update_timers_and_animations();
    let feedback = narrow.window().take_snapshot()?;
    hover_timeline(&narrow, size, pointer)?;
    let combined = narrow.window().take_snapshot()?;

    let magenta = |index: usize| {
        let pixel = preview.as_slice()[index];
        pixel.r > 225 && pixel.g < 70 && pixel.b > 155
    };
    let changed = |index: usize| base.as_slice()[index] != feedback.as_slice()[index];
    let indices = 0..preview.as_slice().len();
    let mut overlap = indices
        .clone()
        .filter(|&index| magenta(index) && changed(index));
    let bounds = |matches: &dyn Fn(usize) -> bool| {
        let width = size.width as usize;
        indices.clone().filter(|&index| matches(index)).fold(
            [usize::MAX, usize::MAX, 0, 0],
            |[left, top, right, bottom], index| {
                let (x, y) = (index % width, index / width);
                [left.min(x), top.min(y), right.max(x), bottom.max(y)]
            },
        )
    };
    assert!(
        overlap.clone().count() > 100,
        "the card {:?} must cross the thumbnail {:?}",
        bounds(&changed),
        bounds(&magenta),
    );
    assert!(overlap.all(|index| preview.as_slice()[index] == combined.as_slice()[index]));
    narrow.hide()?;
    Ok(())
}

fn playback_feedback_fits_between_sidebars() -> Result<(), Box<dyn Error>> {
    let message = "Subtitle: Unknown captions (subrip)";
    let size = PhysicalSize::new(840, 480);
    for (dark, sidebars, left, right) in [(true, (6, 0), 0, 480), (false, (6, 4), 360, 480)] {
        let player = player(PlaybackState::Paused, dark, sidebars, Layout::Standard)?;
        player.window().set_size(size);
        player
            .global::<riina_ui::PlayerLayoutState>()
            .set_edge_to_edge_video(true);
        slint::platform::update_timers_and_animations();
        let base = player.window().take_snapshot()?;

        let osd = player.global::<riina_ui::PlayerOsdState>();
        osd.set_video_osd_text(message.into());
        osd.set_video_osd_visible(true);
        slint::platform::update_timers_and_animations();
        let feedback = player.window().take_snapshot()?;
        let changed = base
            .as_slice()
            .iter()
            .zip(feedback.as_slice())
            .enumerate()
            .filter(|(_, (before, after))| before != after);
        let mut count = 0;
        for (index, _) in changed {
            let x = index % size.width as usize;
            assert!(
                (left..right).contains(&x),
                "Feedback painted over a sidebar at X={x}"
            );
            count += 1;
        }
        assert!(count > 100, "Feedback disappeared at {size:?}");
        player.hide()?;
    }

    let short = player(PlaybackState::Paused, true, (5, 0), Layout::Standard)?;
    short.window().set_size(PhysicalSize::new(285, 120));
    slint::platform::update_timers_and_animations();
    let base = short.window().take_snapshot()?;
    let osd = short.global::<riina_ui::PlayerOsdState>();
    osd.set_video_osd_text(message.into());
    osd.set_video_osd_visible(true);
    slint::platform::update_timers_and_animations();
    assert!(
        base.as_slice() == short.window().take_snapshot()?.as_slice(),
        "Passive feedback covered controls in the short player"
    );

    osd.set_video_osd_required(true);
    slint::platform::update_timers_and_animations();
    assert!(
        base.as_slice() != short.window().take_snapshot()?.as_slice(),
        "Required feedback disappeared in the short player"
    );
    short.hide()?;
    Ok(())
}

fn player_frames(baselines: &mut Baselines) -> Result<(), Box<dyn Error>> {
    use Layout::{Compact, Docked, Music, MusicResting, MusicVolume, Standard};
    use PlaybackState::{Paused, Playing, Stopped};
    let cases = [
        ("stopped", Stopped, (0, 0), Standard),
        ("playing", Playing, (0, 0), Standard),
        ("paused", Paused, (0, 0), Standard),
        ("audio", Paused, (1, 0), Standard),
        ("subtitles", Paused, (2, 0), Standard),
        ("playlist", Paused, (4, 0), Standard),
        ("chapters", Paused, (3, 0), Standard),
        ("general", Paused, (5, 0), Standard),
        ("video", Paused, (6, 0), Standard),
        ("plugins", Paused, (7, 0), Standard),
        ("paired-sidebars", Paused, (4, 5), Standard),
        ("compact", Paused, (0, 0), Compact),
        ("docked", Playing, (0, 0), Docked),
        ("music", Playing, (0, 0), Music { chapters: false }),
        ("music-chapters", Paused, (0, 0), Music { chapters: true }),
        ("music-resting", Paused, (0, 0), MusicResting),
        ("music-volume", Paused, (0, 0), MusicVolume),
    ];
    for (theme, dark) in [("dark", true), ("light", false)] {
        for (name, state, sidebars, layout) in cases {
            let window = player(state, dark, sidebars, layout)?;
            let size = match layout {
                Music { .. } => {
                    let size = PhysicalSize::new(320, 480);
                    window.window().set_size(size);
                    window.window().dispatch_event(WindowEvent::PointerMoved {
                        position: LogicalPosition::new(12.0, 112.0),
                    });
                    size
                }
                MusicResting => PhysicalSize::new(300, 259),
                MusicVolume => PhysicalSize::new(300, 72),
                _ => PhysicalSize::new(1000, 640),
            };
            baselines.verify(&format!("player-{theme}-{name}"), window.window(), size)?;
            window.hide()?;
        }
    }
    Ok(())
}

fn player_overlay_frames(baselines: &mut Baselines) -> Result<(), Box<dyn Error>> {
    type OverlaySetup = fn(&PlayerWindow);
    let cases: [(&str, OverlaySetup); 6] = [
        ("player-seek-osd", |window| {
            window
                .global::<riina_ui::PlaybackTimelineState>()
                .set_seek_position_label("0:18".into());
            window
                .global::<riina_ui::PlaybackTimelineState>()
                .set_seek_duration_label("1:12".into());
            window
                .global::<riina_ui::PlayerOsdState>()
                .set_seek_osd_visible(true);
        }),
        ("player-playback-osd", |window| {
            window
                .global::<riina_ui::PlayerOsdState>()
                .set_video_osd_text("Volume: 64%".into());
            window
                .global::<riina_ui::PlayerOsdState>()
                .set_video_osd_progress(0.64);
            window
                .global::<riina_ui::PlayerOsdState>()
                .set_video_osd_visible(true);
        }),
        ("player-plugin-osd", |window| {
            let osd = window.global::<riina_ui::PlayerOsdState>();
            osd.set_video_osd_text("Plugin message".into());
            osd.set_video_osd_detail("From plugin Examples & tools".into());
            osd.set_video_osd_visible(true);
        }),
        ("player-fullscreen-info", |window| {
            window.set_fullscreen(true);
            window
                .global::<riina_ui::PlayerPreferences>()
                .set_display_time_and_battery_in_fullscreen(true);
            window
                .global::<riina_ui::PlayerOsdState>()
                .set_fullscreen_info_time("16:45".into());
            window
                .global::<riina_ui::PlayerOsdState>()
                .set_fullscreen_info_battery("82%".into());
            window
                .global::<riina_ui::PlayerOsdState>()
                .set_fullscreen_info_battery_level(82.0);
        }),
        ("player-crop-video", |window| {
            window
                .global::<riina_ui::PlayerCropState>()
                .set_crop_picture_x(24.0);
            window
                .global::<riina_ui::PlayerCropState>()
                .set_crop_picture_y(50.0);
            window
                .global::<riina_ui::PlayerCropState>()
                .set_crop_picture_width(800.0);
            window
                .global::<riina_ui::PlayerCropState>()
                .set_crop_picture_height(450.0);
            window
                .global::<riina_ui::PlayerCropState>()
                .set_crop_editing(true);
        }),
        ("player-live-text", |window| {
            window.set_live_text_enabled(true);
            window.set_live_text_available(true);
            window.set_live_text_frame_paused(true);
            window
                .global::<riina_ui::PlayerRenderedVideo>()
                .set_live_text_regions(slint::ModelRc::new(slint::VecModel::from(vec![
                    LiveTextRegion {
                        text: "Selectable text".into(),
                        x: 0.24,
                        y: 0.32,
                        width: 0.30,
                        height: 0.08,
                    },
                ])));
        }),
    ];
    for (name, setup) in cases {
        let window = player(PlaybackState::Paused, true, (0, 0), Layout::Standard)?;
        window
            .global::<riina_ui::PlayerRenderedVideo>()
            .set_video_blurred_frame(test_picture());
        setup(&window);
        baselines.verify(name, window.window(), PhysicalSize::new(1000, 640))?;
        if name == "player-live-text" {
            live_text_selection_is_visible(window.window())?;
        }
        window.hide()?;
    }
    Ok(())
}

fn live_text_selection_is_visible(window: &Window) -> Result<(), PlatformError> {
    use slint::platform::{Key, PointerEventButton};

    let before = window.take_snapshot()?;
    let position = LogicalPosition::new(390.0, 256.0);
    window.dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    window.dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
    window.dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    window.dispatch_event(WindowEvent::KeyPressed { text: "a".into() });
    window.dispatch_event(WindowEvent::KeyReleased { text: "a".into() });
    window.dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    slint::platform::update_timers_and_animations();
    let selected = window.take_snapshot()?;
    let pixel = ((256 * before.width() + 390) * 4) as usize;
    assert!(
        selected.as_bytes()[pixel + 2] > before.as_bytes()[pixel + 2].saturating_add(24),
        "expected a visible blue selection within the Live Text region"
    );
    Ok(())
}

fn settings_frames(baselines: &mut Baselines) -> Result<(), Box<dyn Error>> {
    // Use the light reference appearance for these saved fixture comparisons.
    let pages = [
        "general",
        "interface",
        "video",
        "audio",
        "subtitles",
        "network",
        "control",
        "keys",
        "advanced",
        "plugins",
        "utilities",
    ];
    for (index, name) in pages.into_iter().enumerate() {
        let window = PreferencesWindow::new()?;
        window.invoke_set_desktop_dark(false);
        window.set_disable_animations(true);
        window.set_selected_pane(index as i32);
        if name == "video" {
            window.set_live_text_available(true);
            window
                .global::<riina_ui::VideoSettingsState>()
                .set_tone_mapping_algorithm_options(
                    window
                        .global::<riina_ui::MediaSettingsText>()
                        .get_tone_mapping_algorithms(),
                );
        }
        if name == "audio" {
            let audio = window.global::<riina_ui::AudioSettingsState>();
            let media = window.global::<riina_ui::MediaSettingsText>();
            audio.set_audio_replay_gain_options(media.get_replay_gain_options());
            audio.set_audio_gapless_options(media.get_gapless_options());
            audio.set_audio_driver_options(slint::ModelRc::new(slint::VecModel::from(vec![
                "System Default".into(),
                "WASAPI".into(),
            ])));
            audio.set_audio_device_options(slint::ModelRc::new(slint::VecModel::from(vec![
                "[Autoselect device] auto".into(),
            ])));
        }
        window.show()?;
        baselines.verify(
            &format!("settings-{name}"),
            window.window(),
            PhysicalSize::new(750, 670),
        )?;
        if name == "video" {
            window.invoke_reveal_video_section(2);
            baselines.verify(
                "settings-video-color",
                window.window(),
                PhysicalSize::new(600, 480),
            )?;
        }
        if name == "network" {
            window.invoke_reveal_network_section(1);
            baselines.verify(
                "settings-network-connection",
                window.window(),
                PhysicalSize::new(600, 480),
            )?;
            window.invoke_reveal_network_section(0);
            baselines.verify(
                "settings-network-cache",
                window.window(),
                PhysicalSize::new(600, 480),
            )?;
            window.invoke_reveal_network_section(2);
            baselines.verify(
                "settings-network-online-videos",
                window.window(),
                PhysicalSize::new(600, 480),
            )?;
        }
        if name == "control" {
            window.window().set_size(PhysicalSize::new(600, 480));
            slint::platform::update_timers_and_animations();
            window.invoke_reveal_control_section(3);
            baselines.verify(
                "settings-control-seek",
                window.window(),
                PhysicalSize::new(600, 480),
            )?;
        }
        if name == "audio" {
            let audio = window.global::<riina_ui::AudioSettingsState>();
            audio.set_audio_spdif_expanded(true);
            baselines.verify(
                "settings-audio-passthrough",
                window.window(),
                PhysicalSize::new(750, 670),
            )?;
            audio.set_audio_spdif_expanded(false);
            window.invoke_reveal_audio_section(1);
            baselines.verify(
                "settings-audio-volume",
                window.window(),
                PhysicalSize::new(750, 670),
            )?;
            window.invoke_reveal_audio_section(2);
            baselines.verify(
                "settings-audio-other",
                window.window(),
                PhysicalSize::new(600, 480),
            )?;
        }
        if name == "subtitles" {
            window
                .global::<riina_ui::SubtitleSettingsState>()
                .set_subtitle_text_advanced_expanded(true);
            window.invoke_reveal_subtitle_section(2);
            baselines.verify(
                "settings-subtitles-style",
                window.window(),
                PhysicalSize::new(750, 670),
            )?;
        }
        window.hide()?;
    }
    Ok(())
}

fn settings_overlay_frames(baselines: &mut Baselines) -> Result<(), Box<dyn Error>> {
    type OverlaySetup = fn(&PreferencesWindow);
    let cases: [(&str, i32, OverlaySetup); 6] = [
        ("settings-search-popup", 0, |window| {
            window.set_search_query("replaygain".into());
            let mut rows = vec![
                PreferencesSearchResult {
                    page_index: 3,
                    page_name: "Audio".into(),
                    is_header: true,
                    icon: Image::load_from_svg_data(include_bytes!(
                        "../../../assets/icons/audio-page.svg"
                    ))
                    .unwrap_or_default(),
                    ..Default::default()
                },
                PreferencesSearchResult {
                    page_index: 3,
                    page_name: "Audio".into(),
                    section_name: "Volume".into(),
                    title: "ReplayGain".into(),
                    ..Default::default()
                },
                PreferencesSearchResult {
                    page_index: 3,
                    page_name: "Audio".into(),
                    section_name: "Volume".into(),
                    parent_name: "ReplayGain".into(),
                    title: "ReplayGain preamp (dB)".into(),
                    ..Default::default()
                },
            ];
            layout_settings_search_results(&mut rows);
            window.set_search_results(slint::ModelRc::new(slint::VecModel::from(rows)));
        }),
        ("settings-key-mapping-dialog", 7, |window| {
            window
                .global::<riina_ui::KeyBindingSettingsState>()
                .set_key_binding_editor_key("Ctrl+P".into());
            window
                .global::<riina_ui::KeyBindingSettingsState>()
                .set_key_binding_editor_action("cycle pause".into());
            window
                .global::<riina_ui::KeyBindingSettingsState>()
                .set_key_binding_editor_open(true);
        }),
        ("settings-key-profile-create-dialog", 7, |window| {
            window
                .global::<riina_ui::KeyBindingSettingsState>()
                .set_key_binding_profile_editor_name("Viewing".into());
            window
                .global::<riina_ui::KeyBindingSettingsState>()
                .set_key_binding_profile_editor_open(true);
        }),
        ("settings-key-profile-delete-dialog", 7, |window| {
            window
                .global::<riina_ui::KeyBindingSettingsState>()
                .set_key_binding_profile_delete_confirm_open(true);
        }),
        ("settings-plugin-install-dialog", 9, |window| {
            use riina_ui::{
                PluginRepositoryDetails, PluginStoreEntry, PluginStoreLoad, PluginStoreState,
            };
            use slint::{ModelRc, SharedString, StandardListViewItem, VecModel};

            let rows = |names: &[&str]| {
                ModelRc::new(VecModel::from(
                    names
                        .iter()
                        .map(|name| StandardListViewItem::from(SharedString::from(*name)))
                        .collect::<Vec<_>>(),
                ))
            };
            let store = window.global::<PluginStoreState>();
            store.set_repository("example/plugin".into());
            store.set_repository_valid(true);
            store.set_official(rows(&["✓ Online Media", "Userscript", "Online Subtitles"]));
            store.set_community(rows(&["Plugin Sample", "Chapter Tools", "Media Notes"]));
            store.set_community_load(PluginStoreLoad::Loaded);
            store.set_entry(PluginStoreEntry {
                name: "Plugin Sample".into(),
                identifier: "org.example.plugin".into(),
                description: "Add a chapter list to the player.".into(),
                website: "https://github.com/example/plugin".into(),
                installable: true,
                ..Default::default()
            });
            store.set_details(PluginRepositoryDetails {
                name: "example/plugin".into(),
                stars: "15".into(),
                forks: "3".into(),
                issues: "2".into(),
                language: "JavaScript".into(),
                updated: "Nov 12, 2026".into(),
                ..Default::default()
            });
            store.set_details_load(PluginStoreLoad::Loaded);
            window.set_plugin_github_sheet_open(true);
        }),
        ("settings-default-app-dialog", 10, |window| {
            window
                .global::<riina_ui::UtilitySettingsState>()
                .set_utilities_default_audio(false);
            window
                .global::<riina_ui::UtilitySettingsState>()
                .set_utilities_default_app_sheet_open(true);
        }),
    ];
    for (name, page, setup) in cases {
        let window = PreferencesWindow::new()?;
        window.invoke_set_desktop_dark(false);
        window.set_disable_animations(true);
        window.set_selected_pane(page);
        setup(&window);
        window.show()?;
        baselines.verify(name, window.window(), PhysicalSize::new(750, 670))?;
        window.hide()?;
    }
    Ok(())
}
