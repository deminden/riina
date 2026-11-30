use crate::{PlayerWindow, window_aspect::MediaResize};
use riina_core::{Playback, VideoParameters};

pub(super) fn decoded_video(state: &Playback) -> Option<&VideoParameters> {
    state
        .video
        .as_ref()
        .filter(|video| state.phase.has_loaded_file() && video.w > 0 && video.h > 0)
}

/// Display dimensions before the final renderer scales the frame to the viewport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct VideoWindowGeometry {
    width: u32,
    height: u32,
    rotation: i32,
}

impl VideoWindowGeometry {
    pub(super) fn observe(state: &Playback) -> Option<Self> {
        // The output may belong to a subtitle canvas. Require decoded video
        // as well, and wait for the output so startup filters affect opening size.
        let decoded = decoded_video(state)?;
        // Like mpv's dwidth/dheight, this includes filters and pixel shape.
        let output = state.video_output.as_ref()?;
        let width = output.dw.filter(|size| *size > 0).unwrap_or(output.w);
        let height = output.dh.filter(|size| *size > 0).unwrap_or(output.h);
        if width == 0 || height == 0 {
            return None;
        }
        let rotation = output
            .rotate
            .or(decoded.rotate)
            .or(state.video_rotation)
            .unwrap_or_default()
            .rem_euclid(360) as i32;
        Some(Self {
            width,
            height,
            rotation,
        })
    }

    pub(super) fn aspect(self) -> f64 {
        let (width, height) = oriented(self.width, self.height, self.rotation);
        f64::from(width) / f64::from(height)
    }

    pub(super) fn project(self, app: &PlayerWindow) -> Option<MediaResize> {
        let previous = (
            app.get_video_window_width(),
            app.get_video_window_height(),
            app.get_video_window_rotation(),
        );
        let width = self.width as f32;
        let height = self.height as f32;
        app.set_video_window_width(width);
        app.set_video_window_height(height);
        app.set_video_window_rotation(self.rotation);
        resize_kind(previous, (width, height, self.rotation))
    }
}

fn oriented<T>(width: T, height: T, rotation: i32) -> (T, T) {
    if rotation.rem_euclid(180) == 90 {
        (height, width)
    } else {
        (width, height)
    }
}

fn resize_kind(
    (old_width, old_height, old_rotation): (f32, f32, i32),
    (width, height, rotation): (f32, f32, i32),
) -> Option<MediaResize> {
    if old_width <= 0.0 || old_height <= 0.0 {
        Some(MediaResize::Open)
    } else {
        (oriented(old_width, old_height, old_rotation) != oriented(width, height, rotation))
            .then_some(MediaResize::Reconfigure)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_core::Phase;

    fn video(w: u32, h: u32, dw: u32, dh: u32, rotate: i64) -> VideoParameters {
        serde_json::from_value(
            serde_json::json!({ "w": w, "h": h, "dw": dw, "dh": dh, "rotate": rotate }),
        )
        .unwrap()
    }

    #[test]
    fn real_video_uses_filtered_display_size_and_effective_rotation() {
        let state = Playback {
            phase: Phase::Paused,
            video: Some(video(640, 360, 640, 360, 90)),
            video_output: Some(video(960, 540, 1080, 540, 270)),
            video_target: Some(video(2700, 1500, 2700, 1500, 0)),
            video_rotation: Some(180),
            ..Playback::default()
        };
        let geometry = VideoWindowGeometry::observe(&state).unwrap();
        assert_eq!(
            geometry,
            VideoWindowGeometry {
                width: 1080,
                height: 540,
                rotation: 270
            }
        );
        assert_eq!(geometry.aspect(), 0.5);

        let state = Playback {
            video_output: Some(video(960, 540, 0, 0, 0)),
            ..state
        };
        assert_eq!(VideoWindowGeometry::observe(&state).unwrap().width, 960);
    }

    #[test]
    fn natural_size_waits_for_both_video_and_filtered_output() {
        let mut state = Playback {
            phase: Phase::Paused,
            video_target: Some(video(2700, 1500, 2700, 1500, 0)),
            ..Playback::default()
        };
        assert_eq!(VideoWindowGeometry::observe(&state), None);
        state.video_output = Some(video(960, 600, 960, 600, 0));
        assert_eq!(VideoWindowGeometry::observe(&state), None);
        let output = state.video_output.take();
        state.video = Some(video(320, 180, 320, 180, 0));
        assert_eq!(VideoWindowGeometry::observe(&state), None);
        state.video_output = output;
        assert!(VideoWindowGeometry::observe(&state).is_some());

        for phase in [Phase::Loading, Phase::Stopped, Phase::Failed] {
            state.phase = phase;
            assert_eq!(VideoWindowGeometry::observe(&state), None);
        }
    }

    #[test]
    fn resize_considers_oriented_dimensions_even_when_aspect_matches() {
        assert_eq!(
            resize_kind((0.0, 0.0, 0), (640.0, 360.0, 0)),
            Some(MediaResize::Open)
        );
        assert_eq!(
            resize_kind((640.0, 360.0, 0), (960.0, 540.0, 0)),
            Some(MediaResize::Reconfigure)
        );
        assert_eq!(
            resize_kind((960.0, 540.0, 0), (960.0, 540.0, 90)),
            Some(MediaResize::Reconfigure)
        );
        assert_eq!(resize_kind((960.0, 540.0, 90), (960.0, 540.0, 270)), None);
        assert_eq!(resize_kind((960.0, 540.0, 90), (540.0, 960.0, 0)), None);
    }
}
