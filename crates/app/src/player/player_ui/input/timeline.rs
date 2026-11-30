//! Main and compact player timeline input shares one media-bound drag.
use super::{
    super::context::{PlayerContext, bind},
    SeekGestures,
};
use crate::PlayerWindow;
use riina_core::{AbLoopPoint, Command, sync::lock};
use riina_ui::{PlayerControlActions, PlayerCropState, PlayerDialogState, TimelineGesture};
use slint::ComponentHandle;
use std::rc::Rc;

pub(in crate::player::player_ui) fn install(
    app: &PlayerWindow,
    context: &PlayerContext,
    gestures: Rc<SeekGestures>,
) {
    let actions = app.global::<PlayerControlActions>();
    let tracking = gestures.clone();
    bind!(context, actions, on_timeline_gesture, |ctx, action| {
        let Some(app) = ctx.app() else { return };
        match action {
            TimelineGesture::Finished => tracking.end_pointer(&app, ctx.commands(), ctx.playback()),
            TimelineGesture::Playhead | TimelineGesture::LoopPoint if accepts_input(&app) => {
                tracking.start_pointer(
                    &app,
                    ctx.commands(),
                    ctx.playback(),
                    action == TimelineGesture::Playhead,
                );
            }
            _ => {}
        }
    });

    let playhead = gestures.clone();
    bind!(context, actions, on_seek_timeline, |ctx, fraction| {
        if fraction.is_finite() {
            send(
                &ctx,
                &playhead,
                Command::SeekTimeline {
                    fraction: f64::from(fraction),
                    exact: ctx.preferences().timeline_seek_exact(),
                },
            );
        }
    });

    bind!(
        context,
        actions,
        on_set_ab_loop_point,
        |ctx, point, seconds| {
            let point = match point {
                0 => AbLoopPoint::A,
                1 => AbLoopPoint::B,
                _ => return,
            };
            if seconds.is_finite() {
                send(
                    &ctx,
                    &gestures,
                    Command::SetAbLoopPoint {
                        point,
                        value: Some(f64::from(seconds)),
                    },
                );
            }
        }
    );
}

fn accepts_input(app: &PlayerWindow) -> bool {
    app.get_loaded()
        && !app.global::<PlayerCropState>().get_crop_editing()
        && !app.global::<PlayerDialogState>().get_dialog_open()
}

fn send(ctx: &PlayerContext, gestures: &SeekGestures, command: Command) {
    let Some(app) = ctx.app() else { return };
    if !accepts_input(&app) {
        return;
    }
    let target = gestures.timeline_target(&app, &lock(ctx.playback()));
    if let Some(generation) = target {
        ctx.activity();
        if let Err(error) = ctx.commands().send_for_media(generation, command) {
            ctx.report(error);
        }
    }
}
