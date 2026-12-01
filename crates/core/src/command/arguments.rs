use super::Command;
use super::CommandError;

const REQUIRES_PLAN: &str = "This intent requires a command plan";

impl Command {
    pub fn mpv_args(&self) -> Result<Vec<String>, CommandError> {
        Ok(match self {
            Self::PluginMpv(command) => command.arguments(),
            Self::ObserveMpvProperty(_) | Self::MpvScriptKeys { .. } | Self::ScrollSpeed(_) => {
                return invalid_state("This intent is handled by the mpv worker");
            }
            Self::Load(_)
            | Self::LoadAtPosition { .. }
            | Self::SetPaused(_)
            | Self::TogglePause
            | Self::SetWindowOnTop(_)
            | Self::SetWindowFullscreen { .. }
            | Self::SetWindowScale { .. }
            | Self::SetPlaybackEndPolicy { .. }
            | Self::Stop(_)
            | Self::Speed(_)
            | Self::MultiplySpeed(_)
            | Self::FrameStep
            | Self::FrameBackStep
            | Self::CycleAbLoop
            | Self::ToggleFileLoop => self.playback_args()?,
            Self::Seek { .. }
            | Self::SeekTimeline { .. }
            | Self::SeekWithType { .. }
            | Self::SelectChapter(_)
            | Self::AdjustChapter(_) => self.seek_args()?,
            Self::Volume(_)
            | Self::RestoreVolume(_)
            | Self::AudioDevice(_)
            | Self::ToggleMute
            | Self::SetMuted(_) => self.audio_args()?,
            Self::CaptureFrame
            | Self::CaptureThumbnailFrame
            | Self::CaptureTransitionFrame
            | Self::CaptureIncomingTransitionFrame
            | Self::CaptureMaterialFrame
            | Self::ScreenshotToFile { .. } => self.capture_args()?,
            Self::SelectTrack { .. }
            | Self::CycleTrack(_)
            | Self::SelectSecondarySubtitle(_)
            | Self::AddSubtitle(_)
            | Self::AddAudio(_)
            | Self::AddVideo(_) => self.tracks_args()?,
            Self::VideoAspect(_)
            | Self::ToggleVideoReflection(_)
            | Self::VideoRotation(_)
            | Self::Deinterlace(_)
            | Self::ToggleDeinterlace
            | Self::HardwareDecoding(_)
            | Self::VideoEqualizer { .. } => self.video_args()?,
            Self::PlaylistNext
            | Self::PlaylistPrevious
            | Self::SelectPlaylistEntry(_)
            | Self::RemovePlaylistEntry(_)
            | Self::MovePlaylistEntry { .. }
            | Self::ClearPlaylist => self.playlist_args()?,
            Self::MultiplySubtitleScale(_)
            | Self::SubtitleAssOverride { .. }
            | Self::AudioDelay(_)
            | Self::SubtitleDelay(_)
            | Self::ToggleSubtitleVisibility
            | Self::SubtitleFont(_)
            | Self::SubtitlePreferredLanguages(_)
            | Self::SubtitleBold(_)
            | Self::SubtitleItalic(_)
            | Self::SubtitleBlur(_)
            | Self::SubtitleSpacing(_)
            | Self::SubtitleShadowOffset(_)
            | Self::SubtitleTextColor(_)
            | Self::SubtitleBorderColor(_)
            | Self::SubtitleShadowColor(_)
            | Self::SubtitleOutlineSize(_)
            | Self::SubtitleBorderStyle(_)
            | Self::SubtitleFontSize(_)
            | Self::SubtitleScale(_)
            | Self::SecondarySubtitleDelay(_)
            | Self::SubtitlePosition(_)
            | Self::SecondarySubtitlePosition(_)
            | Self::SubtitleAlignX(_)
            | Self::SubtitleAlignY(_)
            | Self::SubtitleScaleWithWindow(_)
            | Self::SubtitleMarginX(_)
            | Self::SubtitleMarginY(_)
            | Self::ToggleSecondarySubtitleVisibility
            | Self::AdjustAudioDelay(_)
            | Self::AdjustSubtitleDelay(_)
            | Self::AdjustSubtitleScale(_)
            | Self::AdjustSubtitlePosition(_)
            | Self::SubtitleSeek(_) => self.subtitles_args()?,
            Self::Shutdown => return invalid_state("Shutdown is a lifecycle command"),
            _ if self.requires_plan() => return invalid_state(REQUIRES_PLAN),
            _ => return Err(CommandError::OUT_OF_RANGE),
        })
    }

    fn requires_plan(&self) -> bool {
        matches!(
            self,
            Self::MpvInputAction(_)
                | Self::OpenFiles(_)
                | Self::OpenPlaylist(_)
                | Self::OpenShuffledPlaylist(_)
                | Self::OpenMediaLink(_)
                | Self::SetPauseWhenOpen(_)
                | Self::SetResumeLastPosition(_)
                | Self::ControllerSpeed { .. }
                | Self::Screenshot { .. }
                | Self::ScreenshotBinding { .. }
                | Self::VideoCrop(_)
                | Self::VideoCropRectangle(_)
                | Self::RemoveDelogo
                | Self::ToggleVideoFilter(_)
                | Self::AddVideoFilter(_)
                | Self::RemoveVideoFilter(_)
                | Self::RemoveVideoFilterAt(_)
                | Self::SetVideoFilterAt { .. }
                | Self::ToggleAudioFilter(_)
                | Self::AddAudioFilter(_)
                | Self::RemoveAudioFilter(_)
                | Self::RemoveAudioFilterAt(_)
                | Self::SetAudioFilterAt { .. }
                | Self::VideoViewport(_)
                | Self::AudioEqualizer(_)
                | Self::SetAudioOptions(_)
                | Self::NetworkConnection(_)
                | Self::VideoReflection { .. }
                | Self::EnterCrop(_)
                | Self::ExitCrop { .. }
                | Self::AdjustVolume { .. }
                | Self::SetVolumeBoost(_)
                | Self::AppendFiles(_)
                | Self::AddSubtitlesWithoutSelection(_)
                | Self::AddSubtitlesForMedia { .. }
                | Self::AddMatchedSubtitles { .. }
                | Self::InsertPlaylistFiles { .. }
                | Self::InsertPlaylistTrack { .. }
                | Self::SetPlaylistShuffle(_)
                | Self::InsertPlaylistFilesBefore { .. }
                | Self::SubtitleLetterboxMargins(_)
                | Self::SubtitleEncoding(_)
                | Self::CycleLoop
                | Self::ToggleLoopMode(_)
                | Self::SetLoopMode(_)
                | Self::SetAbLoop { .. }
                | Self::SetAbLoopPoint { .. }
                | Self::SetToneMapping(_)
                | Self::SetIccProfileAuto(_)
                | Self::SetHdrEnabledWithIcc { .. }
                | Self::VideoThreads(_)
                | Self::SelectPlaylistId(_)
                | Self::StepPlaylistPreservingPause(_)
                | Self::ActivateChapter { .. }
                | Self::RemovePlaylistId(_)
                | Self::RemovePlaylistIds(_)
                | Self::RemoveDeletedPlaylistEntries(_)
                | Self::QueuePlaylistIdsNext(_)
                | Self::MovePlaylistIdsBefore { .. }
                | Self::MovePlaylistId { .. }
                | Self::MovePlaylistIdBefore { .. }
        )
    }
}

fn invalid_state(reason: &'static str) -> Result<Vec<String>, CommandError> {
    Err(CommandError::InvalidState { reason })
}
