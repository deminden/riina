//! Turn the process command line into independent player launches.
mod error;

use crate::{platform::browser_activation::Request, player_ui::InitialMedia};
pub(crate) use error::ArgumentError;
use std::{
    ffi::{OsStr, OsString},
    path::Path,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RendererRequest {
    #[default]
    Default,
    SharedGl,
    NativeWindow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Presentation {
    Fullscreen,
    Music,
    PictureInPicture,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LaunchOptions {
    pub(crate) stdin: bool,
    pub(crate) presentation: Option<Presentation>,
    pub(crate) engine: Vec<(String, String)>,
    pub(crate) volume: Option<f64>,
    pub(crate) pause: Option<bool>,
    pub(crate) shuffle: bool,
}

#[derive(Default)]
pub(crate) struct StartupArguments {
    pub(crate) renderer: RendererRequest,
    media: Vec<OsString>,
    resume_position: Option<f64>,
    separate_windows: bool,
    keep_running: bool,
    launch: LaunchOptions,
    desktop_open: bool,
}

impl StartupArguments {
    pub(crate) fn invocation(
        args: impl Iterator<Item = OsString>,
    ) -> Result<(Self, Option<Request>), ArgumentError> {
        let mut args = args.peekable();
        #[cfg(target_os = "linux")]
        if args.peek().is_some_and(|arg| arg == Request::DESKTOP_OPEN) {
            args.next();
            let request = Request::documents(args)?;
            return Ok((
                Self {
                    desktop_open: request.is_some(),
                    ..Self::default()
                },
                request,
            ));
        }
        if args
            .peek()
            .is_some_and(|arg| arg == crate::browser_links::FLAG)
        {
            args.next();
            let raw = args
                .next()
                .and_then(|value| value.into_string().ok())
                .ok_or("Missing Riina browser link")?;
            if args.next().is_some() {
                return Err("A browser activation accepts exactly one Riina link".into());
            }
            let InitialMedia {
                files,
                resume_position,
                launch,
                ..
            } = crate::browser_links::Link::parse(&raw)?.initial_media();
            let arguments = Self {
                media: files,
                resume_position,
                launch,
                ..Default::default()
            };
            return Ok((arguments, Some(Request::Browser(raw))));
        }
        let args = args.collect::<Vec<_>>();
        let request = Request::for_launch(&args);
        let parsed = Self::parse(args.into_iter(), crate::platform::startup_input::buffered)?;
        if parsed.reads_stdin() {
            return Ok((parsed, None));
        }
        let desktop_open = request.is_some();
        Ok((
            Self {
                desktop_open,
                ..parsed
            },
            request,
        ))
    }

    fn parse(
        args: impl Iterator<Item = OsString>,
        buffered_input: impl FnOnce() -> bool,
    ) -> Result<Self, ArgumentError> {
        let mut parsed = Self::default();
        let mut stdin = None;
        let mut mpv_tail = false;
        let mut music = false;
        let mut pip = false;
        let mut fullscreen = None;
        for argument in args {
            let Some(flag) = argument.to_str() else {
                parsed.media.push(argument);
                continue;
            };
            match flag {
                "--" => mpv_tail = true,
                flag if mpv_tail && flag.starts_with("--") => {
                    fullscreen = parsed.launch.set_mpv(&flag[2..])?.or(fullscreen);
                }
                "--shared-gl" if parsed.media.is_empty() => {
                    parsed.renderer = RendererRequest::SharedGl;
                }
                "--native-video" if parsed.media.is_empty() => {
                    parsed.renderer = RendererRequest::NativeWindow;
                }
                "--separate-windows" | "-w" => parsed.separate_windows = true,
                "--stdin" | "-" | "--mpv--" => stdin = Some(true),
                "--no-stdin" => stdin = Some(false),
                "--music-mode" => music = true,
                "--pip" => pip = true,
                "--keep-running" => parsed.keep_running = true,
                flag if flag.starts_with("--mpv-") => {
                    fullscreen = parsed.launch.set_mpv(&flag[6..])?.or(fullscreen);
                }
                _ => parsed.media.push(argument),
            }
        }
        parsed.launch.presentation = match (music, pip, fullscreen == Some(true)) {
            (true, true, _) => {
                return Err("Music Mode and Picture in Picture cannot be combined".into());
            }
            (true, false, _) => Some(Presentation::Music),
            (false, true, _) => Some(Presentation::PictureInPicture),
            (false, false, true) => Some(Presentation::Fullscreen),
            (false, false, false) => None,
        };
        if fullscreen == Some(false) {
            parsed
                .launch
                .engine
                .push(("fullscreen".into(), "no".into()));
        }
        parsed.launch.stdin = stdin.unwrap_or_else(buffered_input);
        Ok(parsed)
    }

    pub(crate) fn reads_stdin(&self) -> bool {
        self.launch.stdin
    }

    pub(crate) fn starts_with_desktop_documents(&self) -> bool {
        self.desktop_open
    }

    /// Add files that other processes were started for in the same selection.
    #[cfg(windows)]
    pub(crate) fn add_documents(&mut self, paths: Vec<String>) {
        self.media.extend(paths.into_iter().map(OsString::from));
    }

    /// Give each selected file its own window, as a delivered selection gets.
    #[cfg(windows)]
    pub(crate) fn separate_documents(&mut self) {
        self.separate_windows = true;
    }

    pub(crate) fn waits_for_player(&self) -> bool {
        self.keep_running || self.reads_stdin()
    }

    pub(crate) fn players(mut self) -> impl Iterator<Item = InitialMedia> {
        if !self.launch.stdin
            && let [first, _, ..] = self.media.as_slice()
        {
            let first = first.clone();
            self.media.retain(|media| available_media(media));
            if self.media.is_empty() {
                // Keep one request so the normal open failure still reaches the user.
                self.media.push(first);
            }
        }
        let groups = if self.launch.stdin {
            vec![vec![OsString::from("-")]]
        } else if self.separate_windows && !self.media.is_empty() {
            self.media.into_iter().map(|file| vec![file]).collect()
        } else {
            vec![self.media]
        };
        let final_index = groups.len() - 1;
        groups.into_iter().enumerate().map(move |(index, files)| {
            let mut launch = self.launch.clone();
            if index != final_index && launch.presentation != Some(Presentation::Fullscreen) {
                launch.presentation = None;
            }
            InitialMedia {
                files,
                resume_position: self.resume_position,
                launch,
                ..InitialMedia::default()
            }
        })
    }
}

fn available_media(media: &OsStr) -> bool {
    // A permission or device error still belongs to the normal playback failure path.
    let path_available = |path: &Path| path.try_exists().unwrap_or(true);
    if let Some(address) = media.to_str() {
        use riina_core::media_reference::{is_file_url_candidate, is_network_url_candidate};

        if is_file_url_candidate(address) {
            return crate::file_selection::local_url_path(address)
                .is_some_and(|path| path_available(Path::new(&path)));
        }
        if is_network_url_candidate(address) {
            return riina_core::stream_address::explicit_stream_url(address).is_some();
        }
    }
    path_available(Path::new(media))
}

impl LaunchOptions {
    fn set_mpv(&mut self, flag: &str) -> Result<Option<bool>, ArgumentError> {
        let (name, value) = flag.split_once('=').unwrap_or_else(|| {
            flag.strip_prefix("no-")
                .map_or((flag, "yes"), |name| (name, "no"))
        });
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err("An mpv option name is invalid".into());
        }
        match name {
            "fullscreen" | "fs" => return yes_no(value, "fullscreen").map(Some),
            "pause" => self.pause = Some(yes_no(value, "pause")?),
            "volume" => self.volume = Some(parse_volume(value)?),
            "shuffle" => {
                self.shuffle = yes_no(value, "shuffle")?;
                // The startup command owns one shuffle. mpv's global option
                // would also shuffle subsequent opens and playlist repeats.
                self.engine.push((name.to_owned(), "no".into()));
            }
            "stop-screensaver" | "wid" | "vo" => {
                return Err(ArgumentError::ManagedOption(name.to_owned()));
            }
            _ => self.engine.push((name.to_owned(), value.to_owned())),
        }
        Ok(None)
    }
}

fn yes_no(value: &str, name: &'static str) -> Result<bool, ArgumentError> {
    match value {
        "yes" => Ok(true),
        "no" => Ok(false),
        _ => Err(ArgumentError::ExpectsYesNo(name)),
    }
}

fn parse_volume(value: &str) -> Result<f64, ArgumentError> {
    value
        .parse::<f64>()
        .ok()
        .filter(|value| (0.0..=200.0).contains(value))
        .ok_or(ArgumentError::Invalid(
            "The mpv volume option expects a number between 0 and 200",
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_test_support::TempDir;

    fn parse(args: &[&str]) -> Result<StartupArguments, String> {
        StartupArguments::parse(args.iter().map(OsString::from), || false).map_err(String::from)
    }

    fn media_file(directory: &TempDir, name: &str) -> OsString {
        let path = directory.path().join(name);
        std::fs::write(&path, []).unwrap();
        path.into_os_string()
    }

    #[test]
    fn explicit_windowed_startup_overrides_the_engine_fullscreen_option() {
        let windowed = parse(&["--mpv-fullscreen=yes", "--", "--no-fs"]).unwrap();
        assert_eq!(windowed.launch.presentation, None);
        assert_eq!(windowed.launch.engine, [("fullscreen".into(), "no".into())]);

        let fullscreen = parse(&["--mpv-no-fullscreen", "--mpv-fs=yes"]).unwrap();
        assert_eq!(
            fullscreen.launch.presentation,
            Some(Presentation::Fullscreen)
        );
        assert!(fullscreen.launch.engine.is_empty());
    }

    #[test]
    fn buffered_input_is_probed_only_when_input_is_unspecified() {
        let args = StartupArguments::parse(["movie.mkv"].into_iter().map(OsString::from), || true)
            .unwrap();
        assert!(args.waits_for_player());
        assert_eq!(args.players().next().unwrap().files, [OsString::from("-")]);

        for (flag, reads_stdin) in [("--stdin", true), ("--no-stdin", false)] {
            let args = StartupArguments::parse([OsString::from(flag)].into_iter(), || {
                panic!("Unexpected stdin probe for {flag}")
            })
            .unwrap();
            assert_eq!(args.reads_stdin(), reads_stdin);
        }
    }

    #[test]
    fn keep_running_supervises_without_enabling_standard_input() {
        let args = parse(&["--keep-running", "movie.mkv"]).unwrap();
        assert!(args.waits_for_player());
        assert!(!args.reads_stdin());
        assert!(!parse(&["movie.mkv"]).unwrap().waits_for_player());
    }

    #[test]
    fn startup_shuffle_does_not_enable_mpvs_persistent_shuffle_option() {
        for (flags, enabled) in [
            (&["--mpv-shuffle"][..], true),
            (&["--", "--shuffle=yes"][..], true),
            (&["--mpv-shuffle", "--mpv-no-shuffle"][..], false),
        ] {
            let args = parse(flags).unwrap();
            assert_eq!(args.launch.shuffle, enabled);
            assert!(!args.launch.engine.is_empty());
            assert!(
                args.launch
                    .engine
                    .iter()
                    .all(|(key, value)| key == "shuffle" && value == "no")
            );
        }
    }

    #[test]
    fn browser_activation_cannot_supply_raw_command_line_switches() {
        let uri = "riina://open?url=https://example.test/movie.mkv&mpv_volume=24&mpv_start=3.5";
        let browser = [crate::browser_links::FLAG, uri]
            .into_iter()
            .map(OsString::from);
        let (arguments, raw) = StartupArguments::invocation(browser.clone()).unwrap();
        assert!(matches!(raw, Some(Request::Browser(raw)) if raw == uri));
        let media = arguments.players().next().unwrap();
        assert_eq!(media.launch.volume, Some(24.0));
        assert_eq!(media.resume_position, Some(3.5));
        assert!(
            StartupArguments::invocation(
                browser.chain([OsString::from("--mpv-script=untrusted.lua")])
            )
            .is_err()
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn desktop_launcher_with_no_selection_opens_normally_without_stdin() {
        let (arguments, request) =
            StartupArguments::invocation([Request::DESKTOP_OPEN.into()].into_iter()).unwrap();
        assert!(request.is_none());
        assert!(!arguments.starts_with_desktop_documents());
        assert!(!arguments.reads_stdin());
        let (arguments, request) = StartupArguments::invocation(
            [Request::DESKTOP_OPEN, "/media/clip.mkv"]
                .into_iter()
                .map(Into::into),
        )
        .unwrap();
        assert!(matches!(request, Some(Request::Documents(_))));
        assert!(arguments.starts_with_desktop_documents());
    }

    #[test]
    fn startup_keeps_every_media_argument_after_an_internal_renderer_switch() {
        let directory = TempDir::new("startup-renderer").unwrap();
        let files = [
            media_file(&directory, "first file.mkv"),
            media_file(&directory, "second.mkv"),
        ];
        for (flag, renderer) in [
            ("--shared-gl", RendererRequest::SharedGl),
            ("--native-video", RendererRequest::NativeWindow),
        ] {
            let args =
                StartupArguments::parse(std::iter::once(flag.into()).chain(files.clone()), || {
                    false
                })
                .unwrap();
            assert_eq!(args.renderer, renderer);
            let players = args.players().collect::<Vec<_>>();
            assert_eq!(players.len(), 1);
            assert_eq!(players[0].files, files);
        }
    }

    #[test]
    fn startup_treats_all_arguments_as_media_without_a_renderer_switch() {
        let directory = TempDir::new("startup-media").unwrap();
        let files = [
            media_file(&directory, "a file.mkv"),
            OsString::from("https://example.net/b.mkv"),
        ];
        let args = StartupArguments::parse(files.clone().into_iter(), || false).unwrap();
        assert_eq!(args.renderer, RendererRequest::Default);
        let players = args.players().collect::<Vec<_>>();
        assert_eq!(players.len(), 1);
        assert_eq!(players[0].files, files);
    }

    #[test]
    fn separate_windows_share_mpv_options_and_only_the_final_player_enters_pip() {
        let directory = TempDir::new("startup-separate").unwrap();
        let first = media_file(&directory, "first.mkv");
        let second = media_file(&directory, "second.mkv");
        let trailing = directory.path().join("missing.mkv").into_os_string();
        let players = StartupArguments::parse(
            [
                first.clone(),
                "-w".into(),
                second.clone(),
                trailing,
                "--pip".into(),
                "--mpv-volume=32".into(),
                "--".into(),
                "--no-resume-playback".into(),
                "--title=title=value".into(),
            ]
            .into_iter(),
            || false,
        )
        .unwrap()
        .players()
        .collect::<Vec<_>>();
        assert_eq!(players.len(), 2);
        assert_eq!(players[0].files, [first]);
        assert_eq!(players[1].files, [second]);
        for player in &players {
            assert_eq!(player.launch.volume, Some(32.0));
            assert_eq!(
                player.launch.engine,
                [
                    ("resume-playback".into(), "no".into()),
                    ("title".into(), "title=value".into())
                ]
            );
        }
        assert_eq!(players[0].launch.presentation, None);
        assert_eq!(
            players[1].launch.presentation,
            Some(Presentation::PictureInPicture)
        );
    }

    #[test]
    fn startup_skips_unavailable_inputs_before_grouping_and_preserves_one_error() {
        let directory = TempDir::new("startup-unavailable").unwrap();
        let first_missing = directory.path().join("missing 1.mkv").into_os_string();
        let local = media_file(&directory, "available 2.mkv");
        let url = OsString::from("https://example.net/clip.mkv?token=a%2Fb");
        let invalid_url = OsString::from("https://[");
        let parse_args = |args: Vec<OsString>| {
            StartupArguments::parse(args.into_iter(), || false)
                .unwrap()
                .players()
                .collect::<Vec<_>>()
        };
        let grouped = parse_args(vec![
            first_missing.clone(),
            local.clone(),
            invalid_url.clone(),
            url.clone(),
        ]);
        assert_eq!(grouped.len(), 1);
        assert_eq!(grouped[0].files, [local, url]);

        let unavailable = parse_args(vec!["-w".into(), first_missing.clone(), invalid_url]);
        assert_eq!(unavailable.len(), 1);
        assert_eq!(unavailable[0].files, [first_missing]);
    }

    #[test]
    fn local_file_urls_survive_grouping_with_native_filenames()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = TempDir::new("startup-file-urls")?;
        let folder = directory.path().join("Série #4");
        std::fs::create_dir(&folder)?;
        let folder_url = url::Url::from_directory_path(&folder)
            .map_err(|()| "Could not make the fixture's folder URL")?
            .to_string()
            .replacen("file://", "FILE://localhost", 1);
        let folder_url = OsString::from(folder_url);
        let native = media_file(&directory, "second.mkv");
        let missing = directory.path().join("Missing #3%20.mkv");
        let missing_url = url::Url::from_file_path(missing)
            .map_err(|()| "Could not make the missing fixture's file URL")?;
        for separate in [false, true] {
            let mut args = vec![
                folder_url.clone(),
                "file:///bad%00.mkv".into(),
                native.clone(),
                missing_url.as_str().into(),
                "--pip".into(),
            ];
            if separate {
                args.push("-w".into());
            }
            let players = StartupArguments::parse(args.into_iter(), || false)?
                .players()
                .collect::<Vec<_>>();
            let (last, earlier) = players.split_last().unwrap();
            assert_eq!(
                last.launch.presentation,
                Some(Presentation::PictureInPicture)
            );
            if separate {
                let [first] = earlier else {
                    panic!("Expected two windows");
                };
                assert_eq!(first.files.as_slice(), std::slice::from_ref(&folder_url));
                assert_eq!(first.launch.presentation, None);
                assert_eq!(last.files.as_slice(), std::slice::from_ref(&native));
            } else {
                assert!(earlier.is_empty());
                assert_eq!(last.files, [folder_url.clone(), native.clone()]);
            }
        }
        Ok(())
    }

    #[test]
    fn explicitly_piped_input_takes_precedence_and_can_be_cancelled() {
        let input = parse(&["--stdin", "-w", "ignored.mkv"])
            .unwrap()
            .players()
            .collect::<Vec<_>>();
        assert_eq!(input.len(), 1);
        assert!(input[0].launch.stdin);
        assert_eq!(input[0].files, [OsString::from("-")]);
        let disabled = parse(&["-", "--no-stdin", "real.mkv"])
            .unwrap()
            .players()
            .next()
            .unwrap();
        assert!(!disabled.launch.stdin);
        assert_eq!(disabled.files, [OsString::from("real.mkv")]);
    }

    #[test]
    fn malformed_and_conflicting_options_fail_before_launch() {
        for args in [
            &["--pip", "--music-mode"][..],
            &["--mpv-volume=NaN"],
            &["--mpv-pause=wrong"],
            &["--mpv-wid=123"],
            &["--mpv-"],
        ] {
            assert!(parse(args).is_err());
        }
    }

    #[test]
    fn argument_errors_keep_their_text() {
        let message = |args: &[&str]| parse(args).err().map(|error| error.to_string());
        for (args, expected) in [
            (
                &["--mpv-volume=300"][..],
                "The mpv volume option expects a number between 0 and 200",
            ),
            (
                &["--mpv-pause=maybe"][..],
                "The mpv pause option expects yes or no",
            ),
            (&["--mpv-vo=gpu"][..], "Riina manages the mpv vo option"),
            (&["--mpv-bad_name"][..], "An mpv option name is invalid"),
            (
                &["--music-mode", "--pip"][..],
                "Music Mode and Picture in Picture cannot be combined",
            ),
        ] {
            assert_eq!(message(args).as_deref(), Some(expected), "{args:?}");
        }
        let browser = StartupArguments::invocation(
            [crate::browser_links::FLAG].into_iter().map(OsString::from),
        )
        .err()
        .map(|error| error.to_string());
        assert_eq!(browser.as_deref(), Some("Missing Riina browser link"));
    }
}
