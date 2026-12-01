//! Apply the shared aspect policy to the winit window without coupling it to a host OS.

mod window_scale;

use crate::{
    NativeVideoHost, PlayerWindow,
    platform::{
        fullscreen_window, window_level,
        window_sizing::{self, ResizeAnchor},
    },
};
use riina_core::{
    window_aspect::{self as policy, PixelSize},
    window_resize::{
        InitialGeometry, ManualSizeCommand, ManualSizeContext, ProfileWindowScale, ResizeOption,
        ScreenRect, initial_content_size, initial_placement, manual_size_target,
    },
};
use riina_ui::PlayerMenuActions;
use slint::{
    ComponentHandle, PhysicalPosition, PhysicalSize,
    winit_030::{EventResult, WinitWindowAccessor, winit},
};
use std::{
    cell::Cell,
    rc::{Rc, Weak},
    time::Duration,
};

/// Media identity for window sizing, shared by the playback observer and window owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MediaResize {
    Open,
    Reconfigure,
    Layout,
}

#[derive(Default)]
struct PendingMediaGeometry {
    generation: Cell<Option<u64>>,
    resize: Cell<Option<MediaResize>>,
    scale: window_scale::Bridge,
}

#[derive(Clone, Default)]
pub(crate) struct MediaGeometry(Rc<PendingMediaGeometry>);

impl MediaGeometry {
    pub(crate) fn bind_scale(&self, commands: riina_mpv::CommandSender) {
        self.0.scale.bind(commands);
    }

    pub(crate) fn observe_scale(
        &self,
        app: &PlayerWindow,
        state: &riina_core::Playback,
        video: bool,
    ) {
        self.0.scale.observe(app, self, state, video);
    }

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

    pub(crate) fn request_video_resize(&self, app: &PlayerWindow, resize: MediaResize) -> bool {
        if resize == MediaResize::Reconfigure && aspect_unlocked(app) {
            // Relocking must reshape the current frame. The main player does
            // not owe a natural-size change observed while it was unlocked.
            if self.0.resize.get() != Some(MediaResize::Open) {
                self.cancel_resize();
            }
            mark_window_size_adjusted(app);
            return false;
        }
        self.request_resize(resize);
        true
    }

    fn request_resize(&self, resize: MediaResize) {
        // Opening and video reconfiguration determine the frame that a layout
        // change would reshape. Keep those requests when changes coalesce.
        match (self.0.resize.get(), resize) {
            (Some(MediaResize::Open), _)
            | (Some(MediaResize::Reconfigure), MediaResize::Layout) => {}
            _ => self.0.resize.set(Some(resize)),
        }
    }

    fn take_resize(&self) -> Option<MediaResize> {
        self.0.resize.take()
    }

    fn resize_pending(&self) -> bool {
        self.0.resize.get().is_some()
    }
}

/// The window owner installs this filter alongside its other native event handlers.
pub(crate) fn connect_with_target(
    app: &PlayerWindow,
    host: Option<&NativeVideoHost>,
    source: &MediaGeometry,
) -> WindowEventFilter {
    let window = host.map_or_else(|| app.window(), ComponentHandle::window);
    let target = WindowTarget {
        host: host.map(ComponentHandle::as_weak),
        resize_requests: Rc::default(),
        media: Rc::downgrade(&source.0),
    };
    let previous_size = Rc::new(Cell::new(pixel_size(window.size())));
    source
        .0
        .scale
        .install(target.clone(), previous_size.clone());
    let initial_geometry_applied = Rc::new(Cell::new(false));
    register_media_resize(
        app,
        target.clone(),
        previous_size.clone(),
        initial_geometry_applied,
        source.clone(),
    );
    register_window_level(app, &target);
    register_layout_resize(app, source.clone());
    register_fit_to_video(app, target.clone(), previous_size.clone());
    register_resize_command(app, target.clone(), previous_size.clone());
    register_profile_window_scale(app, target.clone(), previous_size.clone());
    resize_filter(app, previous_size, target, source.clone())
}

pub(crate) type WindowEventFilter =
    Box<dyn Fn(&slint::Window, &winit::event::WindowEvent) -> EventResult>;

#[derive(Clone)]
struct WindowTarget {
    host: Option<slint::Weak<NativeVideoHost>>,
    resize_requests: Rc<window_sizing::ResizeRequests>,
    media: Weak<PendingMediaGeometry>,
}

impl WindowTarget {
    fn record_resize(
        &self,
        app: &PlayerWindow,
        window: &slint::Window,
        previous: PixelSize,
        target: PixelSize,
    ) {
        self.resize_requests.record(window, previous, target);
        // Slint can apply a Wayland resize synchronously without a winit event.
        if pixel_size(window.size()) == target
            && let Some(media) = self.media.upgrade().map(MediaGeometry)
        {
            media.0.scale.confirm_resize(app, &media, target);
        }
    }
}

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
                if !source.resize_pending() || app.get_fullscreen() || app.get_entering_fullscreen()
                {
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
                with_target_window(&resize_target, &app, |window| {
                    let Some(maximum) = window_limits(&app, window) else {
                        // Fullscreen, maximize and minimize keep their native frame.
                        // Leave the request pending until the normal client is usable.
                        return;
                    };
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
                    if (!initial || resize == MediaResize::Layout)
                        && !manually_opened
                        && aspect_unlocked(&app)
                    {
                        mark_window_size_adjusted(&app);
                        return;
                    }
                    let reconfigured = resize == MediaResize::Reconfigure && !initial;
                    let natural = match resize {
                        MediaResize::Open => initial || settings.timing.applies_to(manually_opened),
                        MediaResize::Reconfigure => true,
                        MediaResize::Layout => false,
                    };
                    let option = if reconfigured {
                        ResizeOption::VideoSize10
                    } else {
                        settings.option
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
                    let size = if natural && (initial || option == ResizeOption::FitScreen) {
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
                        size
                    } else {
                        resize_centered(
                            window,
                            current,
                            size,
                            resize_overlay(&resize_target, &app),
                        );
                        size
                    };
                    resize_target.record_resize(&app, window, current, size);
                    media_resize_state.set(size);
                    // IINA emits windowSizeAdjusted after applying its geometry policy,
                    // including playlist changes where the frame stays the same.
                    mark_window_size_adjusted(&app);
                });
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

fn register_layout_resize(app: &PlayerWindow, geometry: MediaGeometry) {
    let weak = app.as_weak();
    app.on_reshape_window_for_layout(move || {
        let Some(app) = weak.upgrade() else { return };
        if !app.get_loaded()
            || app.get_video_window_width() <= 0.0
            || app.get_video_window_height() <= 0.0
            || aspect_unlocked(&app)
        {
            return;
        }
        let music = app.global::<riina_ui::PlayerMusicModeState>();
        let real_video = !music.get_music_mode_is_audio();
        if music.get_music_mode() && !real_video {
            return;
        }
        geometry.request_resize(MediaResize::Layout);
        app.invoke_request_media_window_resize(real_video);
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
                let Some(maximum) = window_limits(&app, window) else {
                    return;
                };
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
                fit_target.record_resize(&app, window, current, target);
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
                let Some(maximum) = window_limits(&app, window) else {
                    return;
                };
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
                menu_size_target.record_resize(&app, window, current, size);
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
            let Some(maximum) = window_limits(&app, window) else {
                return;
            };
            let current = pixel_size(window.size());
            let context = manual_size_context(&app, window, current, maximum);
            if let Some(size) = scale.target(&context) {
                resize_centered(window, current, size, resize_overlay(&target, &app));
                target.record_resize(&app, window, current, size);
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
    let on_top = app.get_native_window_on_top();
    with_target_window(target, app, |window| {
        window.with_winit_window(|native| window_level::set(native, on_top));
    });
}

fn with_target_window(
    target: &WindowTarget,
    app: &PlayerWindow,
    action: impl FnOnce(&slint::Window),
) {
    if let Some(host) = &target.host {
        if let Some(host) = host.upgrade() {
            action(host.window());
        }
    } else {
        action(app.window());
    }
}

fn resize_overlay<'a>(target: &WindowTarget, app: &'a PlayerWindow) -> Option<&'a slint::Window> {
    target.host.is_some().then_some(app.window())
}

fn resize_filter(
    app: &PlayerWindow,
    previous_size: Rc<Cell<PixelSize>>,
    target: WindowTarget,
    source: MediaGeometry,
) -> WindowEventFilter {
    let native_sizing = window_sizing::install(app, target.host);
    let resize_requests = target.resize_requests;
    let weak = app.as_weak();
    Box::new(move |window, event| {
        use winit::event::WindowEvent;
        let requested = match event {
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => Some(PixelSize {
                width: size.width,
                height: size.height,
            }),
            WindowEvent::Focused(true) | WindowEvent::Occluded(false)
                if source.resize_pending() =>
            {
                None
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                resize_requests.clear();
                if let Some(app) = weak.upgrade() {
                    source.0.scale.schedule(&app, &source);
                }
                return EventResult::Propagate;
            }
            _ => return EventResult::Propagate,
        };
        let Some(app) = weak.upgrade() else {
            return EventResult::Propagate;
        };
        let restored = can_resize_window(&app, window);
        let pending_for_restored_frame = source.resize_pending() && restored;
        if pending_for_restored_frame {
            // Apply after the native event has restored the normal client.
            let music = app.global::<riina_ui::PlayerMusicModeState>();
            app.invoke_request_media_window_resize(!music.get_music_mode_is_audio());
        }
        let Some(requested) = requested else {
            return EventResult::Propagate;
        };
        let plugin_frame = crate::platform::plugin_window::accepts_frame_resize(window, requested);
        if !restored
            || plugin_frame
            || app
                .global::<riina_ui::PlayerMusicModeState>()
                .get_music_mode()
        {
            resize_requests.clear();
        } else if resize_requests.restore_latest(window, requested) {
            return EventResult::PreventDefault;
        }
        let changed = requested != previous_size.get();
        native_sizing.observe_resize(&app, window, requested);
        if !pending_for_restored_frame
            && !plugin_frame
            && !window_sizing::USES_NATIVE_RESIZE_FILTER
            && changed
            && aspect_lock_enabled(&app)
            && let Some(maximum) = window_limits(&app, window)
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
            if pixel_size(window.size()) == target {
                source.0.scale.confirm_resize(&app, &source, target);
            }
            return EventResult::PreventDefault;
        }
        previous_size.set(requested);
        if restored && !plugin_frame {
            source.0.scale.confirm_resize(&app, &source, requested);
        }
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
        && !aspect_unlocked(app)
        && f64::from(app.get_video_display_aspect_ratio()).is_finite()
        && app.get_video_display_aspect_ratio() > 0.0
}

fn aspect_unlocked(app: &PlayerWindow) -> bool {
    app.global::<riina_ui::PlayerLayoutState>()
        .get_unlock_window_aspect_ratio()
}

fn window_limits(app: &PlayerWindow, window: &slint::Window) -> Option<Option<PixelSize>> {
    if !can_resize_window(app, window) {
        return None;
    }
    window_sizing::content_limit(window)
}

fn can_resize_window(app: &PlayerWindow, window: &slint::Window) -> bool {
    !app.get_fullscreen()
        && !app.get_entering_fullscreen()
        // The resize can reach the player before its deferred fullscreen observation.
        && fullscreen_window::observed_fullscreen(window) != Some(true)
        && window
            .with_winit_window(|native| {
                window_sizing::is_restored(native) && native.fullscreen().is_none()
            })
            .unwrap_or(false)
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
    use super::{MediaGeometry, MediaResize};

    #[test]
    fn window_geometry_owners_share_the_full_native_generation() {
        let source = MediaGeometry::default();
        let frames = source.clone();
        let generation = (1_u64 << 53) + 1;
        assert_eq!(frames.observe(generation), None);
        assert_eq!(source.generation(), Some(generation));
        frames.request_resize(MediaResize::Open);
        source.request_resize(MediaResize::Reconfigure);
        source.request_resize(MediaResize::Layout);
        assert_eq!(frames.take_resize(), Some(MediaResize::Open));
        frames.request_resize(MediaResize::Layout);
        source.request_resize(MediaResize::Reconfigure);
        frames.request_resize(MediaResize::Layout);
        assert_eq!(frames.take_resize(), Some(MediaResize::Reconfigure));
        frames.request_resize(MediaResize::Layout);
        assert_eq!(source.take_resize(), Some(MediaResize::Layout));
        source.request_resize(MediaResize::Reconfigure);
        assert_eq!(frames.observe(generation + 1), Some(generation));
        assert_eq!(source.generation(), Some(generation + 1));
        assert_eq!(source.take_resize(), None);
    }
}
