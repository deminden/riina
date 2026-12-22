//! Deliver browser links and desktop file selections to the running application.
#[cfg(any(target_os = "linux", windows))]
mod documents;
#[cfg(target_os = "linux")]
pub(crate) use documents::DesktopToken;
#[cfg(any(target_os = "linux", windows))]
pub(crate) use documents::Documents;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::{
    ApplicationEvents, clear_dock_menu, refresh_idle_menu, refresh_idle_plugins, show_idle_menu,
};
#[cfg(not(target_os = "macos"))]
pub(crate) fn refresh_idle_menu() {}
#[cfg(any(target_os = "macos", test))]
mod playback_menu_options;
#[cfg(test)]
mod playback_menu_tests;
#[cfg(unix)]
#[path = "browser_activation/unix.rs"]
mod transport;
#[cfg(windows)]
#[path = "browser_activation/windows.rs"]
mod transport;

use crate::{
    background::CancellableTask,
    browser_links::{Delivery, Inbox, Link, MAX_LINK_BYTES},
};
use sha2::{Digest, Sha256};
use std::{borrow::Cow, io, path::Path, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    runtime::Builder,
    time::timeout,
};

const DEADLINE: Duration = Duration::from_secs(2);
#[cfg(any(target_os = "linux", windows))]
const MAX_DOCUMENT_BYTES: usize = 256 * 1024;
#[cfg(any(target_os = "linux", windows))]
const MAX_PACKET_BYTES: usize = MAX_DOCUMENT_BYTES;
#[cfg(target_os = "macos")]
const MAX_PACKET_BYTES: usize = MAX_LINK_BYTES;

pub(crate) enum Request {
    Browser(String),
    #[cfg(any(target_os = "linux", windows))]
    Documents(Documents),
}

impl Request {
    #[cfg(target_os = "linux")]
    pub(crate) const DESKTOP_OPEN: &str = "--desktop-open";

    #[cfg(target_os = "linux")]
    pub(crate) fn documents(
        args: impl Iterator<Item = std::ffi::OsString>,
    ) -> Result<Option<Self>, String> {
        Documents::from_arguments(args).map(|documents| documents.map(Self::Documents))
    }

    /// The request a launch without switches makes of a running application.
    #[cfg(windows)]
    pub(crate) fn for_launch(args: &[std::ffi::OsString]) -> Option<Self> {
        Documents::from_launch(args).map(Self::Documents)
    }

    /// Other platforms deliver files through their own launcher protocol.
    #[cfg(not(windows))]
    pub(crate) fn for_launch(_args: &[std::ffi::OsString]) -> Option<Self> {
        None
    }

    /// Whether this process can carry out the request itself when no running
    /// application accepts it.
    pub(crate) fn can_open_here(&self) -> bool {
        match self {
            Self::Browser(_) => false,
            #[cfg(target_os = "linux")]
            Self::Documents(_) => false,
            #[cfg(windows)]
            Self::Documents(_) => true,
        }
    }

    /// Whether the receiver must be the same executable. A different copy, such
    /// as a new build beside the installed one, opens the files itself.
    fn needs_same_executable(&self) -> bool {
        self.can_open_here()
    }

    fn packet(&self) -> io::Result<Cow<'_, [u8]>> {
        match self {
            Self::Browser(link) if link.len() <= MAX_LINK_BYTES => Ok(link.as_bytes().into()),
            Self::Browser(_) => Err(invalid_packet("The browser link is too large")),
            #[cfg(any(target_os = "linux", windows))]
            Self::Documents(documents) => {
                documents.validate()?;
                let bytes = serde_json::to_vec(documents)?;
                if bytes.len() > MAX_DOCUMENT_BYTES {
                    return Err(invalid_packet("The desktop file selection is too large"));
                }
                Ok(bytes.into())
            }
        }
    }
}

fn invalid_packet(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn delivery(bytes: &[u8]) -> Option<Delivery> {
    #[cfg(any(target_os = "linux", windows))]
    if bytes.first() == Some(&b'{') {
        let documents: Documents = serde_json::from_slice(bytes).ok()?;
        documents.validate().ok()?;
        return Some(Delivery::Documents(documents));
    }
    Link::parse(std::str::from_utf8(bytes).ok()?)
        .ok()
        .map(Delivery::Link)
}

#[derive(Default)]
pub(crate) struct Activation {
    pub(crate) inbox: Inbox,
    worker: Option<CancellableTask>,
}

impl Activation {
    // None means the request was acknowledged by an existing application.
    pub(crate) fn prepare(profile: &Path, request: Option<Request>) -> io::Result<Option<Self>> {
        let packet = request.as_ref().map(Request::packet).transpose()?;
        let mut activation = Self::default();
        let endpoint = transport::Endpoint::new(&profile_id(profile))?;
        let runtime = Builder::new_current_thread().enable_all().build()?;
        let listener = {
            let _enter = runtime.enter();
            endpoint.listen()
        };
        match listener {
            Ok(listener) => {
                let inbox = activation.inbox.clone();
                activation.worker = Some(CancellableTask::spawn(
                    "browser-links",
                    move |shutdown| {
                        runtime.block_on(async move {
                        tokio::select! {
                            result = listener.serve(&inbox) => {
                                if let Err(error) = result {
                                    crate::diagnostics::warn!("Browser-link listener closed: {error}");
                                }
                            }
                            _ = shutdown => {}
                        }
                    });
                    },
                )?);
                #[cfg(target_os = "linux")]
                if let Some(Request::Documents(documents)) = request {
                    activation.inbox.push(Delivery::Documents(documents));
                }
            }
            Err(error) if transport::occupied(&error) => {
                if let (Some(request), Some(packet)) = (&request, packet) {
                    let sent = runtime.block_on(async {
                        timeout(DEADLINE, async {
                            let stream = endpoint.connect(request.needs_same_executable()).await?;
                            submit(stream, &packet).await
                        })
                        .await?
                    });
                    match sent {
                        Ok(()) => return Ok(None),
                        Err(error) if request.can_open_here() => {
                            crate::diagnostics::warn!("Opening in a separate application: {error}");
                        }
                        Err(error) => return Err(error),
                    }
                }
            }
            Err(error) => return Err(error),
        }
        Ok(Some(activation))
    }
}

fn profile_id(profile: &Path) -> String {
    let bytes = profile.as_os_str().as_encoded_bytes();
    Sha256::digest(bytes)[..12]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

async fn accept(mut stream: impl AsyncRead + AsyncWrite + Unpin, inbox: &Inbox) -> io::Result<()> {
    let len = stream.read_u32().await? as usize;
    if len == 0 || len > MAX_PACKET_BYTES {
        return Err(invalid_packet("Invalid activation packet size"));
    }
    let mut bytes = vec![0; len];
    stream.read_exact(&mut bytes).await?;
    let accepted = delivery(&bytes).is_some_and(|delivery| inbox.push(delivery));
    stream.write_u8(u8::from(accepted)).await?;
    // Keep a Windows pipe connected until its client has received the reply.
    let _ = stream.read_u8().await;
    Ok(())
}

async fn submit(mut stream: impl AsyncRead + AsyncWrite + Unpin, packet: &[u8]) -> io::Result<()> {
    stream.write_u32(packet.len() as u32).await?;
    stream.write_all(packet).await?;
    if stream.read_u8().await? == 1 {
        Ok(())
    } else {
        Err(io::Error::other(
            "The running Riina application could not accept the open request",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_profile_accepts_only_valid_packets_and_can_be_reclaimed_after_close() {
        let dir = riina_test_support::TempDir::new("browser-listener").unwrap();
        let profile = dir.path().join("preferences.json");
        let listener = Activation::prepare(&profile, None).unwrap().unwrap();
        let browser = |link: &str| Some(Request::Browser(link.into()));
        let invalid =
            Activation::prepare(&profile, browser("riina://quit?url=https://example.test"));
        assert!(invalid.is_err());
        let valid = "riina://open?url=https://example.test/movie.mkv";
        assert!(
            Activation::prepare(&profile, browser(valid))
                .unwrap()
                .is_none()
        );
        drop(listener);
        assert!(
            Activation::prepare(&profile, browser(valid))
                .unwrap()
                .is_some()
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_second_launch_hands_its_files_to_the_running_application() {
        let dir = riina_test_support::TempDir::new("explorer-listener").unwrap();
        let profile = dir.path().join("preferences.json");
        let launch =
            |args: &[&str]| Request::for_launch(&args.iter().map(Into::into).collect::<Vec<_>>());
        let files = [r"C:\media\second file.avi", r"C:\media\日本語.avi"];

        // The first launch opens its own files and keeps nothing queued.
        let running = Activation::prepare(&profile, launch(&files[..1]))
            .unwrap()
            .unwrap();
        for file in files {
            assert!(
                Activation::prepare(&profile, launch(&[file]))
                    .unwrap()
                    .is_none()
            );
        }
        assert_eq!(
            running.inbox.gather_documents(Duration::from_millis(50)),
            files
        );
        // A launch without files only asks the application to come forward.
        assert!(
            Activation::prepare(&profile, launch(&[]))
                .unwrap()
                .is_none()
        );

        drop(running);
        assert!(
            Activation::prepare(&profile, launch(&files))
                .unwrap()
                .is_some()
        );
    }

    #[cfg(windows)]
    #[test]
    fn only_plain_file_launches_are_handed_over() {
        let launch =
            |args: &[&str]| Request::for_launch(&args.iter().map(Into::into).collect::<Vec<_>>());
        for args in [
            &["--separate-windows", r"C:\media\clip.avi"][..],
            &["--no-stdin", r"C:\media\clip.avi"],
            &["https://example.test/clip.avi"],
            &["-"],
            &[""],
        ] {
            assert!(launch(args).is_none(), "{args:?}");
        }
        // The running application has another working directory.
        let Some(Request::Documents(documents)) = launch(&["clip.avi"]) else {
            panic!("A relative path should be handed over");
        };
        assert!(Path::new(&documents.paths[0]).is_absolute());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn desktop_activation_delivers_one_ordered_batch_of_local_paths() {
        let dir = riina_test_support::TempDir::new("desktop-open-listener").unwrap();
        let profile = dir.path().join("preferences.json");
        let _listener = Activation::prepare(&profile, None).unwrap().unwrap();
        let paths = ["/media/second file.avi", "/media/--pause\n日本語.avi"];
        let documents = serde_json::from_value(serde_json::json!({
            "paths": paths,
            "activation": "compositor-token",
        }))
        .unwrap();
        let request = Request::Documents(documents);
        let Some(Delivery::Documents(decoded)) = delivery(&request.packet().unwrap()) else {
            panic!("Invalid desktop document packet");
        };
        assert_eq!(decoded.paths, paths);
        assert_eq!(
            decoded.activation.unwrap().into_string(),
            "compositor-token"
        );
        assert!(
            Activation::prepare(&profile, Some(request))
                .unwrap()
                .is_none()
        );
        for path in [
            "--mpv-script=other.lua",
            "https://example.test/clip.avi",
            "/media/\0.avi",
        ] {
            assert!(Request::documents(std::iter::once(path.into())).is_err());
            assert!(
                Activation::prepare(
                    &profile,
                    Some(Request::Documents(Documents {
                        paths: vec![path.into()],
                        activation: None,
                    }))
                )
                .is_err()
            );
        }
        for token in [String::new(), "bad\0token".into(), "x".repeat(4097)] {
            let packet = serde_json::to_vec(&serde_json::json!({
                "paths": paths,
                "activation": token,
            }))
            .unwrap();
            assert!(delivery(&packet).is_none());
        }
    }
}
