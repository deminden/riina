use crate::{PlayerWindow, window_aspect::MediaResize};
use riina_core::{FileFeedback, Playback, TrackKind, VideoParameters, window_aspect::PixelSize};

pub(super) fn decoded_video(state: &Playback) -> Option<&VideoParameters> {
    state
        .video
        .as_ref()
        .filter(|video| state.phase.has_loaded_file() && video.w > 0 && video.h > 0)
}

/// The main window uses decoded display dimensions or the pinned audio canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WindowMediaGeometry {
    Video {
        width: u32,
        height: u32,
        rotation: i32,
    },
    AudioOnly,
}

impl WindowMediaGeometry {
    pub(super) fn observe(state: &Playback) -> Option<Self> {
        if state.phase.has_loaded_file()
            && state.track_list_observed
            && state.file_feedback != FileFeedback::Loading
        {
            let mut audio = false;
            let mut video = false;
            for track in state.tracks.iter().filter(|track| track.selected) {
                audio |= track.kind == TrackKind::Audio;
                video |= track.kind == TrackKind::Video;
            }
            if audio && !video {
                // A subtitle-only canvas can keep output parameters after
                // video has been deselected. Use the confirmed track state.
                return Some(Self::AudioOnly);
            }
        }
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
        Some(Self::Video {
            width,
            height,
            rotation,
        })
    }

    pub(super) fn aspect(self) -> f64 {
        let PixelSize { width, height } = self.oriented_size();
        f64::from(width) / f64::from(height)
    }

    pub(super) fn project(self, app: &PlayerWindow) {
        let Frame {
            width,
            height,
            rotation,
        } = self.dimensions();
        app.set_video_window_width(width as f32);
        app.set_video_window_height(height as f32);
        app.set_video_window_rotation(rotation);
    }

    pub(super) fn resize_from(self, previous: Option<Self>) -> Option<MediaResize> {
        let Some(previous) = previous else {
            return Some(MediaResize::Open);
        };
        (std::mem::discriminant(&previous) != std::mem::discriminant(&self)
            || previous.oriented_size() != self.oriented_size())
        .then_some(MediaResize::Reconfigure)
    }

    fn dimensions(self) -> Frame {
        match self {
            Self::Video {
                width,
                height,
                rotation,
            } => Frame {
                width,
                height,
                rotation,
            },
            // IINA's AppData supplies these dimensions when there is no video.
            Self::AudioOnly => Frame {
                width: 640,
                height: 360,
                rotation: 0,
            },
        }
    }

    fn oriented_size(self) -> PixelSize {
        let Frame {
            width,
            height,
            rotation,
        } = self.dimensions();
        if rotation.rem_euclid(180) == 90 {
            PixelSize {
                width: height,
                height: width,
            }
        } else {
            PixelSize { width, height }
        }
    }
}

/// The stored video frame size and its clockwise rotation in degrees.
#[derive(Debug, PartialEq, Eq)]
struct Frame {
    width: u32,
    height: u32,
    rotation: i32,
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
        let geometry = WindowMediaGeometry::observe(&state).unwrap();
        assert_eq!(
            geometry,
            WindowMediaGeometry::Video {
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
        assert_eq!(
            WindowMediaGeometry::observe(&state)
                .unwrap()
                .dimensions()
                .width,
            960
        );
    }

    #[test]
    fn natural_size_waits_for_both_video_and_filtered_output() {
        let mut state = Playback {
            phase: Phase::Paused,
            video_target: Some(video(2700, 1500, 2700, 1500, 0)),
            ..Playback::default()
        };
        assert_eq!(WindowMediaGeometry::observe(&state), None);
        state.video_output = Some(video(960, 600, 960, 600, 0));
        assert_eq!(WindowMediaGeometry::observe(&state), None);
        let output = state.video_output.take();
        state.video = Some(video(320, 180, 320, 180, 0));
        assert_eq!(WindowMediaGeometry::observe(&state), None);
        state.video_output = output;
        assert!(WindowMediaGeometry::observe(&state).is_some());

        for phase in [Phase::Loading, Phase::Stopped, Phase::Failed] {
            state.phase = phase;
            assert_eq!(WindowMediaGeometry::observe(&state), None);
        }
    }

    #[test]
    fn confirmed_audio_uses_the_pinned_canvas_instead_of_renderer_output() {
        let tracks = serde_json::from_value::<Vec<riina_core::Track>>(serde_json::json!([
            { "id": 1, "type": "video", "selected": false },
            { "id": 1, "type": "audio", "selected": true }
        ]))
        .unwrap();
        let mut state = Playback {
            phase: Phase::Paused,
            track_list_observed: true,
            tracks: tracks.into(),
            video_output: Some(video(960, 600, 960, 600, 0)),
            video_target: Some(video(2700, 1500, 2700, 1500, 0)),
            ..Playback::default()
        };
        let audio = WindowMediaGeometry::AudioOnly;
        assert_eq!(WindowMediaGeometry::observe(&state), Some(audio));
        assert_eq!(
            audio.dimensions(),
            Frame {
                width: 640,
                height: 360,
                rotation: 0
            }
        );
        state.file_feedback = FileFeedback::Loading;
        assert_eq!(WindowMediaGeometry::observe(&state), None);
    }

    #[test]
    fn resize_considers_oriented_dimensions_and_transitions_to_audio() {
        let video = |width, height, rotation| WindowMediaGeometry::Video {
            width,
            height,
            rotation,
        };
        let original = video(640, 360, 0);
        let larger = video(960, 540, 0);
        let rotated = video(960, 540, 90);
        let audio = WindowMediaGeometry::AudioOnly;
        assert_eq!(original.resize_from(None), Some(MediaResize::Open));
        assert_eq!(
            larger.resize_from(Some(original)),
            Some(MediaResize::Reconfigure)
        );
        assert_eq!(
            rotated.resize_from(Some(larger)),
            Some(MediaResize::Reconfigure)
        );
        assert_eq!(rotated.resize_from(Some(video(960, 540, 270))), None);
        assert_eq!(rotated.resize_from(Some(video(540, 960, 0))), None);
        assert_eq!(
            audio.resize_from(Some(original)),
            Some(MediaResize::Reconfigure)
        );
        assert_eq!(
            original.resize_from(Some(audio)),
            Some(MediaResize::Reconfigure)
        );
    }
}
