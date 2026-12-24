//! Decide how long the last picture of one video hides the start of the next.
use riina_core::{Phase, Playback, TrackKind};
use std::time::{Duration, Instant};

/// Give up on a picture that never arrives.
const INCOMING_COVER_LIMIT: Duration = Duration::from_secs(3);
/// Windows composes a presented picture a few refreshes later.
const INCOMING_PICTURE_SETTLES_FOR: Duration = Duration::from_millis(50);
const OUTGOING_CAPTURE_LEAD_SECONDS: f64 = 1.25;
const OUTGOING_COVER_LEAD_SECONDS: f64 = 0.45;
const OUTGOING_CAPTURE_RETRY: Duration = Duration::from_millis(240);

pub fn outgoing_capture_due(
    playback: &Playback,
    captured_generation: Option<u64>,
    last_attempt: Option<(u64, Instant)>,
    now: Instant,
) -> bool {
    if playback.phase != Phase::Playing
        || playback.video.is_none()
        || captured_generation == Some(playback.generation)
        || !playback
            .duration
            .zip(playback.position)
            .is_some_and(|(duration, position)| {
                duration > 0.0 && duration - position <= OUTGOING_CAPTURE_LEAD_SECONDS
            })
    {
        return false;
    }
    last_attempt.is_none_or(|(generation, attempted_at)| {
        generation != playback.generation
            || now.duration_since(attempted_at) >= OUTGOING_CAPTURE_RETRY
    })
}

pub fn incoming_has_video(playback: &Playback) -> bool {
    playback.video.is_some()
        || playback
            .tracks
            .iter()
            .any(|track| track.kind == TrackKind::Video && !track.albumart)
}

/// Whether a newer file has opened beneath the retained picture.
pub(crate) fn awaits_release(playback: &Playback, released_generation: Option<u64>) -> bool {
    released_generation != Some(playback.generation)
        && playback
            .transition_frame
            .generation
            .is_some_and(|outgoing| outgoing < playback.generation)
        && matches!(
            playback.phase,
            Phase::Playing | Phase::Paused | Phase::Seeking | Phase::Buffering
        )
}

/// Nothing hides an opened file forever, but a slow stream can take its time.
pub(crate) fn cover_expired(playback: &Playback, now: Instant) -> bool {
    playback.phase != Phase::Buffering && !within_cover_limit(playback, now)
}

/// mpv reports the first picture only after its output has shown it. A black
/// opening shot therefore counts like any other.
pub(crate) fn incoming_picture_settled(playback: &Playback, now: Instant) -> bool {
    playback
        .first_picture_at()
        .is_some_and(|shown| now.saturating_duration_since(shown) >= INCOMING_PICTURE_SETTLES_FOR)
}

fn within_cover_limit(playback: &Playback, now: Instant) -> bool {
    playback.incoming_transition_started_at.map_or_else(
        || {
            playback
                .position
                .is_none_or(|position| position <= INCOMING_COVER_LIMIT.as_secs_f64())
        },
        |started_at| now.saturating_duration_since(started_at) <= INCOMING_COVER_LIMIT,
    )
}

pub(crate) fn should_display(
    playback: &Playback,
    playlist_auto_play_next: bool,
    released_generation: Option<u64>,
) -> bool {
    should_display_at(
        playback,
        playlist_auto_play_next,
        released_generation,
        Instant::now(),
    )
}

fn should_display_at(
    playback: &Playback,
    playlist_auto_play_next: bool,
    released_generation: Option<u64>,
    now: Instant,
) -> bool {
    let Some(outgoing_generation) = playback.transition_frame.generation else {
        return false;
    };
    if playback.transition_frame.frame.is_none() {
        return false;
    }

    let remaining = playback
        .duration
        .zip(playback.position)
        .map(|(duration, position)| duration - position);
    let near_end = playback.phase == Phase::Playing
        && remaining.is_some_and(|remaining| (0.0..=0.12).contains(&remaining));
    let has_autoplay_successor = playlist_auto_play_next
        && playback
            .playlist
            .current_index()
            .is_some_and(|current| current + 1 < playback.playlist.len());
    // Put the retained frame over the native output before mpv starts replacing
    // its D3D swap chain. The short early hold only applies when autoplay has a
    // successor, so the final frame of a last playlist item remains untouched.
    let handoff_early = playback.phase == Phase::Playing
        && has_autoplay_successor
        && remaining
            .is_some_and(|remaining| (0.0..=OUTGOING_COVER_LEAD_SECONDS).contains(&remaining));
    let incoming = if playback.generation > outgoing_generation
        && released_generation != Some(playback.generation)
    {
        let incoming_has_video = incoming_has_video(playback);
        if playback.phase == Phase::Loading {
            true
        } else if playback.phase == Phase::Buffering {
            incoming_has_video
                || (!playback.track_list_observed && within_cover_limit(playback, now))
        } else if matches!(playback.phase, Phase::Ended | Phase::Stopped) {
            // Some playlist engines report the next START_FILE before the
            // previous END_FILE. That late end notification can temporarily
            // overwrite the incoming phase even though its decoder is still
            // opening. Keep the handoff cover through that event-order gap.
            within_cover_limit(playback, now)
                && (incoming_has_video || !playback.track_list_observed)
        } else if matches!(
            playback.phase,
            Phase::Playing | Phase::Paused | Phase::Seeking
        ) {
            // Metadata and time-pos can advance before the new picture is on
            // screen, so an ordinary playback report does not end the cover.
            (incoming_has_video || !playback.track_list_observed)
                && within_cover_limit(playback, now)
        } else {
            false
        }
    } else {
        false
    };

    // mpv clears time-pos before it announces the next item in some playlists.
    let between_playlist_items = playback.generation == outgoing_generation
        && playback.phase == Phase::Playing
        && playback.position.is_none();
    let current_playlist_index = playback.playlist.current_index();
    let waiting_for_playlist_advance = playback.phase == Phase::Ended
        && playlist_auto_play_next
        && current_playlist_index.is_some_and(|index| index + 1 < playback.playlist.len());

    near_end || handoff_early || incoming || between_playlist_items || waiting_for_playlist_advance
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use riina_core::{CapturedFrame, Phase, Playback, PlaylistEntry, VideoParameters};

    use super::{awaits_release, cover_expired, incoming_picture_settled, outgoing_capture_due};

    fn should_display(playback: &Playback, auto_play_next: bool) -> bool {
        super::should_display(playback, auto_play_next, None)
    }

    fn should_display_at(playback: &Playback, auto_play_next: bool, now: Instant) -> bool {
        super::should_display_at(playback, auto_play_next, None, now)
    }

    fn frame() -> Arc<CapturedFrame> {
        Arc::new(CapturedFrame::new(2, 1, 8, &[40, 80, 120, 255, 40, 80, 120, 255]).unwrap())
    }

    fn video() -> VideoParameters {
        VideoParameters {
            pixelformat: None,
            w: 640,
            h: 360,
            dw: None,
            dh: None,
            rotate: None,
            colormatrix: None,
            colorlevels: None,
            primaries: None,
            gamma: None,
            max_luma: None,
            min_luma: None,
            signal_peak: None,
        }
    }

    fn outgoing() -> Playback {
        Playback {
            generation: 4,
            phase: Phase::Playing,
            position: Some(4.9),
            duration: Some(5.0),
            video: Some(video()),
            transition_frame: riina_core::FrameSlot {
                frame: Some(frame()),
                generation: Some(4),
                ..Default::default()
            },
            ..Playback::default()
        }
    }

    #[test]
    fn outgoing_frame_covers_final_eof_window() {
        assert!(should_display(&outgoing(), true));
    }

    #[test]
    fn outgoing_frame_covers_autoplay_handoff_before_native_output_changes() {
        let mut state = outgoing();
        state.position = Some(4.6);
        state.playlist = vec![
            PlaylistEntry {
                id: 1,
                filename: "outgoing.mkv".into(),
                title: None,
                current: true,
                playing: true,
            },
            PlaylistEntry {
                id: 2,
                filename: "incoming.mkv".into(),
                title: None,
                current: false,
                playing: false,
            },
        ]
        .into();

        assert!(should_display(&state, true));
        assert!(!should_display(&state, false));

        state.position = Some(4.54);
        assert!(!should_display(&state, true));
    }

    #[test]
    fn outgoing_capture_retries_until_a_reply_confirms_the_frame() {
        let state = outgoing();
        let now = Instant::now();
        assert!(outgoing_capture_due(&state, None, None, now));
        assert!(!outgoing_capture_due(
            &state,
            None,
            Some((state.generation, now)),
            now + Duration::from_millis(239),
        ));
        assert!(outgoing_capture_due(
            &state,
            None,
            Some((state.generation, now)),
            now + Duration::from_millis(240),
        ));
        assert!(!outgoing_capture_due(
            &state,
            Some(state.generation),
            None,
            now,
        ));
    }

    #[test]
    fn outgoing_frame_waits_for_the_incoming_picture() {
        let mut state = outgoing();
        state.generation = 5;
        state.position = Some(0.125);
        assert!(should_display(&state, true));
        state.position = Some(0.75);
        assert!(should_display(&state, true));
        state.position = Some(3.001);
        assert!(!should_display(&state, true));
    }

    #[test]
    fn a_shown_picture_ends_the_cover_once_the_window_releases_it() {
        let now = Instant::now();
        let mut state = outgoing();
        state.generation = 5;
        state.position = Some(0.0);
        state.incoming_transition_started_at = Some(now);
        assert!(awaits_release(&state, Some(4)));
        assert!(!cover_expired(&state, now));
        assert!(!incoming_picture_settled(&state, now));

        state.file_feedback = riina_core::FileFeedback::Restarted(now);
        assert!(!incoming_picture_settled(&state, now));
        assert!(incoming_picture_settled(
            &state,
            now + Duration::from_millis(50)
        ));
        // The sampler also waits for the native window before it releases.
        assert!(super::should_display_at(&state, true, Some(4), now));
        assert!(!super::should_display_at(&state, true, Some(5), now));
        assert!(!awaits_release(&state, Some(5)));
        assert!(cover_expired(&state, now + Duration::from_secs(4)));
        state.phase = Phase::Buffering;
        assert!(!cover_expired(&state, now + Duration::from_secs(4)));
    }

    #[test]
    fn incoming_cover_timeout_uses_wall_clock_for_resumed_media() {
        let now = std::time::Instant::now();
        let mut state = outgoing();
        state.generation = 5;
        state.phase = Phase::Playing;
        state.position = Some(70.0);
        state.duration = Some(120.0);
        state.incoming_transition_started_at = Some(now - Duration::from_millis(2_990));

        assert!(should_display_at(&state, true, now));
        assert!(!should_display_at(
            &state,
            true,
            now + Duration::from_millis(20)
        ));
    }

    #[test]
    fn incoming_cover_waits_while_video_metadata_is_not_observed() {
        let now = std::time::Instant::now();
        let mut state = outgoing();
        state.generation = 5;
        state.phase = Phase::Playing;
        state.position = Some(0.0);
        state.video = None;
        state.incoming_transition_started_at = Some(now - Duration::from_secs(1));

        assert!(should_display_at(&state, true, now));
        state.track_list_observed = true;
        assert!(!should_display_at(&state, true, now));
    }

    #[test]
    fn late_end_file_event_does_not_drop_the_cover_for_an_opening_successor() {
        let now = Instant::now();
        let mut state = outgoing();
        state.generation = 5;
        state.phase = Phase::Ended;
        state.position = None;
        state.incoming_transition_started_at = Some(now);

        assert!(should_display_at(&state, true, now));
        assert!(!should_display_at(
            &state,
            true,
            now + Duration::from_secs(4)
        ));
    }

    #[test]
    fn transient_stopped_event_does_not_drop_the_cover_before_successor_metadata() {
        let now = Instant::now();
        let mut state = outgoing();
        state.generation = 5;
        state.phase = Phase::Stopped;
        state.position = None;
        state.incoming_transition_started_at = Some(now);

        assert!(should_display_at(&state, true, now));
        state.video = None;
        state.track_list_observed = true;
        assert!(!should_display_at(&state, true, now));
    }

    #[test]
    fn playing_frame_metadata_does_not_release_the_transition_cover_early() {
        let mut state = outgoing();
        state.generation = 5;
        state.position = Some(0.1);
        state.video_frame_info = Some(riina_core::VideoFrameInfo {
            interlaced: Some(false),
            top_field_first: None,
        });
        assert!(should_display(&state, true));
        state.paused = true;
        assert!(should_display(&state, true));
    }

    #[test]
    fn frame_survives_buffering_and_end_file_until_an_autoplay_successor() {
        let mut state = outgoing();
        state.generation = 5;
        state.phase = Phase::Buffering;
        state.position = Some(0.5);
        assert!(should_display(&state, true));

        state = outgoing();
        state.phase = Phase::Ended;
        state.position = None;
        state.playlist = vec![
            PlaylistEntry {
                id: 1,
                filename: "outgoing.mkv".into(),
                title: None,
                current: true,
                playing: false,
            },
            PlaylistEntry {
                id: 2,
                filename: "incoming.mkv".into(),
                title: None,
                current: false,
                playing: false,
            },
        ]
        .into();
        assert!(should_display(&state, true));
        assert!(!should_display(&state, false));
        let mut rows = state.playlist.to_vec();
        rows.pop();
        state.playlist = rows.into();
        assert!(!should_display(&state, true));
    }

    #[test]
    fn an_audio_only_successor_does_not_keep_a_video_overlay_after_start() {
        let mut state = outgoing();
        state.generation = 5;
        state.phase = Phase::Playing;
        state.position = Some(0.0);
        state.video = None;
        state.track_list_observed = true;
        assert!(!should_display(&state, true));
    }
}
