//! Classify a drop before changing the receiving player's playback request.
use super::MediaOpenError;
use super::{ObserverId, open_prepared_command};
use crate::{PlayerWindow, background, diagnostics, file_selection};
use riina_core::{Command, media_reference::is_network_url_candidate};
use riina_mpv::CommandSender;
use slint::ComponentHandle;
use std::{
    ffi::{OsStr, OsString},
    path::Path,
    sync::atomic::Ordering,
};

pub(crate) fn dropped(
    app: &PlayerWindow,
    paths: Vec<OsString>,
    media: Option<u64>,
    sender: CommandSender,
) {
    if let Some(filter) = dropped_lut(&paths) {
        if let Err(error) = filter.and_then(|filter| {
            crate::player_ui::video_filter_compatibility::send(
                app,
                &sender,
                Command::AddVideoFilter(filter),
            )
            .map_err(|error| MediaOpenError::Player(error.to_string()))
        }) {
            diagnostics::report(app, error.to_string());
        }
        return;
    }

    let request = app.get_media_request_generation();
    let observer = ObserverId::for_window(app);
    let cancelled = observer
        .map(ObserverId::begin_drop_preparation)
        .unwrap_or_default();
    let player = app.as_weak();
    if let Err(error) = background::spawn_named("media-drop-preparation", move || {
        let result = prepare_drop(paths, || cancelled.load(Ordering::Relaxed));
        // A closed destination has no recipient for the prepared drop.
        let _ = background::to_ui(player, move |app| {
            if cancelled.load(Ordering::Relaxed) || app.get_media_request_generation() != request {
                return;
            }
            let result = result.and_then(|drop| drop.apply(&app, &sender, media, observer));
            if let Err(error) = result {
                diagnostics::report(&app, error.to_string());
            }
        });
    }) {
        diagnostics::report(app, format!("Could not prepare the drop: {error}"));
    }
}

#[derive(Debug, PartialEq)]
enum Drop {
    Play(Vec<String>),
    Subtitles(Vec<String>),
}

impl Drop {
    fn apply(
        self,
        app: &PlayerWindow,
        sender: &CommandSender,
        media: Option<u64>,
        observer: Option<ObserverId>,
    ) -> Result<(), MediaOpenError> {
        match self {
            Self::Play(paths) => {
                let generation = super::invalidate(app);
                crate::diagnostics::notice(app, "Opening…");
                open_prepared_command(app, sender, Command::OpenFiles(paths), observer, generation)
            }
            Self::Subtitles(paths) => {
                let generation = media.ok_or("Open a media file before dropping subtitles")?;
                sender
                    .send_for_media(
                        generation,
                        Command::AddSubtitlesForMedia { generation, paths },
                    )
                    .map_err(MediaOpenError::Engine)
            }
        }
    }
}

fn prepare_drop(
    paths: Vec<OsString>,
    cancelled: impl Fn() -> bool,
) -> Result<Drop, MediaOpenError> {
    let paths = paths
        .into_iter()
        .map(OsString::into_string)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "A media path contains invalid Unicode")?;
    let paths = file_selection::resolve_selection(paths, &cancelled)?;
    let playable = file_selection::prepare_resolved(paths.clone(), true, &cancelled)?;
    if !playable.is_empty() {
        return Ok(Drop::Play(playable));
    }
    let subtitles = paths
        .into_iter()
        .take_while(|_| !cancelled())
        .filter(|path| !is_network_url_candidate(path))
        .filter(|path| riina_core::file_selection::is_supported_subtitle(path))
        .collect::<Vec<_>>();
    if cancelled() {
        return Err(MediaOpenError::Cancelled);
    }
    if subtitles.is_empty() {
        return Err("No playable files were found".into());
    }
    Ok(Drop::Subtitles(subtitles))
}

fn dropped_lut(paths: &[OsString]) -> Option<Result<String, MediaOpenError>> {
    let [path] = paths else { return None };
    if path.to_str().is_some_and(is_network_url_candidate) {
        return None;
    }
    let decoded = path.to_str().and_then(file_selection::local_url_path);
    let path = decoded.as_deref().map(OsStr::new).unwrap_or(path);
    let extension = Path::new(path).extension()?;
    if !["3dl", "cube", "dat", "m3d"]
        .iter()
        .any(|expected| extension.eq_ignore_ascii_case(expected))
    {
        return None;
    }
    Some(
        path.to_str()
            .ok_or(MediaOpenError::Rejected(
                "The 3D LUT path contains invalid Unicode",
            ))
            .and_then(|path| {
                riina_core::video_filters::quick_lut_filter(path).map_err(MediaOpenError::Lut)
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playable_drops_open_their_media_and_subtitle_only_drops_keep_the_current_file() {
        for paths in [
            vec!["Café 2.mkv"],
            vec!["https://example.test/live"],
            vec!["Café 2.mkv", "Café 10.mkv"],
        ] {
            let expected = paths.iter().map(|path| (*path).to_owned()).collect();
            let paths = paths
                .into_iter()
                .map(OsString::from)
                .chain([OsString::from("captions.srt")]);
            assert_eq!(
                prepare_drop(paths.collect(), || false).map_err(|error| error.to_string()),
                Ok(Drop::Play(expected))
            );
        }
        assert_eq!(
            prepare_drop(
                vec![
                    "captions.srt".into(),
                    "file:///bad%00.mkv".into(),
                    "second.ass".into(),
                ],
                || false,
            )
            .map_err(|error| error.to_string()),
            Ok(Drop::Subtitles(vec![
                "captions.srt".into(),
                "second.ass".into()
            ]))
        );
    }

    #[test]
    fn subtitle_attachment_preserves_the_open_request_and_uses_the_captured_media() {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new().unwrap();
        app.set_media_request_generation(31);
        let (sender, recording) = CommandSender::recording(2);
        let subtitles = vec!["captions.srt".into(), "dialogue.ass".into()];
        assert!(
            Drop::Subtitles(subtitles.clone())
                .apply(&app, &sender, None, None)
                .is_err()
        );
        Drop::Subtitles(subtitles.clone())
            .apply(&app, &sender, Some(42), None)
            .unwrap();
        assert_eq!(app.get_media_request_generation(), 31);
        assert_eq!(
            recording.commands.try_recv(),
            Ok(Command::AddSubtitlesForMedia {
                generation: 42,
                paths: subtitles
            })
        );
        assert!(recording.commands.try_recv().is_err());
    }

    #[test]
    fn a_single_lut_drop_builds_a_filter_without_replacing_media() {
        i_slint_backend_testing::init_no_event_loop();
        let app = PlayerWindow::new().unwrap();
        let (sender, commands) = CommandSender::recording(2);
        let drop = OsString::from("Filter [café], tint.CUBE");
        let before = app.get_media_request_generation();
        dropped(&app, vec![drop.clone()], None, sender);
        assert_eq!(app.get_media_request_generation(), before);
        assert_eq!(
            commands.commands.try_recv(),
            Ok(Command::AddVideoFilter(
                riina_core::video_filters::quick_lut_filter(drop.to_str().unwrap()).unwrap()
            ))
        );
        assert!(commands.commands.try_recv().is_err());
        assert!(dropped_lut(&[drop, "video.mkv".into()]).is_none());
        for path in ["look.3dl", "look.dat", "look.m3d"] {
            assert!(dropped_lut(&[path.into()]).is_some_and(|filter| filter.is_ok()));
        }
    }

    #[test]
    fn file_urls_drop_subtitles_and_luts_as_local_paths() -> Result<(), Box<dyn std::error::Error>>
    {
        let temp = riina_test_support::TempDir::new("drop-file-urls")?;
        let subtitle = temp.path().join("Captions #2.srt");
        let lut = temp.path().join("Look #2.cube");
        let local_url = |path: &Path| {
            url::Url::from_file_path(path)
                .map(|url| {
                    OsString::from(url.to_string().replacen("file://", "file://localhost", 1))
                })
                .map_err(|()| "Could not make the fixture's file URL")
        };
        let expected = Drop::Subtitles(vec![subtitle.to_string_lossy().into_owned()]);
        assert_eq!(
            prepare_drop(vec![local_url(&subtitle)?], || false)?,
            expected
        );
        assert_eq!(
            dropped_lut(&[local_url(&lut)?]).transpose()?,
            Some(riina_core::video_filters::quick_lut_filter(
                &lut.to_string_lossy()
            )?)
        );
        Ok(())
    }
}
