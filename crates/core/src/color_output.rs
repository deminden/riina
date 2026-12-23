//! Choose who converts video colors for the display, so that exactly one does.
use crate::VideoParameters;

/// How the system treats the colors that a window presents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayColor {
    /// Values reach the display unchanged. Its ICC profile is the player's task.
    #[default]
    Unmanaged,
    /// The system converts tagged surfaces to the gamut of an SDR display.
    Managed,
    /// The system composes HDR and places SDR content at its reference white.
    Hdr,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Surface {
    /// Slint composites the video into its own sRGB window.
    #[default]
    Shared,
    /// libmpv presents a swap chain and can change its format and color space.
    Native(DisplayColor),
}

/// The output intent of one player. Its target also depends on the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorOutput {
    pub surface: Surface,
    pub load_icc_profile: bool,
    /// Present HDR sources as HDR. Other sources keep their SDR target.
    pub hdr: bool,
}

impl Default for ColorOutput {
    fn default() -> Self {
        Self {
            surface: Surface::Shared,
            load_icc_profile: true,
            hdr: false,
        }
    }
}

struct Target<'a> {
    primaries: &'a str,
    transfer: &'a str,
}

impl Target<'_> {
    /// libmpv follows the display. SDR values pass through unchanged where the
    /// surface and the source share their primaries.
    const AUTOMATIC: Self = Self {
        primaries: "auto",
        transfer: "auto",
    };
}

impl ColorOutput {
    fn applies_icc_profile(self) -> bool {
        self.load_icc_profile
            && matches!(
                self.surface,
                Surface::Shared | Surface::Native(DisplayColor::Unmanaged)
            )
    }

    /// libmpv may tag the surface with a wide display profile's own primaries.
    /// The system would then convert values that already fit the display.
    fn surface_hint(self) -> Option<&'static str> {
        match self.surface {
            Surface::Shared => None,
            Surface::Native(DisplayColor::Unmanaged) => Some("no"),
            Surface::Native(_) => Some("auto"),
        }
    }

    fn target(self, source: Option<&VideoParameters>) -> Target<'_> {
        let Some(source) = source else {
            return Target::AUTOMATIC;
        };
        let hdr_source = source.is_hdr();
        match self.surface {
            // HDR is off for this player, but the display would still get HDR.
            Surface::Native(DisplayColor::Hdr) if hdr_source => Target {
                primaries: "bt.709",
                transfer: "srgb",
            },
            // Linear scRGB carries colors outside sRGB to a wide SDR display.
            Surface::Native(DisplayColor::Managed) if hdr_source => Target {
                primaries: "auto",
                transfer: "scrgb",
            },
            // A BT.2020 surface keeps the source's gamut and its gray scale.
            Surface::Native(DisplayColor::Managed) if source.is_wide_gamut() => Target {
                primaries: "bt.2020",
                transfer: "auto",
            },
            _ => Target::AUTOMATIC,
        }
    }

    /// Commands for the current source.
    pub fn commands(self, source: Option<&VideoParameters>) -> Vec<Vec<String>> {
        let hdr_primaries = source
            .filter(|video| self.hdr && video.is_hdr())
            .and_then(|video| video.primaries.as_deref());
        let Some(primaries) = hdr_primaries else {
            return self.sdr_commands(source);
        };
        let mut commands = vec![set("icc-profile-auto", "no"), set("icc-profile", "")];
        commands.extend(
            self.surface_hint()
                .map(|hint| set("target-colorspace-hint", hint)),
        );
        commands.extend([
            set("target-prim", primaries),
            set("target-trc", "pq"),
            set("screenshot-tag-colorspace", "yes"),
        ]);
        commands
    }

    /// Prepare the output before another source loads.
    pub(crate) fn source_reset(self) -> Vec<Vec<String>> {
        self.sdr_commands(None)
    }

    fn sdr_commands(self, source: Option<&VideoParameters>) -> Vec<Vec<String>> {
        let mut settings = self.settings(&self.target(source));
        if source.is_none() && matches!(self.surface, Surface::Native(_)) {
            // The last picture stays visible until the next source replaces it.
            // The engine worker sets the target as soon as it knows that source.
            settings
                .retain(|(name, _)| matches!(*name, "icc-profile-auto" | "target-colorspace-hint"));
        }
        settings
            .into_iter()
            .map(|(name, value)| set(name, value))
            .collect()
    }

    /// Options that let the first source open with this output.
    pub fn engine_options(self) -> Vec<(String, String)> {
        self.settings(&Target::AUTOMATIC)
            .into_iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect()
    }

    fn settings<'a>(self, target: &Target<'a>) -> Vec<(&'static str, &'a str)> {
        let icc = if self.applies_icc_profile() {
            "yes"
        } else {
            "no"
        };
        let mut settings = vec![("icc-profile-auto", icc)];
        settings.extend(
            self.surface_hint()
                .map(|hint| ("target-colorspace-hint", hint)),
        );
        settings.extend([
            ("target-prim", target.primaries),
            ("target-trc", target.transfer),
            ("screenshot-tag-colorspace", "no"),
        ]);
        settings
    }
}

fn set(name: &str, value: &str) -> Vec<String> {
    vec!["set".into(), name.into(), value.into()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(primaries: &str, gamma: &str) -> VideoParameters {
        VideoParameters {
            primaries: Some(primaries.into()),
            gamma: Some(gamma.into()),
            ..VideoParameters::with_size(640, 480)
        }
    }

    /// ICC profile, surface hint, primaries and transfer.
    fn output(surface: Surface, hdr: bool, video: &VideoParameters) -> [String; 4] {
        let output = ColorOutput {
            surface,
            load_icc_profile: true,
            hdr,
        };
        let commands = output.commands(Some(video));
        [
            "icc-profile-auto",
            "target-colorspace-hint",
            "target-prim",
            "target-trc",
        ]
        .map(|name| {
            commands
                .iter()
                .find(|command| command[1] == name)
                .map_or_else(|| "-".into(), |command| command[2].clone())
        })
    }

    #[test]
    fn one_stage_converts_each_source_for_each_display() {
        use DisplayColor::{Hdr, Managed, Unmanaged};
        let [sdr, wide, hdr] = [
            source("bt.709", "bt.1886"),
            source("display-p3", "srgb"),
            source("bt.2020", "pq"),
        ];
        for (surface, hdr_on, video, expected) in [
            (Surface::Shared, false, &sdr, ["yes", "-", "auto", "auto"]),
            (Surface::Shared, true, &hdr, ["no", "-", "bt.2020", "pq"]),
            (
                Surface::Native(Unmanaged),
                false,
                &sdr,
                ["yes", "no", "auto", "auto"],
            ),
            (
                Surface::Native(Unmanaged),
                false,
                &wide,
                ["yes", "no", "auto", "auto"],
            ),
            (
                Surface::Native(Unmanaged),
                false,
                &hdr,
                ["yes", "no", "auto", "auto"],
            ),
            (
                Surface::Native(Managed),
                false,
                &sdr,
                ["no", "auto", "auto", "auto"],
            ),
            (
                Surface::Native(Managed),
                false,
                &wide,
                ["no", "auto", "bt.2020", "auto"],
            ),
            (
                Surface::Native(Managed),
                false,
                &hdr,
                ["no", "auto", "auto", "scrgb"],
            ),
            (
                Surface::Native(Hdr),
                false,
                &sdr,
                ["no", "auto", "auto", "auto"],
            ),
            (
                Surface::Native(Hdr),
                false,
                &wide,
                ["no", "auto", "auto", "auto"],
            ),
            (
                Surface::Native(Hdr),
                false,
                &hdr,
                ["no", "auto", "bt.709", "srgb"],
            ),
            (
                Surface::Native(Hdr),
                true,
                &hdr,
                ["no", "auto", "bt.2020", "pq"],
            ),
        ] {
            assert_eq!(
                output(surface, hdr_on, video),
                expected,
                "{surface:?} {video:?}"
            );
        }
    }

    #[test]
    fn hdr_output_uses_source_primaries_and_leaves_other_sources_in_sdr() {
        let output = ColorOutput {
            hdr: true,
            ..ColorOutput::default()
        };
        assert_eq!(
            output.commands(Some(&source("display-p3", "hlg"))),
            [
                ["set", "icc-profile-auto", "no"],
                ["set", "icc-profile", ""],
                ["set", "target-prim", "display-p3"],
                ["set", "target-trc", "pq"],
                ["set", "screenshot-tag-colorspace", "yes"],
            ]
        );
        let sdr = source("bt.709", "bt.1886");
        for video in [Some(&sdr), None] {
            assert_eq!(
                output.commands(video),
                ColorOutput::default().commands(video)
            );
        }
    }

    #[test]
    fn replacing_a_source_keeps_the_native_target_of_the_last_picture() {
        let output = ColorOutput {
            surface: Surface::Native(DisplayColor::Managed),
            load_icc_profile: true,
            hdr: true,
        };
        let expected = [
            ["icc-profile-auto", "no"],
            ["target-colorspace-hint", "auto"],
            ["target-prim", "auto"],
            ["target-trc", "auto"],
            ["screenshot-tag-colorspace", "no"],
        ];
        assert_eq!(
            output.source_reset(),
            [
                ["set", "icc-profile-auto", "no"],
                ["set", "target-colorspace-hint", "auto"],
            ]
        );
        let options = ColorOutput {
            hdr: false,
            ..output
        }
        .engine_options();
        assert_eq!(
            options,
            expected.map(|[name, value]| (name.into(), value.into()))
        );
    }
}
