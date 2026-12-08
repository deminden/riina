//! Apply live decoder preferences and undo accepted changes on failure.
use crate::PlayerWindow;
use riina_core::Command;

/// Why a live Settings change could not be applied to the player.
#[derive(Debug)]
pub(super) enum LiveApplyError {
    /// The selected value was rejected; the text is the validator's.
    Rejected(String),
    /// A selection does not name a known option.
    Invalid(&'static str),
    /// The playback engine refused the command.
    Engine(riina_mpv::EngineError),
}

impl LiveApplyError {
    fn rejected(error: impl std::fmt::Display) -> Self {
        Self::Rejected(error.to_string())
    }
}

impl std::fmt::Display for LiveApplyError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rejected(message) => formatter.write_str(message),
            Self::Invalid(message) => formatter.write_str(message),
            Self::Engine(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for LiveApplyError {}

impl From<riina_mpv::EngineError> for LiveApplyError {
    fn from(error: riina_mpv::EngineError) -> Self {
        Self::Engine(error)
    }
}

/// Temporary bridge for Settings callers that still report text.
impl From<LiveApplyError> for String {
    fn from(error: LiveApplyError) -> Self {
        error.to_string()
    }
}

pub(super) fn apply_text_style(
    app: &PlayerWindow,
    player: &riina_mpv::CommandSender,
    previous: riina_core::subtitle_controls::TextStylePreferences,
    selected: riina_core::subtitle_controls::TextStylePreferences,
) -> Result<(), LiveApplyError> {
    selected.validate().map_err(LiveApplyError::rejected)?;
    let previous_commands = crate::subtitle_preferences::commands(previous);
    let selected_commands = crate::subtitle_preferences::commands(selected);
    let mut applied = Vec::<usize>::new();
    for (index, (old, new)) in previous_commands
        .into_iter()
        .zip(selected_commands)
        .enumerate()
    {
        if old == new {
            continue;
        }
        if let Err(error) = player.send(new) {
            let rollback = crate::subtitle_preferences::commands(previous);
            for applied_index in applied.into_iter().rev() {
                crate::preferences::restore_playback(player, rollback[applied_index].clone());
            }
            return Err(error.into());
        }
        applied.push(index);
    }
    crate::subtitle_preferences::install_style(app, selected);
    Ok(())
}

pub(super) fn restore_text_style(
    app: &PlayerWindow,
    player: &riina_mpv::CommandSender,
    previous: riina_core::subtitle_controls::TextStylePreferences,
    selected: riina_core::subtitle_controls::TextStylePreferences,
) {
    if previous != selected {
        for command in crate::subtitle_preferences::commands(previous) {
            crate::preferences::restore_playback(player, command);
        }
    }
    crate::subtitle_preferences::install_style(app, previous);
}

/// The subtitle font and size before an edit, and the size mpv was rendering.
#[derive(Clone, Copy)]
pub(super) struct SavedSubtitleText<'a> {
    pub(super) font: &'a str,
    pub(super) size: f64,
    pub(super) live_size: f64,
}

/// A selected subtitle font and size.
#[derive(Clone, Copy)]
pub(super) struct SubtitleText<'a> {
    pub(super) font: &'a str,
    pub(super) size: f64,
}

pub(super) fn apply_subtitle_text_preferences(
    app: &PlayerWindow,
    player: &riina_mpv::CommandSender,
    previous: SavedSubtitleText<'_>,
    selected: SubtitleText<'_>,
) -> Result<(String, f64), LiveApplyError> {
    let SavedSubtitleText {
        font: previous_font,
        size: previous_size,
        live_size: previous_live_size,
    } = previous;
    let SubtitleText {
        font: selected_font,
        size: selected_size,
    } = selected;
    let font_command = riina_core::subtitle_controls::font_from_text(selected_font)
        .map_err(LiveApplyError::rejected)?;
    let font = match font_command {
        Command::SubtitleFont(value) => value,
        _ => return Err(LiveApplyError::Invalid("Invalid subtitle font")),
    };
    if (selected_size - previous_size).abs() > f64::EPSILON {
        player
            .send(Command::SubtitleFontSize(selected_size))
            .map_err(LiveApplyError::rejected)?;
    }
    if font != previous_font
        && let Err(error) = player.send(Command::SubtitleFont(font.clone()))
    {
        if (selected_size - previous_size).abs() > f64::EPSILON {
            crate::preferences::restore_playback(
                player,
                Command::SubtitleFontSize(previous_live_size),
            );
        }
        return Err(error.into());
    }
    app.playback_subtitles()
        .set_subtitle_font(font.clone().into());
    app.player_preferences()
        .set_subtitle_font_size_preference(selected_size as f32);
    Ok((font, selected_size))
}

pub(super) fn restore_subtitle_text_preferences(
    app: &PlayerWindow,
    player: &riina_mpv::CommandSender,
    previous: SavedSubtitleText<'_>,
    selected: SubtitleText<'_>,
) {
    if selected.size != previous.size {
        crate::preferences::restore_playback(player, Command::SubtitleFontSize(previous.live_size));
    }
    if selected.font != previous.font {
        crate::preferences::restore_playback(
            player,
            Command::SubtitleFont(previous.font.to_owned()),
        );
    }
    app.playback_subtitles()
        .set_subtitle_font(previous.font.into());
    app.player_preferences()
        .set_subtitle_font_size_preference(previous.size as f32);
}

/// The ASS override levels applied to the primary and secondary subtitle lanes.
pub(super) struct AssOverrides {
    pub(super) primary: riina_core::subtitle_controls::AssOverrideLevel,
    pub(super) secondary: riina_core::subtitle_controls::AssOverrideLevel,
}

pub(super) fn apply_ass_override(
    app: &PlayerWindow,
    player: &riina_mpv::CommandSender,
    previous: (i32, i32),
    selected: (i32, i32),
) -> Result<AssOverrides, LiveApplyError> {
    use riina_core::subtitle_controls::{AssOverrideLevel, SubtitleLane};

    let primary = AssOverrideLevel::from_slider_index(selected.0).ok_or(
        LiveApplyError::Invalid("Invalid primary ASS override selection"),
    )?;
    let secondary = AssOverrideLevel::from_slider_index(selected.1).ok_or(
        LiveApplyError::Invalid("Invalid secondary ASS override selection"),
    )?;
    if selected.0 != previous.0 {
        player
            .send(Command::SubtitleAssOverride {
                lane: SubtitleLane::Primary,
                level: primary,
            })
            .map_err(LiveApplyError::rejected)?;
    }
    if selected.1 != previous.1
        && let Err(error) = player.send(Command::SubtitleAssOverride {
            lane: SubtitleLane::Secondary,
            level: secondary,
        })
    {
        if selected.0 != previous.0
            && let Some(previous_level) = AssOverrideLevel::from_slider_index(previous.0)
        {
            crate::preferences::restore_playback(
                player,
                Command::SubtitleAssOverride {
                    lane: SubtitleLane::Primary,
                    level: previous_level,
                },
            );
        }
        return Err(error.into());
    }
    app.player_preferences()
        .set_subtitle_ass_override_index(selected.0);
    app.player_preferences()
        .set_secondary_subtitle_ass_override_index(selected.1);
    Ok(AssOverrides { primary, secondary })
}

pub(super) fn restore_ass_override(
    app: &PlayerWindow,
    player: &riina_mpv::CommandSender,
    previous: (i32, i32),
    selected: (i32, i32),
) {
    use riina_core::subtitle_controls::{AssOverrideLevel, SubtitleLane};

    if selected.0 != previous.0
        && let Some(level) = AssOverrideLevel::from_slider_index(previous.0)
    {
        crate::preferences::restore_playback(
            player,
            Command::SubtitleAssOverride {
                lane: SubtitleLane::Primary,
                level,
            },
        );
    }
    if selected.1 != previous.1
        && let Some(level) = AssOverrideLevel::from_slider_index(previous.1)
    {
        crate::preferences::restore_playback(
            player,
            Command::SubtitleAssOverride {
                lane: SubtitleLane::Secondary,
                level,
            },
        );
    }
    app.player_preferences()
        .set_subtitle_ass_override_index(previous.0);
    app.player_preferences()
        .set_secondary_subtitle_ass_override_index(previous.1);
}

pub(super) struct DecoderState {
    pub(super) boost: bool,
    pub(super) volume: f32,
    pub(super) decoder_index: i32,
}

pub(super) struct AppliedDecoderSettings {
    previous: DecoderState,
    boost_changed: bool,
    decoder_changed: bool,
}

impl AppliedDecoderSettings {
    pub(super) fn apply(
        app: &PlayerWindow,
        sender: &riina_mpv::CommandSender,
        previous: DecoderState,
        boost: bool,
        decoder_index: i32,
        decoder: riina_core::video_controls::HardwareDecoder,
    ) -> Result<Self, LiveApplyError> {
        let mut applied = Self {
            previous,
            boost_changed: false,
            decoder_changed: false,
        };
        if boost != applied.previous.boost {
            sender.send(Command::SetVolumeBoost(boost))?;
            if !boost {
                let capped_volume = applied.previous.volume.min(100.0);
                if capped_volume != applied.previous.volume
                    && let Err(error) =
                        sender.send(Command::RestoreVolume(f64::from(capped_volume)))
                {
                    crate::preferences::restore_playback(
                        sender,
                        Command::SetVolumeBoost(applied.previous.boost),
                    );
                    return Err(error.into());
                }
                app.playback_audio().set_volume(capped_volume);
            }
            app.player_preferences().set_volume_boost(boost);
            applied.boost_changed = true;
        }
        if decoder_index != applied.previous.decoder_index {
            if let Err(error) = sender.send(Command::HardwareDecoding(decoder)) {
                applied.restore(app, sender);
                return Err(error.into());
            }
            app.player_preferences()
                .set_hardware_decoder_index(decoder_index);
            applied.decoder_changed = true;
        }
        Ok(applied)
    }

    pub(super) fn restore(&self, app: &PlayerWindow, sender: &riina_mpv::CommandSender) {
        if self.boost_changed {
            crate::preferences::restore_playback(
                sender,
                Command::SetVolumeBoost(self.previous.boost),
            );
            if self.previous.volume != app.playback_audio().get_volume() {
                crate::preferences::restore_playback(
                    sender,
                    Command::RestoreVolume(f64::from(self.previous.volume)),
                );
            }
            app.player_preferences()
                .set_volume_boost(self.previous.boost);
            app.playback_audio().set_volume(self.previous.volume);
        }
        if self.decoder_changed {
            if let Some(previous_mode) =
                crate::codec_preferences::hardware_decoder(self.previous.decoder_index)
            {
                crate::preferences::restore_playback(
                    sender,
                    Command::HardwareDecoding(previous_mode),
                );
            }
            app.player_preferences()
                .set_hardware_decoder_index(self.previous.decoder_index);
        }
    }
}
