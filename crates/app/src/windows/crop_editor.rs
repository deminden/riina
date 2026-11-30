//! UI coordinator; queued crop edits retain their original source identity.
use crate::{PlayerWindow, player_ui::SeekGestures};
use riina_core::{
    Command, Playback,
    crop_drag::{Drag, Edge},
    crop_geometry::{DisplayRect, Point, Projection, SourceRect},
    crop_session::Session,
    sync::lock,
    video_viewport::Viewport,
};
use riina_mpv::CommandSender;
use slint::ComponentHandle;
use std::{
    rc::Rc,
    sync::{Arc, Mutex},
};

#[derive(Default)]
struct Data {
    latest: Option<Playback>,
    session: Option<Session>,
    delogo: bool,
    rectangle: Option<SourceRect>,
    drag: Option<Drag>,
    sender: Option<CommandSender>,
    viewport: Option<Option<Viewport>>,
}

#[derive(Clone, Default)]
pub struct Editor(Arc<Mutex<Data>>);

impl Editor {
    pub fn observe(&self, app: &PlayerWindow, state: &Playback) {
        {
            let mut data = lock(&self.0);
            if data
                .session
                .as_ref()
                .is_some_and(|session| session.validate(state).is_err())
            {
                data.session = None;
                data.rectangle = None;
                data.drag = None;
                data.delogo = false;
            }
            data.latest = Some(state.clone());
        }
        self.refresh(app);
    }

    fn projection(data: &Data, app: &PlayerWindow) -> Result<Projection, String> {
        let video = data
            .latest
            .as_ref()
            .and_then(|state| state.video.as_ref())
            .ok_or("Source video is unavailable")?;
        Projection::interactive(
            video,
            (
                f64::from(app.get_window_width()),
                f64::from(app.get_window_height()),
            ),
        )
        .map_err(|error| error.to_string())
    }

    fn refresh(&self, app: &PlayerWindow) {
        let (editing, delogo, ready, rectangle, screen, content) = {
            let data = lock(&self.0);
            let session_ready = data
                .session
                .as_ref()
                .zip(data.latest.as_ref())
                .is_some_and(|(session, state)| session.ready(state) && !state.seeking);
            let screen = data.rectangle.and_then(|rectangle| {
                Self::projection(&data, app)
                    .ok()?
                    .project_continuous(rectangle)
                    .ok()
            });
            let rectangle = data.rectangle.and_then(|rectangle| {
                let whole = data.session.as_ref()?.whole_source();
                rectangle.to_native((whole.width, whole.height)).ok()
            });
            let content = Self::projection(&data, app)
                .ok()
                .map(|projection| projection.content());
            let ready = session_ready && (data.delogo || screen.is_some());
            (
                data.session.is_some(),
                data.delogo,
                ready,
                rectangle,
                screen,
                content,
            )
        };
        // Property changes may call back into layout. Never hold the coordinator
        // mutex while publishing UI properties or moving keyboard focus.
        let entering = !app.global::<riina_ui::PlayerCropState>().get_crop_editing() && editing;
        let exiting = app.global::<riina_ui::PlayerCropState>().get_crop_editing() && !editing;
        if let Some(content) = content {
            app.global::<riina_ui::PlayerCropState>()
                .set_crop_picture_x(content.x as f32);
            app.global::<riina_ui::PlayerCropState>()
                .set_crop_picture_y(content.y as f32);
            app.global::<riina_ui::PlayerCropState>()
                .set_crop_picture_width(content.width as f32);
            app.global::<riina_ui::PlayerCropState>()
                .set_crop_picture_height(content.height as f32);
        }
        app.global::<riina_ui::PlayerCropState>()
            .set_crop_editing(editing);
        app.global::<riina_ui::PlayerCropState>()
            .set_crop_delogo(delogo);
        app.global::<riina_ui::PlayerCropState>()
            .set_crop_ready(ready);
        if app.get_native_video() {
            let window_size = (
                f64::from(app.get_window_width()),
                f64::from(app.get_window_height()),
            );
            let origin = (
                f64::from(app.get_video_origin_x()),
                f64::from(app.get_video_origin_y()),
            );
            let video_size = (
                f64::from(app.get_video_width()),
                f64::from(app.get_video_height()),
            );
            let picture = if editing {
                content
            } else if app
                .global::<riina_ui::PlayerLayoutState>()
                .get_edge_to_edge_video()
            {
                None
            } else {
                Some(DisplayRect {
                    x: origin.0,
                    y: origin.1,
                    width: video_size.0,
                    height: video_size.1,
                })
            };
            let viewport = picture.and_then(|picture| Viewport::new(window_size, picture).ok());
            let mut data = lock(&self.0);
            if data.viewport != Some(viewport)
                && let Some(sender) = data.sender.as_ref()
            {
                match sender.send(Command::VideoViewport(viewport)) {
                    Ok(()) => data.viewport = Some(viewport),
                    Err(error) => {
                        drop(data);
                        crate::diagnostics::report(app, error);
                    }
                }
            }
        }
        if exiting {
            app.invoke_focus_player();
        }
        if entering {
            app.global::<riina_ui::PlayerSidebarState>().set_sidebar(0);
            app.global::<riina_ui::PlayerSidebarState>()
                .set_leading_sidebar(0);
            app.global::<riina_ui::PlayerOsdState>()
                .set_seek_osd_visible(false);
            app.global::<riina_ui::PlayerOsdState>()
                .set_video_osd_visible(false);
        }
        if let Some(rectangle) = rectangle {
            app.global::<riina_ui::PlayerCropState>()
                .set_crop_description(
                    format!(
                        "({}, {}) ({}×{})",
                        rectangle.x, rectangle.y, rectangle.width, rectangle.height
                    )
                    .into(),
                );
        }
        if let Some(screen) = screen {
            app.global::<riina_ui::PlayerCropState>()
                .set_crop_box_x(screen.x as f32);
            app.global::<riina_ui::PlayerCropState>()
                .set_crop_box_y(screen.y as f32);
            app.global::<riina_ui::PlayerCropState>()
                .set_crop_box_width(screen.width as f32);
            app.global::<riina_ui::PlayerCropState>()
                .set_crop_box_height(screen.height as f32);
        } else if delogo {
            app.global::<riina_ui::PlayerCropState>()
                .set_crop_box_width(0.0);
            app.global::<riina_ui::PlayerCropState>()
                .set_crop_box_height(0.0);
        }
    }

    fn begin(
        &self,
        app: &PlayerWindow,
        sender: &CommandSender,
        seek_gestures: &SeekGestures,
        delogo: bool,
    ) -> Result<(), String> {
        {
            let mut data = lock(&self.0);
            if data.session.is_some() {
                return Ok(());
            }
            let state = data.latest.as_ref().ok_or("Source video is unavailable")?;
            Self::projection(&data, app)?;
            let session = if delogo {
                Session::begin_delogo(state).map_err(|error| error.to_string())?
            } else {
                Session::begin(state).map_err(|error| error.to_string())?
            };
            let session = if seek_gestures.owns_pause(app, state) {
                session.resume_on_exit()
            } else {
                session
            };
            sender.send(Command::EnterCrop(session.clone()))?;
            seek_gestures.retire();
            data.rectangle = (!delogo).then(|| session.whole_source().into());
            data.session = Some(session);
            data.delogo = delogo;
            data.drag = None;
        }
        self.refresh(app);
        Ok(())
    }

    fn finish(
        &self,
        app: &PlayerWindow,
        sender: &CommandSender,
        confirm: bool,
    ) -> Result<(), String> {
        {
            let mut data = lock(&self.0);
            let Some(command) = Self::exit_command(&data, confirm)? else {
                return Ok(());
            };
            if app.get_native_video() {
                // Exit can resume a playing source. Restore its full picture
                // area first so that resumed frames do not use editor margins.
                sender.send(Command::VideoViewport(None))?;
            }
            sender.send(command)?;
            data.session = None;
            data.delogo = false;
            data.rectangle = None;
            data.drag = None;
        }
        self.refresh(app);
        Ok(())
    }

    fn exit_command(data: &Data, confirm: bool) -> Result<Option<Command>, String> {
        let Some(session) = data.session.as_ref() else {
            return Ok(None);
        };
        let state = data.latest.as_ref().ok_or("Source video is unavailable")?;
        if confirm && !session.ready(state) {
            return Err("The video is not ready for crop confirmation".into());
        }
        let rectangle = if confirm {
            let whole = session.whole_source();
            Some(
                data.rectangle
                    .ok_or("The crop selection is unavailable")?
                    .to_native((whole.width, whole.height))
                    .map_err(|error| error.to_string())?,
            )
        } else {
            None
        };
        session
            .exit_commands(state, rectangle)
            .map_err(|error| error.to_string())?;
        Ok(Some(Command::ExitCrop {
            session: session.clone(),
            rectangle,
        }))
    }

    fn request_finish(
        &self,
        app: &PlayerWindow,
        sender: &CommandSender,
        confirm: bool,
    ) -> Result<(), String> {
        let Some(command) = Self::exit_command(&lock(&self.0), confirm)? else {
            return Ok(());
        };
        let editor = self.clone();
        let sender = sender.clone();
        crate::player_ui::video_filter_compatibility::submit(app, command, move |app, command| {
            editor.finish(app, &sender, confirm && command.is_some())
        })
    }

    pub fn install(
        &self,
        app: &PlayerWindow,
        sender: CommandSender,
        seek_gestures: Rc<SeekGestures>,
    ) {
        lock(&self.0).sender = Some(sender.clone());
        self.install_edit_session(app, sender, seek_gestures);
        self.install_viewport(app);
        self.install_drag(app);
    }

    fn install_edit_session(
        &self,
        app: &PlayerWindow,
        sender: CommandSender,
        seek_gestures: Rc<SeekGestures>,
    ) {
        let editor = self.clone();
        let weak = app.as_weak();
        let begin_sender = sender.clone();
        let begin_seek_gestures = seek_gestures.clone();
        app.on_begin_custom_crop(move || {
            if let Some(app) = weak.upgrade()
                && let Err(error) = editor.begin(&app, &begin_sender, &begin_seek_gestures, false)
            {
                app.set_status(error.into());
            }
        });
        let editor = self.clone();
        let weak = app.as_weak();
        let delogo_sender = sender.clone();
        app.on_begin_delogo(move || {
            if let Some(app) = weak.upgrade()
                && let Err(error) = editor.begin(&app, &delogo_sender, &seek_gestures, true)
            {
                app.set_status(error.into());
            }
        });
        let editor = self.clone();
        let weak = app.as_weak();
        app.global::<riina_ui::PlayerCropState>()
            .on_finish_custom_crop(move |confirm| {
                if let Some(app) = weak.upgrade()
                    && let Err(error) = editor.request_finish(&app, &sender, confirm)
                {
                    app.set_status(error.into());
                }
            });
    }

    fn install_viewport(&self, app: &PlayerWindow) {
        let editor = self.clone();
        let weak = app.as_weak();
        app.on_crop_viewport_changed(move || {
            if let Some(app) = weak.upgrade() {
                editor.refresh(&app);
            }
        });
        let editor = self.clone();
        let weak = app.as_weak();
        app.global::<riina_ui::PlayerCropState>()
            .on_crop_preset(move |index| {
                if let Some(app) = weak.upgrade() {
                    {
                        let mut data = lock(&editor.0);
                        let Some(session) = data.session.as_ref() else {
                            return;
                        };
                        if data.delogo {
                            return;
                        }
                        let whole = session.whole_source();
                        let Some((w, h)) = usize::try_from(index)
                            .ok()
                            .and_then(|index| {
                                [
                                    (4.0, 3.0),
                                    (16.0, 9.0),
                                    (16.0, 10.0),
                                    (21.0, 9.0),
                                    (3.0, 2.0),
                                    (5.0, 4.0),
                                ]
                                .get(index)
                            })
                            .copied()
                        else {
                            return;
                        };
                        let ratio = w / h;
                        let width = f64::from(whole.width).min(f64::from(whole.height) * ratio);
                        let height = f64::from(whole.height).min(f64::from(whole.width) / ratio);
                        data.rectangle = Some(SourceRect {
                            x: (f64::from(whole.width) - width) / 2.0,
                            y: (f64::from(whole.height) - height) / 2.0,
                            width,
                            height,
                        });
                    }
                    editor.refresh(&app);
                }
            });
    }

    fn install_drag(&self, app: &PlayerWindow) {
        let editor = self.clone();
        let weak = app.as_weak();
        app.global::<riina_ui::PlayerCropState>()
            .on_begin_crop_drag(move |kind, x, y| {
                if let Some(app) = weak.upgrade()
                    && app.global::<riina_ui::PlayerCropState>().get_crop_ready()
                {
                    let mut data = lock(&editor.0);
                    if let Ok(projection) = Self::projection(&data, &app) {
                        let point = Point {
                            x: f64::from(x),
                            y: f64::from(y),
                        };
                        let content = projection.content();
                        let inside = point.x >= content.x
                            && point.x <= content.x + content.width
                            && point.y >= content.y
                            && point.y <= content.y + content.height;
                        if data.delogo && kind == 0 && inside {
                            data.drag = Drag::begin(
                                None,
                                point,
                                DisplayRect {
                                    x: point.x,
                                    y: point.y,
                                    width: 0.0,
                                    height: 0.0,
                                },
                            )
                            .ok();
                        } else if let Some(rectangle) = data.rectangle
                            && let Ok(screen) = projection.project_continuous(rectangle)
                            && ((1..=4).contains(&kind) || inside)
                        {
                            let edge = match kind {
                                0 => None,
                                1 => Some(Edge::Left),
                                2 => Some(Edge::Right),
                                3 => Some(Edge::Top),
                                4 => Some(Edge::Bottom),
                                _ => return,
                            };
                            data.drag = Drag::begin(edge, point, screen).ok();
                        }
                    }
                }
            });
        let editor = self.clone();
        let weak = app.as_weak();
        app.global::<riina_ui::PlayerCropState>()
            .on_move_crop_drag(move |x, y| {
                if let Some(app) = weak.upgrade() {
                    {
                        let mut data = lock(&editor.0);
                        if let Some(drag) = data.drag
                            && let Ok(projection) = Self::projection(&data, &app)
                        {
                            let point = Point {
                                x: f64::from(x),
                                y: f64::from(y),
                            };
                            if let Ok((start, end)) = drag.points(point)
                                && let Ok(rectangle) = projection.select_continuous(start, end)
                            {
                                data.rectangle = Some(rectangle);
                            }
                        }
                    }
                    editor.refresh(&app);
                }
            });
        let editor = self.clone();
        app.global::<riina_ui::PlayerCropState>()
            .on_end_crop_drag(move || {
                lock(&editor.0).drag = None;
            });
    }
}
