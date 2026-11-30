use super::*;
use riina_core::{Phase, Preferences, crop::VideoFilter, video_reflection::Axis};
use std::{cell::Cell, sync::Arc};

fn auto() -> Playback {
    Playback {
        generation: 3,
        phase: Phase::Paused,
        hardware_decoding: Some("auto".into()),
        video_filters: Some(Vec::new()),
        ..Playback::default()
    }
}

#[test]
fn decoder_warning_applies_to_additions_and_leaves_removals_alone() {
    let mut state = auto();
    let filter = "hflip".to_owned();
    let horizontal = Axis::Horizontal;
    assert!(requires_choice(
        &Command::AddVideoFilter(filter.clone()),
        &state
    ));
    assert!(requires_choice(
        &Command::ToggleVideoReflection(horizontal),
        &state
    ));
    assert!(requires_choice(
        &Command::ToggleVideoFilter(filter.clone()),
        &state
    ));
    assert!(!requires_choice(
        &Command::AddAudioFilter("volume=0.8".into()),
        &state
    ));
    assert!(!requires_choice(&Command::VideoCrop(None), &state));
    state.video_filters = Some(vec![VideoFilter {
        name: filter.clone(),
        label: Some(horizontal.label().into()),
        enabled: Some(true),
        params: Default::default(),
    }]);
    assert!(!requires_choice(
        &Command::ToggleVideoReflection(horizontal),
        &state
    ));
    assert!(!requires_choice(&Command::RemoveVideoFilterAt(0), &state));
    assert!(requires_choice(
        &Command::SetVideoFilterAt {
            index: 0,
            filter: "vflip".into()
        },
        &state,
    ));
    state.video_filters.as_mut().unwrap()[0].label = None;
    assert!(!requires_choice(
        &Command::ToggleVideoFilter(filter.clone()),
        &state
    ));
    for mode in ["auto-copy", "no"] {
        state.hardware_decoding = Some(mode.into());
        assert!(!requires_choice(
            &Command::AddVideoFilter(filter.clone()),
            &state
        ));
    }
}

#[test]
fn decoder_choices_are_saved_and_retired_with_the_requesting_media()
-> Result<(), Box<dyn std::error::Error>> {
    i_slint_backend_testing::init_no_event_loop();
    let app = PlayerWindow::new()?;
    let directory = riina_test_support::TempDir::new("video-filter-decoder")?;
    let path = directory.path().join("preferences.json");
    let prefs =
        crate::preferences::model::PreferenceModel::new(path.clone(), Preferences::default());
    let playback: crate::PlaybackStore = Arc::new(std::sync::Mutex::new(Arc::new(auto())));
    let (sender, recorded) = riina_mpv::CommandSender::recording(8);
    let context = PlayerContext::new(&app, sender, playback.clone(), prefs, None, path.clone());
    let profile = Rc::<ProfilePlayback>::default();
    let owner = Rc::new(Compatibility::new(&context, Rc::downgrade(&profile)));
    let register = |path: std::path::PathBuf| -> Result<_, slint::PlatformError> {
        let window = PlayerWindow::new()?;
        let (sender, recorded) = riina_mpv::CommandSender::recording(8);
        let prefs =
            crate::preferences::model::PreferenceModel::new(path.clone(), Preferences::default());
        let context = PlayerContext::new(&window, sender, playback.clone(), prefs, None, path);
        let registration = profile.connect(&window, &context);
        Ok((window, registration, recorded))
    };
    let (_other, _same_profile, sibling) = register(path.clone())?;
    let (_separate, _other_profile, separate) = register(directory.path().join("other.json"))?;
    let results = Rc::new(Cell::new(None));

    let ask = || {
        let media = Media::current(&app, &lock(&playback));
        let results = results.clone();
        owner.prompt(
            &app,
            media,
            Box::new(move |_, applied| {
                results.set(Some(applied));
                Ok(())
            }),
        )
    };
    ask()?;
    owner.answer(VideoFilterDecoderChoice::Cancel);
    assert_eq!(results.take(), Some(false));
    assert!(recorded.commands.try_recv().is_err());
    assert!(!path.exists());

    for (answer, mode) in [
        (VideoFilterDecoderChoice::Copy, HardwareDecoder::AutoCopy),
        (
            VideoFilterDecoderChoice::Software,
            HardwareDecoder::Disabled,
        ),
    ] {
        ask()?;
        owner.answer(answer);
        assert_eq!(results.take(), Some(true));
        assert_eq!(
            recorded.commands.try_recv()?,
            Command::HardwareDecoding(mode)
        );
        assert_eq!(
            sibling.commands.try_recv()?,
            Command::HardwareDecoding(mode)
        );
        assert!(separate.commands.try_recv().is_err());
        assert_eq!(
            crate::preference_load::read_valid(&path)?.map(|prefs| prefs.hardware_decoder),
            Some(mode)
        );
    }

    ask()?;
    Arc::make_mut(&mut lock(&playback)).generation += 1;
    owner.answer(VideoFilterDecoderChoice::Copy);
    assert_eq!(results.take(), None);
    assert!(recorded.commands.try_recv().is_err());
    assert!(!app.global::<PlayerDialogState>().get_dialog_open());
    Ok(())
}
