//! Apply the shared aspect policy to the winit window without coupling it to a host OS.

use crate::{
    NativeVideoHost, PlayerWindow,
    platform::{
        fullscreen_window,
        window_sizing::{self, ResizeAnchor},
    },
};
use riina_core::{
    window_aspect::{self as policy, PixelSize},
    window_resize::{
        InitialGeometry, ManualSizeCommand, ManualSizeContext, ProfileWindowScale, ResizeOption,
        ResizeTiming, ScreenRect, initial_content_size, initial_placement, manual_size_target,
    },
};
use riina_ui::PlayerMenuActions;
use slint::{
    ComponentHandle, PhysicalPosition, PhysicalSize,
    winit_030::{EventResult, WinitWindowAccessor, winit},
};
use std::{cell::Cell, rc::Rc, time::Duration};

/// Media identity for window sizing, shared by the playback observer and window owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MediaResize {
    Open,
    Reconfigure,
}

#[derive(Default)]
struct PendingMediaGeometry {
    generation: Cell<Option<u64>>,
    resize: Cell<Option<MediaResize>>,
}

#[derive(Clone, Default)]
pub(crate) struct MediaGeometry(Rc<PendingMediaGeometry>);

impl MediaGeometry {
    pub(crate) fn generation(&self) -> Option<u64> {
        self.0.generation.get()
    }

    pub(crate) fn observe(&self, generation: u64) -> Option<u64> {
        let previous = self.0.generation.replace(Some(generation));
        if previous != Some(generation) {
            self.cancel_resize();
        }
        previous
    }

    pub(crate) fn cancel_resize(&self) {
        self.0.resize.set(None);
    }

    pub(crate) fn request_resize(&self, resize: MediaResize) {
        // A second display size can arrive before the first window request
        // runs. Retain the opening policy while sizing to the latest video.
        if self.0.resize.get() != Some(MediaResize::Open) {
            self.0.resize.set(Some(resize));
        }
    }

    fn resize_pending(&self) -> bool {
        self.0.resize.get().is_some()
    }

    fn take_resize(&self) -> Option<MediaResize> {
        self.0.resize.take()
    }
}

/// The window owner installs this filter alongside its other native event handlers.
pub(crate) fn connect_with_target(
    app: &PlayerWindow,
    host: Option<&NativeVideoHost>,
    source: &MediaGeometry,
) -> WindowEventFilter {
    let window = host.map_or_else(|| app.window(), ComponentHandle::window);
    let target = WindowTarget(host.map(ComponentHandle::as_weak));
    let previous_size = Rc::new(Cell::new(pixel_size(window.size())));
    let initial_geometry_applied = Rc::new(Cell::new(false));
    register_media_resize(
        app,
        target.clone(),
        previous_size.clone(),
        initial_geometry_applied.clone(),
        source.clone(),
    );
    register_window_level(app, &target);
    register_aspect_resize(
        app,
        target.clone(),
        previous_size.clone(),
        initial_geometry_applied,
        source.clone(),
    );
    register_fit_to_video(app, target.clone(), previous_size.clone());
    register_resize_command(app, target.clone(), previous_size.clone());
    register_profile_window_scale(app, target.clone(), previous_size.clone());
    resize_filter(app, previous_size, target)
}

pub(crate) type WindowEventFilter =
    Box<dyn Fn(&slint::Window, &winit::event::WindowEvent) -> EventResult>;

#[derive(Clone)]
struct WindowTarget(Option<slint::Weak<NativeVideoHost>>);

fn register_media_resize(
    app: &PlayerWindow,
    resize_target: WindowTarget,
    media_resize_state: Rc<Cell<PixelSize>>,
    initial_state: Rc<Cell<bool>>,
    source: MediaGeometry,
) {
    let resize_generation = Rc::new(Cell::new(app.get_media_request_generation()));
    let media_pending = Rc::new(Cell::new(false));
    app.on_resize_window_for_media({
        let weak = app.as_weak();
        move || {
            let Some(app) = weak.upgrade() else { return };
            let resize_generation = resize_generation.clone();
            let initial_state = initial_state.clone();
            let resize_target = resize_target.clone();
            let media_resize_state = media_resize_state.clone();
            let source = source.clone();
            defer_window_update(&app, &media_pending, move |app| {
                if app.get_fullscreen() || app.get_entering_fullscreen() {
                    return;
                }
                let music = app.global::<riina_ui::PlayerMusicModeState>();
                if music.get_music_mode() {
                    if music.get_music_mode_is_audio() {
                        source.cancel_resize();
                    } else {
                        app.invoke_request_media_window_resize(true);
                    }
                    return;
                }
                let Some(resize) = source.take_resize() else {
                    return;
                };
                let settings = match crate::window_resize_preferences::from_player(&app) {
                    Ok(settings) => settings,
                    Err(error) => {
                        app.set_status(error.into());
                        return;
                    }
                };
                let generation = app.get_media_request_generation();
                let manually_opened = resize == MediaResize::Open
                    && generation != resize_generation.replace(generation);
                let initial = !initial_state.get();
                if !initial
                    && !manually_opened
                    && app
                        .global::<riina_ui::PlayerLayoutState>()
                        .get_unlock_window_aspect_ratio()
                {
                    mark_window_size_adjusted(&app);
                    return;
                }
                let reconfigured = resize == MediaResize::Reconfigure && !initial;
                let natural =
                    initial || reconfigured || settings.timing.applies_to(manually_opened);
                let option = if reconfigured {
                    ResizeOption::VideoSize10
                } else {
                    settings.option
                };
                let weak_target = resize_target.clone();
                with_target_window(&weak_target, &app, |window| {
                    let Some((maximum, true)) = window_limits(&app, window) else {
                        return;
                    };
                    let scale = window.scale_factor();
                    let current = pixel_size(window.size());
                    let width = f64::from(app.get_video_window_width());
                    let height = f64::from(app.get_video_window_height());
                    let rotation = Some(i64::from(app.get_video_window_rotation()));
                    let minimum = minimum_content_size(window);
                    let size = if natural {
                        riina_core::window_resize::target_size(
                            width,
                            height,
                            rotation,
                            f64::from(scale),
                            riina_core::window_resize::Settings { option, ..settings },
                            maximum,
                            minimum,
                        )
                    } else {
                        policy::display_aspect_ratio(
                            width as u32,
                            height as u32,
                            None,
                            None,
                            rotation,
                            None,
                        )
                        .and_then(|aspect| {
                            policy::area_preserving_size(current, aspect, minimum, maximum)
                        })
                    };
                    let Some(size) = size else {
                        return;
                    };
                    if initial || natural && option == ResizeOption::FitScreen {
                        let geometry = if initial {
                            settings.initial_geometry
                        } else {
                            Default::default()
                        };
                        let Some(size) = place_initial_media(
                            window,
                            resize_overlay(&resize_target, &app),
                            size,
                            minimum,
                            geometry,
                        ) else {
                            return;
                        };
                        initial_state.set(true);
                        media_resize_state.set(size);
                    } else {
                        resize_centered(
                            window,
                            current,
                            size,
                            resize_overlay(&resize_target, &app),
                        );
                        media_resize_state.set(size);
                    }
                });
                // IINA emits windowSizeAdjusted after applying its geometry policy,
                // including playlist changes where the frame stays the same.
                mark_window_size_adjusted(&app);
            });
        }
    });
}

fn place_initial_media(
    window: &slint::Window,
    overlay: Option<&slint::Window>,
    base: PixelSize,
    minimum: PixelSize,
    geometry: InitialGeometry,
) -> Option<PixelSize> {
    let aspect = f64::from(base.width) / f64::from(base.height);
    let scale = f64::from(window.scale_factor());
    // The full work area controls position. The smaller content limit used
    // for the video target would shift the center toward the top edge.
    let placement = screen_bounds(window, None).and_then(|(origin, size)| {
        initial_placement(
            base,
            aspect,
            scale,
            ScreenRect {
                x: origin.x,
                y: origin.y,
                size,
            },
            minimum,
            geometry,
        )
    });
    let Some(placement) = placement else {
        let size = initial_content_size(base, aspect, scale, None, minimum, geometry.size)?;
        window.set_size(PhysicalSize::new(size.width, size.height));
        window.request_redraw();
        return Some(size);
    };
    let center = geometry.position.is_none();
    let positioned = center
        && window_sizing::resize_native_content(
            window,
            placement.size,
            ResizeAnchor::ScreenCenter,
            overlay,
        )
        .is_some_and(|result| result.is_ok());
    if !positioned {
        window.set_size(PhysicalSize::new(
            placement.size.width,
            placement.size.height,
        ));
        if window.with_winit_window(|native| native.outer_position().is_ok()) == Some(true) {
            let position = PhysicalPosition::new(placement.x, placement.y);
            let position = if center {
                center_outer_frame(window, placement.size).unwrap_or(position)
            } else {
                position
            };
            window.set_position(position);
        }
    }
    window.request_redraw();
    Some(placement.size)
}

fn register_window_level(app: &PlayerWindow, target: &WindowTarget) {
    let level_target = target.clone();
    let level_pending = Rc::new(Cell::new(false));
    app.on_window_level_changed({
        let weak = app.as_weak();
        move || {
            if let Some(app) = weak.upgrade() {
                let level_target = level_target.clone();
                defer_window_update(&app, &level_pending, move |app| {
                    apply_window_level(&app, &level_target);
                });
            }
        }
    });
    apply_window_level(app, target);
}

fn register_aspect_resize(
    app: &PlayerWindow,
    action_target: WindowTarget,
    aspect_resize_state: Rc<Cell<PixelSize>>,
    aspect_initial_state: Rc<Cell<bool>>,
    media_geometry: MediaGeometry,
) {
    let aspect_pending = Rc::new(Cell::new(false));
    let aspect_source = Rc::new(Cell::new(None::<Option<u64>>));
    let aspect_request_generation = Rc::new(Cell::new(app.get_media_request_generation()));
    let aspect_resize_allowed = Rc::new(Cell::new(true));
    app.on_window_aspect_changed({
        let weak = app.as_weak();
        move |display_aspect_changed| {
            let Some(app) = weak.upgrade() else { return };
            let action_target = action_target.clone();
            let aspect_resize_state = aspect_resize_state.clone();
            let aspect_source = aspect_source.clone();
            let media_resize_pending = media_geometry.resize_pending();
            let media_geometry = media_geometry.clone();
            let aspect_request_generation = aspect_request_generation.clone();
            let aspect_resize_allowed = aspect_resize_allowed.clone();
            let aspect_initial_state = aspect_initial_state.clone();
            defer_window_update(&app, &aspect_pending, move |app| {
                if app
                    .global::<riina_ui::PlayerMusicModeState>()
                    .get_music_mode()
                {
                    aspect_source.set(None);
                    return;
                }
                let aspect = f64::from(app.get_video_display_aspect_ratio());
                if !app.get_loaded() || !aspect.is_finite() || aspect <= 0.0 {
                    // A loading reset must not claim the new generation. Its first
                    // usable aspect belongs to the media resize, which can still be
                    // waiting for an asynchronous native configure event.
                    return;
                }
                with_target_window(&action_target, &app, |window| {
                    let current = pixel_size(window.size());
                    aspect_resize_state.set(current);
                    let source = media_geometry.generation();
                    if aspect_source.get() != Some(source) {
                        let timing = match crate::window_resize_preferences::from_player(&app) {
                            Ok(settings) => settings.timing,
                            Err(error) => {
                                app.set_status(error.into());
                                return;
                            }
                        };
                        let generation = app.get_media_request_generation();
                        let manually_opened = generation != aspect_request_generation.get();
                        aspect_request_generation.set(generation);
                        let initial = !aspect_initial_state.get();
                        let resize_allowed = media_resize_applies(
                            initial,
                            timing,
                            manually_opened,
                            app.global::<riina_ui::PlayerMusicModeState>()
                                .get_music_mode(),
                        );
                        aspect_resize_allowed.set(resize_allowed);
                        aspect_source.set(Some(source));
                        return;
                    }
                    // A display aspect with measured video dimensions already
                    // has a media resize owner. Its native configure can still
                    // be in flight when Slint delivers the aspect change.
                    if (display_aspect_changed && app.get_video_window_width() > 0.0)
                        || media_resize_pending
                        || media_geometry.resize_pending()
                        || !aspect_lock_enabled(&app)
                        || !aspect_resize_allowed.get()
                    {
                        return;
                    }
                    let Some((maximum, can_resize)) = window_limits(&app, window) else {
                        return;
                    };
                    if !can_resize {
                        return;
                    }
                    let Some(target) = policy::constrain_resize(current, current, aspect, maximum)
                    else {
                        return;
                    };
                    let Some(target) =
                        policy::bounded_size(target, aspect, minimum_content_size(window), maximum)
                    else {
                        return;
                    };
                    resize_centered(window, current, target, None);
                    aspect_resize_state.set(target);
                });
            });
        }
    });
}

fn register_fit_to_video(
    app: &PlayerWindow,
    fit_target: WindowTarget,
    fit_state: Rc<Cell<PixelSize>>,
) {
    app.on_fit_window_to_video({
        let weak = app.as_weak();
        move || {
            let Some(app) = weak.upgrade() else { return };
            with_target_window(&fit_target, &app, |window| {
                let current = pixel_size(window.size());
                let Some((maximum, can_resize)) = window_limits(&app, window) else {
                    return;
                };
                if !can_resize {
                    return;
                }
                let Some(target) = policy::fit_to_video(
                    current,
                    f64::from(app.get_video_display_aspect_ratio()),
                    maximum,
                ) else {
                    return;
                };
                let Some(target) = policy::bounded_size(
                    target,
                    f64::from(app.get_video_display_aspect_ratio()),
                    minimum_content_size(window),
                    maximum,
                ) else {
                    return;
                };
                resize_centered(window, current, target, None);
                fit_state.set(target);
            });
        }
    });
}

fn register_resize_command(
    app: &PlayerWindow,
    menu_size_target: WindowTarget,
    menu_size_state: Rc<Cell<PixelSize>>,
) {
    app.global::<PlayerMenuActions>().on_resize_window_command({
        let weak = app.as_weak();
        move |index| {
            let Some(app) = weak.upgrade() else { return };
            let Some(command) = ManualSizeCommand::from_index(index) else {
                return;
            };
            with_target_window(&menu_size_target, &app, |window| {
                let current = pixel_size(window.size());
                let Some((maximum, can_resize)) = window_limits(&app, window) else {
                    return;
                };
                if !can_resize {
                    return;
                }
                let Some(size) = manual_size_target(
                    command,
                    manual_size_context(&app, window, current, maximum),
                ) else {
                    return;
                };
                if command == ManualSizeCommand::FitScreen {
                    // The Windows adapter measures the menu and moves grouped surfaces together.
                    if let Some(result) = window_sizing::resize_native_content(
                        window,
                        size,
                        ResizeAnchor::ScreenCenter,
                        resize_overlay(&menu_size_target, &app),
                    ) {
                        if let Err(error) = result {
                            app.set_status(error.into());
                            return;
                        }
                    } else {
                        let Some((origin, bounds)) = screen_bounds(window, maximum) else {
                            return;
                        };
                        window.set_size(PhysicalSize::new(size.width, size.height));
                        window.set_position(PhysicalPosition::new(
                            origin.x.saturating_add(
                                i32::try_from(bounds.width.saturating_sub(size.width) / 2)
                                    .unwrap_or(i32::MAX),
                            ),
                            origin.y.saturating_add(
                                i32::try_from(bounds.height.saturating_sub(size.height) / 2)
                                    .unwrap_or(i32::MAX),
                            ),
                        ));
                        window.request_redraw();
                    }
                } else {
                    resize_centered(window, current, size, None);
                }
                menu_size_state.set(size);
            });
        }
    });
}

fn register_profile_window_scale(
    app: &PlayerWindow,
    target: WindowTarget,
    last_size: Rc<Cell<PixelSize>>,
) {
    let weak = app.as_weak();
    app.on_profile_window_scale_requested(move |action| {
        let Some(app) = weak.upgrade() else { return };
        let Some(scale) = ProfileWindowScale::parse(action.as_str()) else {
            crate::diagnostics::report(&app, format!("Invalid window scale command: {action}"));
            return;
        };
        if app
            .global::<riina_ui::PlayerMusicModeState>()
            .get_music_mode()
        {
            return;
        }
        with_target_window(&target, &app, |window| {
            let Some((maximum, true)) = window_limits(&app, window) else {
                return;
            };
            let current = pixel_size(window.size());
            let context = manual_size_context(&app, window, current, maximum);
            if let Some(size) = scale.target(&context) {
                resize_centered(window, current, size, resize_overlay(&target, &app));
                last_size.set(size);
            }
        });
    });
}

fn manual_size_context(
    app: &PlayerWindow,
    window: &slint::Window,
    current: PixelSize,
    maximum: Option<PixelSize>,
) -> ManualSizeContext {
    let scale = f64::from(window.scale_factor());
    ManualSizeContext {
        current,
        video_width: f64::from(app.get_video_window_width()),
        video_height: f64::from(app.get_video_window_height()),
        rotation: Some(i64::from(app.get_video_window_rotation())),
        display_scale: scale,
        use_physical_resolution: app
            .global::<riina_ui::PlayerPreferences>()
            .get_use_physical_resolution(),
        maximum,
        minimum: minimum_content_size(window),
    }
}

fn media_resize_applies(
    initial: bool,
    timing: ResizeTiming,
    manually_opened: bool,
    music_mode: bool,
) -> bool {
    // Attached cover images still report video dimensions. The compact player
    // owns its frame; the main video's resize policy must not overwrite it.
    !music_mode && (initial || timing.applies_to(manually_opened))
}

pub(crate) fn defer_window_update(
    app: &PlayerWindow,
    pending: &Rc<Cell<bool>>,
    action: impl FnOnce(PlayerWindow) + 'static,
) {
    if pending.replace(true) {
        return;
    }
    let pending = pending.clone();
    let weak = app.as_weak();
    // Property change handlers can run while AccessKit constructs its tree.
    // Resizing there pumps WM_GETOBJECT into an already borrowed adapter. Defer
    // native mutation until the tree read unwinds, coalescing to the latest state.
    slint::Timer::single_shot(Duration::ZERO, move || {
        pending.set(false);
        if let Some(app) = weak.upgrade() {
            action(app);
        }
    });
}

fn mark_window_size_adjusted(app: &PlayerWindow) {
    app.set_window_size_adjusted_event(app.get_window_size_adjusted_event().wrapping_add(1));
}

fn apply_window_level(app: &PlayerWindow, target: &WindowTarget) {
    let level = if app
        .global::<riina_ui::PlayerLayoutState>()
        .get_always_float_on_top()
    {
        winit::window::WindowLevel::AlwaysOnTop
    } else {
        winit::window::WindowLevel::Normal
    };
    with_target_window(target, app, |window| {
        window.with_winit_window(|native| {
            if !fullscreen_window::owns_window_level(native) {
                native.set_window_level(level);
            }
        });
    });
}

fn with_target_window(
    target: &WindowTarget,
    app: &PlayerWindow,
    action: impl FnOnce(&slint::Window),
) {
    if let Some(host) = &target.0 {
        if let Some(host) = host.upgrade() {
            action(host.window());
        }
    } else {
        action(app.window());
    }
}

fn resize_overlay<'a>(target: &WindowTarget, app: &'a PlayerWindow) -> Option<&'a slint::Window> {
    target.0.is_some().then_some(app.window())
}

fn resize_filter(
    app: &PlayerWindow,
    previous_size: Rc<Cell<PixelSize>>,
    target: WindowTarget,
) -> WindowEventFilter {
    let native_sizing = window_sizing::install(app, target.0);
    let weak = app.as_weak();
    Box::new(move |window, event| {
        let winit::event::WindowEvent::Resized(size) = event else {
            return EventResult::Propagate;
        };
        let requested = PixelSize {
            width: size.width,
            height: size.height,
        };
        // Some hosts send an empty size during a visibility transition.
        if requested.width == 0 || requested.height == 0 {
            return EventResult::Propagate;
        }
        let Some(app) = weak.upgrade() else {
            return EventResult::Propagate;
        };
        let changed = requested != previous_size.get();
        native_sizing.observe_resize(&app, window, requested);
        let plugin_frame = crate::platform::plugin_window::accepts_frame_resize(window, requested);
        if !plugin_frame
            && !window_sizing::USES_NATIVE_RESIZE_FILTER
            && changed
            && aspect_lock_enabled(&app)
            && let Some((maximum, true)) = window_limits(&app, window)
            && let Some(target) = policy::constrain_resize(
                previous_size.get(),
                requested,
                f64::from(app.get_video_display_aspect_ratio()),
                maximum,
            )
            && target != requested
        {
            // Keep the last accepted size so the corrective resize is not treated as a new drag.
            previous_size.set(target);
            resize_centered(window, requested, target, None);
            return EventResult::PreventDefault;
        }
        previous_size.set(requested);
        EventResult::Propagate
    })
}

fn minimum_content_size(window: &slint::Window) -> PixelSize {
    // IINA v1.5.0 AppData.mainWindowMinSize is 285 by 120 logical points.
    let scale = window.scale_factor();
    PixelSize {
        width: (285.0 * scale).round() as u32,
        height: (120.0 * scale).round() as u32,
    }
}

fn aspect_lock_enabled(app: &PlayerWindow) -> bool {
    app.get_loaded()
        && !app
            .global::<riina_ui::PlayerMusicModeState>()
            .get_music_mode()
        && app
            .global::<riina_ui::PlayerLayoutState>()
            .get_edge_to_edge_video()
        && !app
            .global::<riina_ui::PlayerLayoutState>()
            .get_unlock_window_aspect_ratio()
        && f64::from(app.get_video_display_aspect_ratio()).is_finite()
        && app.get_video_display_aspect_ratio() > 0.0
}

fn window_limits(app: &PlayerWindow, window: &slint::Window) -> Option<(Option<PixelSize>, bool)> {
    if app.get_fullscreen() || app.get_entering_fullscreen() {
        return None;
    }
    if fullscreen_window::observed_fullscreen(window) == Some(true) {
        // The resize can reach the player before its deferred fullscreen observation.
        return None;
    }
    let can_resize = window
        .with_winit_window(|native| !native.is_maximized() && native.fullscreen().is_none())?;
    let maximum = window_sizing::content_limit(window)?;
    Some((maximum, can_resize))
}

fn screen_bounds(
    window: &slint::Window,
    usable_size: Option<PixelSize>,
) -> Option<(PhysicalPosition, PixelSize)> {
    if let Some(bounds) = crate::platform::window_work_area(window) {
        return Some((
            PhysicalPosition::new(bounds.x, bounds.y),
            usable_size.unwrap_or(bounds.size),
        ));
    }
    window
        .with_winit_window(|native| {
            window_sizing::sizing_monitor(native).map(|monitor| {
                let origin = monitor.position();
                let screen_size = monitor.size();
                let size = usable_size.unwrap_or(PixelSize {
                    width: screen_size.width,
                    height: screen_size.height,
                });
                (PhysicalPosition::new(origin.x, origin.y), size)
            })
        })
        .flatten()
}

fn pixel_size(size: PhysicalSize) -> PixelSize {
    PixelSize {
        width: size.width,
        height: size.height,
    }
}

fn center_outer_frame(window: &slint::Window, content_size: PixelSize) -> Option<PhysicalPosition> {
    let target_frame = window_sizing::initial_frame_size(window, content_size)?;
    let (screen_origin, screen_size) = screen_bounds(window, None)?;
    let area = riina_core::window_resize::ScreenRect {
        x: screen_origin.x,
        y: screen_origin.y,
        size: screen_size,
    };
    let margin = window
        .with_winit_window(|native| (24.0 * native.scale_factor()).round().max(0.0) as u32)
        .unwrap_or(0);
    let placement =
        riina_core::window_resize::centered_window_placement(target_frame, area, margin)?;
    Some(PhysicalPosition::new(placement.x, placement.y))
}

pub(crate) fn resize_centered(
    window: &slint::Window,
    current: PixelSize,
    target: PixelSize,
    overlay: Option<&slint::Window>,
) {
    if target == current || target.width == 0 || target.height == 0 {
        return;
    }
    if window_sizing::resize_native_content(window, target, ResizeAnchor::WindowCenter, overlay)
        .is_some_and(|result| result.is_ok())
    {
        window.request_redraw();
        return;
    }
    let frame = window
        .with_winit_window(|native| {
            let position = native.outer_position().ok()?;
            let outer = native.outer_size();
            let inner = native.inner_size();
            let frame_width = outer.width.saturating_sub(inner.width);
            let frame_height = outer.height.saturating_sub(inner.height);
            Some((
                PhysicalPosition::new(position.x, position.y),
                PixelSize {
                    width: outer.width,
                    height: outer.height,
                },
                PixelSize {
                    width: target.width.saturating_add(frame_width),
                    height: target.height.saturating_add(frame_height),
                },
            ))
        })
        .flatten();
    let (position, current_frame, target_frame) =
        frame.unwrap_or((window.position(), current, target));
    let bounds = screen_bounds(window, None);
    let margin = window
        .with_winit_window(|native| (24.0 * native.scale_factor()).round().max(0.0) as u32)
        .unwrap_or(0);
    window.set_size(PhysicalSize::new(target.width, target.height));
    let target_frame = window_sizing::resized_frame_size(window, target_frame);
    let offset_x = i32::try_from(current_frame.width).unwrap_or(i32::MAX)
        - i32::try_from(target_frame.width).unwrap_or(i32::MAX);
    let offset_y = i32::try_from(current_frame.height).unwrap_or(i32::MAX)
        - i32::try_from(target_frame.height).unwrap_or(i32::MAX);
    let centered = PhysicalPosition::new(
        position.x.saturating_add(offset_x / 2),
        position.y.saturating_add(offset_y / 2),
    );
    let position = bounds
        .map(|(origin, size)| {
            let (x, y) = riina_core::window_resize::clamp_position_with_margin(
                centered.x,
                centered.y,
                target_frame,
                riina_core::window_resize::ScreenRect {
                    x: origin.x,
                    y: origin.y,
                    size,
                },
                margin,
            );
            PhysicalPosition::new(x, y)
        })
        .unwrap_or(centered);
    window.set_position(position);
    window.request_redraw();
}

#[cfg(test)]
mod tests {
    use super::{MediaGeometry, MediaResize, media_resize_applies};

    #[test]
    fn window_geometry_owners_share_the_full_native_generation() {
        let source = MediaGeometry::default();
        let frames = source.clone();
        let generation = (1_u64 << 53) + 1;
        assert_eq!(frames.observe(generation), None);
        assert_eq!(source.generation(), Some(generation));
        frames.request_resize(MediaResize::Open);
        source.request_resize(MediaResize::Reconfigure);
        assert_eq!(frames.take_resize(), Some(MediaResize::Open));
        source.request_resize(MediaResize::Reconfigure);
        assert_eq!(frames.take_resize(), Some(MediaResize::Reconfigure));
        source.request_resize(MediaResize::Reconfigure);
        assert_eq!(frames.observe(generation + 1), Some(generation));
        assert_eq!(source.generation(), Some(generation + 1));
        assert_eq!(source.take_resize(), None);
    }
    use riina_core::window_resize::ResizeTiming;

    #[test]
    fn configured_resize_timing_gates_playlist_geometry_changes() {
        assert!(media_resize_applies(
            true,
            ResizeTiming::Never,
            false,
            false
        ));
        assert!(media_resize_applies(
            false,
            ResizeTiming::WhenOpenedManually,
            true,
            false
        ));
        assert!(!media_resize_applies(
            false,
            ResizeTiming::WhenOpenedManually,
            false,
            false
        ));
        assert!(!media_resize_applies(
            false,
            ResizeTiming::Never,
            true,
            false
        ));
        assert!(media_resize_applies(
            false,
            ResizeTiming::Always,
            false,
            false
        ));
    }

    #[test]
    fn cover_art_cannot_apply_main_video_geometry_in_music_mode() {
        for initial in [false, true] {
            for manual in [false, true] {
                for timing in [
                    ResizeTiming::Always,
                    ResizeTiming::WhenOpenedManually,
                    ResizeTiming::Never,
                ] {
                    assert!(!media_resize_applies(initial, timing, manual, true));
                }
            }
        }
    }
}
