use super::core_api::plugin_media_reference;
use super::permissions::AvailablePermissions;
use super::*;
use crate::plugin_http::perform_http_request;
use riina_core::control_preferences::SeekType;
use riina_core::plugin::Author;
use riina_test_support::TempDir;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::{io::Read, time::Instant};

pub(super) fn manifest(entry: PathBuf) -> Manifest {
    Manifest {
        name: "Example plugin".into(),
        identifier: "org.example.player-tools".into(),
        version: "1.0.0".into(),
        author: Author {
            name: "Example".into(),
            email: None,
            url: None,
        },
        description: None,
        entry,
        global_entry: None,
        permissions: Vec::new(),
        allowed_domains: Vec::new(),
        github_repo: None,
        github_version: None,
        sidebar_tab_name: None,
        subtitle_providers: Vec::new(),
        preferences_page: None,
        help_page: None,
        preference_defaults: serde_json::Map::new(),
    }
}

#[test]
fn exposes_only_the_host_apis_requested_and_granted_by_the_plugin() {
    let requested = vec!["show-osd".to_owned(), "show-alert".to_owned()];
    let events = execute_entry(
        r#"iina.log("ready"); iina.showOSD("Loaded"); iina.showAlert("Notice"); console.warn("done");"#,
        "org.example.player-tools",
        &requested,
        &requested,
    )
    .unwrap();

    assert_eq!(
        events,
        [
            HostEvent::Ui(UiEffect::Log("ready".into())),
            HostEvent::Ui(UiEffect::ShowOsd {
                message: "Loaded".into(),
                media_generation: Some(0),
            }),
            HostEvent::Ui(UiEffect::ShowAlert("Notice".into())),
            HostEvent::Console(console::Message {
                level: crate::diagnostics::Level::Warning,
                text: "done".into(),
            }),
        ]
    );
    assert!(
        execute_entry(
            "iina.showOSD('not granted')",
            "org.example.player-tools",
            &[],
            &[],
        )
        .is_err()
    );
    let denied = execute_entry(
        r#"try { iina.core.osd('not declared'); }
        catch (error) { iina.log(String(error).includes('show-osd') ? 'denied' : 'wrong error'); }"#,
        "org.example.player-tools",
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(denied, [HostEvent::Ui(UiEffect::Log("denied".into()))]);
}

#[test]
fn console_formats_values_and_preserves_severity() {
    use crate::diagnostics::Level;

    let events = execute_entry(
        r#"
        iina.console.log("ready", { enabled: true }, [1, 2], null, undefined, Symbol("key"));
        iina.console.warn(12, "ignored");
        iina.console.error(false);
        const date = new Date("2024-04-09T12:00:00Z");
        iina.console.log(date);
        iina.log(String(date));
        const cycle = {};
        cycle.next = cycle;
        console.warn(cycle);
        console.info("continuing");
        "#,
        "org.example.player-tools",
        &[],
        &[],
    )
    .unwrap();
    let HostEvent::Ui(UiEffect::Log(date)) = &events[4] else {
        panic!("expected a date reference");
    };
    let console = |level, text: &str| {
        HostEvent::Console(console::Message {
            level,
            text: text.into(),
        })
    };
    assert_eq!(
        events,
        [
            console(
                Level::Debug,
                "ready {\n  \"enabled\": true\n}\n[\n  1,\n  2\n]\n<null> <undefined> Symbol(key) "
            ),
            console(Level::Warning, "12"),
            console(Level::Error, "false"),
            console(Level::Debug, date),
            HostEvent::Ui(UiEffect::Log(date.clone())),
            console(Level::Warning, "<unserializable object>"),
            console(Level::Info, "continuing"),
        ]
    );
}

#[test]
fn refuses_ungranted_or_unsupported_capabilities_before_execution() {
    let requested = vec!["show-osd".to_owned()];
    assert!(
        execute_entry(
            "throw new Error('must not run')",
            "org.example.player-tools",
            &requested,
            &[],
        )
        .is_err()
    );
    assert!(
        execute_entry(
            "iina.overlay.loadFile('overlay.html')",
            "org.example.player-tools",
            &[],
            &[]
        )
        .is_err()
    );
    assert!(
        execute_entry(
            "iina.overlay.simpleMode()",
            "org.example.player-tools",
            &[],
            &[]
        )
        .is_err()
    );
    assert!(
        execute_entry("iina.overlay.show()", "org.example.player-tools", &[], &[])
            .unwrap()
            .is_empty()
    );
}

#[test]
fn permitted_overlay_calls_become_validated_platform_effects() {
    use riina_core::plugin::OverlayEffect;
    let permissions = vec!["video-overlay".to_owned()];
    let events = execute_entry(
        "iina.overlay.show(); iina.overlay.loadFile('ui/overlay.html'); iina.overlay.setClickable(true); iina.overlay.show(); iina.overlay.setOpacity(2); iina.overlay.postMessage('ready', {version: 2});",
        "org.example.player-tools",
        &permissions,
        &permissions,
    )
    .unwrap();

    assert_eq!(
        events,
        [
            HostEvent::Overlay(OverlayEffect::LoadPluginFile("ui/overlay.html".into())),
            HostEvent::Overlay(OverlayEffect::SetClickable(true)),
            HostEvent::Overlay(OverlayEffect::Show),
            HostEvent::Overlay(OverlayEffect::SetOpacity(1.0)),
            HostEvent::Overlay(OverlayEffect::PostMessage {
                name: "ready".into(),
                data: serde_json::json!({"version": 2}),
            }),
        ]
    );
    assert!(
        execute_entry(
            "iina.overlay.loadFile('../outside.html')",
            "org.example.player-tools",
            &permissions,
            &permissions,
        )
        .is_err()
    );
}

#[test]
fn plugin_file_api_scopes_private_paths_and_checks_external_access_grants() {
    let identifier = "org.example.files";
    let requested = vec!["file-system".to_owned()];
    let source = r#"
        iina.file.write('@data/state.txt', 'saved');
        iina.file.move('@data/state.txt', '@data/moved.txt');
        if (iina.file.exists('@data/state.txt')) throw new Error('source remains after move');
        if (!iina.file.exists('@data/moved.txt')) throw new Error('missing moved file');
        if (iina.file.read('@data/moved.txt') !== 'saved') throw new Error('read mismatch');
        const entry = iina.file.list('@data/').find(entry => entry.filename === 'moved.txt');
        if (entry?.path !== '/moved.txt') throw new Error('listing mismatch');
        iina.log(iina.file.read('@data' + entry.path));
        iina.file.delete('@data/moved.txt');
    "#;
    let events = execute_entry(source, identifier, &requested, &requested).unwrap();
    assert_eq!(events, [HostEvent::Ui(UiEffect::Log("saved".into()))]);

    assert!(execute_entry("iina.file.read('C:/Windows/win.ini')", identifier, &[], &[],).is_err());
    assert!(
        execute_entry(
            "iina.file.showInFinder('C:/Windows/win.ini')",
            identifier,
            &[],
            &[],
        )
        .is_err()
    );
    execute_entry(
        r#"try {
            iina.file.trash('@current/movie.mkv');
            throw new Error('ungranted trash succeeded');
        } catch (error) {
            if (!String(error).includes('file-system permission')) throw error;
        }"#,
        identifier,
        &[],
        &[],
    )
    .unwrap();
}

#[test]
#[ignore = "set RIINA_TEST_SECOND_VOLUME to a writable directory on another filesystem"]
fn cross_volume_plugin_moves_files_and_directories() {
    let volume = std::env::var_os("RIINA_TEST_SECOND_VOLUME")
        .expect("set RIINA_TEST_SECOND_VOLUME to a different filesystem from the test temp root");
    let destination = tempfile::tempdir_in(volume).unwrap();
    let identifier = "org.example.cross-volume-files";
    let permissions = vec!["file-system".to_owned()];
    let files = PluginFiles::temporary(identifier);
    let data = files.existing_path("@data/", false).unwrap();
    std::fs::create_dir_all(data.join("tree/nested/empty")).unwrap();
    std::fs::write(data.join("tree/nested/bytes.dat"), [0, 128, 255]).unwrap();
    std::fs::write(destination.path().join("occupied.txt"), "keep").unwrap();
    let destination_path = serde_json::to_string(destination.path().to_str().unwrap()).unwrap();
    let source = format!(
        r#"
        const target = {destination_path};
        iina.file.write('@data/source.txt', 'from plugin storage');
        try {{
            iina.file.move('@data/source.txt', target + '/occupied.txt');
            throw new Error('move overwrote an existing destination');
        }} catch (error) {{
            if (!String(error).includes('Move destination already exists')) throw error;
        }}
        iina.file.move('@data/source.txt', target + '/moved.txt');
        iina.file.move('@data/tree', target + '/moved-tree');
        iina.file.move(target + '/moved.txt', '@tmp/round-trip.txt');
        if (iina.file.read('@tmp/round-trip.txt') !== 'from plugin storage') {{
            throw new Error('text round trip failed');
        }}
        "#
    );
    execute_with_files(&source, identifier, &permissions, files).unwrap();

    let result = destination.path();
    assert_eq!(std::fs::read(result.join("occupied.txt")).unwrap(), b"keep");
    assert_eq!(
        std::fs::read(result.join("moved-tree/nested/bytes.dat")).unwrap(),
        [0, 128, 255]
    );
    assert!(result.join("moved-tree/nested/empty").is_dir());
    assert_eq!(std::fs::read_dir(result).unwrap().count(), 2);
}

#[test]
fn plugin_file_handles_expose_binary_seek_read_write_and_close() {
    let identifier = "org.example.file-handles";
    let files = PluginFiles::temporary(identifier);
    let requested = vec!["file-system".to_owned()];
    let source = r#"
        iina.file.write('@data/binary.dat', 'abcd');
        const writer = iina.file.handle('@data/binary.dat', 'write');
        writer.write(new Uint8Array([0, 255]));
        if (writer.offset() !== 2) throw new Error('write offset mismatch');
        writer.close();
        const reader = iina.file.handle('@data/binary.dat', 'read');
        const prefix = reader.read(2);
        if (prefix[0] !== 0 || prefix[1] !== 255) throw new Error('binary read mismatch');
        if (reader.offset() !== 2) throw new Error('read offset mismatch');
        reader.seekToEnd();
        if (reader.offset() !== 4) throw new Error('seek-to-end mismatch');
        reader.seekTo(0);
        const content = reader.readToEnd();
        if (content.length !== 4 || content[2] !== 99 || content[3] !== 100) {
            throw new Error('read-to-end mismatch');
        }
        reader.close();
    "#;
    execute_with_files(source, identifier, &requested, files.clone()).unwrap();
    let path = files.existing_path("@data/binary.dat", false).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), [0, 255, b'c', b'd']);
}

fn execute_with_files(
    source: &str,
    identifier: &str,
    permissions: &[String],
    files: PluginFiles,
) -> Result<Vec<HostEvent>, PluginRuntimeError> {
    PluginRuntimeSession::start_entry_with_context(
        source,
        identifier,
        permissions,
        permissions,
        None,
        None,
        PluginStorageContext {
            ui: Default::default(),
            plugin_name: "Test".into(),
            file_system: files,
            player_mpv: None,
            allowed_domains: Vec::new(),
            preferences: PluginPreferences::temporary(),
        },
    )?
    .drain_events()
}

#[test]
fn core_playback_methods_emit_typed_player_commands() {
    let events = execute_entry(
        "iina.core.pause(); iina.core.resume(); iina.core.stop(); iina.core.seek(-4.5, true); iina.core.seekTo(12); iina.core.setSpeed(1.25); iina.core.playChapter(2);",
        "org.example.core-api",
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(
        events,
        [
            HostEvent::Ui(UiEffect::CoreCommand(Command::SetPaused(true))),
            HostEvent::Ui(UiEffect::CoreCommand(Command::SetPaused(false))),
            HostEvent::Ui(UiEffect::CoreCommand(Command::Stop(None))),
            HostEvent::Ui(UiEffect::CoreCommand(Command::SeekWithType {
                seconds: -4.5,
                seek_type: SeekType::Exact,
            })),
            HostEvent::Ui(UiEffect::CoreCommand(Command::Seek {
                seconds: 12.0,
                absolute: true,
            })),
            HostEvent::Ui(UiEffect::CoreCommand(Command::Speed(1.25))),
            HostEvent::Ui(UiEffect::CoreCommand(Command::SelectChapter(2))),
        ]
    );
    assert!(
        execute_entry(
            "iina.core.seek(NaN, false)",
            "org.example.core-api",
            &[],
            &[]
        )
        .is_err()
    );
    assert!(execute_entry("iina.core.setSpeed(0)", "org.example.core-api", &[], &[]).is_err());
}

#[test]
fn core_ui_visibility_emits_the_iina_disable_ui_flag() {
    let events = execute_entry(
        "iina.core.setUIVisibility(true); iina.core.setUIVisibility(false);",
        "org.example.core-ui-visibility",
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(
        events,
        [
            HostEvent::Ui(UiEffect::SetUiVisibility(true)),
            HostEvent::Ui(UiEffect::SetUiVisibility(false)),
        ]
    );
}

#[test]
fn core_window_proxy_exposes_window_state_and_typed_mutations() {
    let pending = execute_entry(
        "iina.log(String(iina.core.window.loaded)); iina.log(String(iina.core.window.screens)); iina.core.window.ontop = true;",
        "org.example.core-window-pending",
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(
        pending,
        [
            HostEvent::Ui(UiEffect::Log("false".into())),
            HostEvent::Ui(UiEffect::Log("null".into())),
        ]
    );
    let identifier = "org.example.core-window";
    let execute_loaded = |source| {
        let files = PluginFiles::temporary(identifier);
        let mut context = crate::plugin_files::PluginPlayerFileContext::default();
        context.set_core_window_properties(
            BTreeMap::from([("loaded".into(), serde_json::json!(true))]).into(),
        );
        files.set_player_context(context);
        PluginRuntimeSession::start_entry_with_context(
            source,
            identifier,
            &[],
            &[],
            None,
            None,
            PluginStorageContext {
                ui: PluginUi::default(),
                plugin_name: identifier.into(),
                file_system: files,
                player_mpv: None,
                allowed_domains: Vec::new(),
                preferences: PluginPreferences::temporary(),
            },
        )?
        .drain_events()
    };
    let events = execute_loaded(
        r#"
            iina.log(String(iina.core.window.loaded));
            iina.core.window.frame = {x: 12, y: 34, width: 640, height: 360};
            iina.core.window.fullscreen = true;
            iina.core.window.pip = false;
            iina.core.window.ontop = true;
            iina.core.window.sidebar = 'playlist';
            iina.core.window.sidebar = undefined;
            iina.core.window.miniaturized = false;
        "#,
    )
    .unwrap();
    assert_eq!(
        events,
        [
            HostEvent::Ui(UiEffect::Log("true".into())),
            HostEvent::Ui(UiEffect::WindowAction(WindowAction::SetFrame {
                x: 12.0,
                y: 34.0,
                width: 640.0,
                height: 360.0,
            })),
            HostEvent::Ui(UiEffect::WindowAction(WindowAction::SetFullscreen(true))),
            HostEvent::Ui(UiEffect::WindowAction(WindowAction::SetPictureInPicture(
                false
            ))),
            HostEvent::Ui(UiEffect::WindowAction(WindowAction::SetOnTop(true))),
            HostEvent::Ui(UiEffect::WindowAction(WindowAction::SetSidebar(Some(
                "playlist".into()
            )))),
            HostEvent::Ui(UiEffect::WindowAction(WindowAction::SetSidebar(None))),
            HostEvent::Ui(UiEffect::WindowAction(WindowAction::SetMiniaturized(false))),
        ]
    );
    assert!(
        execute_loaded("iina.core.window.frame = {x: 0, y: 0, width: Infinity, height: 10};")
            .is_err()
    );
    assert!(execute_loaded("iina.core.window.fullscreen = 'yes';").is_err());
}

#[test]
fn core_track_apis_emit_typed_commands() {
    let events = execute_entry(
        r#"
        iina.core.audio.id = 4;
        iina.core.audio.id = null;
        iina.core.audio.id = 0;
        iina.core.audio.delay = 0.25;
        iina.core.audio.volume = 125;
        iina.core.audio.muted = true;
        iina.core.subtitle.id = 5;
        iina.core.subtitle.id = 0;
        iina.core.subtitle.secondID = 6;
        iina.core.subtitle.secondID = null;
        iina.core.subtitle.secondID = 0;
        iina.core.subtitle.delay = -0.5;
        iina.core.video.id = 7;
        iina.core.video.id = 0;
        "#,
        "org.example.core-track-api",
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(
        events,
        [
            HostEvent::Ui(UiEffect::CoreCommand(Command::SelectTrack {
                kind: riina_core::TrackKind::Audio,
                id: Some(4),
            })),
            HostEvent::Ui(UiEffect::CoreCommand(Command::SelectTrack {
                kind: riina_core::TrackKind::Audio,
                id: None,
            })),
            HostEvent::Ui(UiEffect::CoreCommand(Command::AudioDelay(0.25))),
            HostEvent::Ui(UiEffect::CoreCommand(Command::Volume(125.0))),
            HostEvent::Ui(UiEffect::CoreCommand(Command::SetMuted(true))),
            HostEvent::Ui(UiEffect::CoreCommand(Command::SelectTrack {
                kind: riina_core::TrackKind::Sub,
                id: Some(5),
            })),
            HostEvent::Ui(UiEffect::CoreCommand(Command::SelectTrack {
                kind: riina_core::TrackKind::Sub,
                id: None,
            })),
            HostEvent::Ui(UiEffect::CoreCommand(Command::SelectSecondarySubtitle(
                Some(6)
            ))),
            HostEvent::Ui(UiEffect::CoreCommand(Command::SelectSecondarySubtitle(
                None
            ))),
            HostEvent::Ui(UiEffect::CoreCommand(Command::SubtitleDelay(-0.5))),
            HostEvent::Ui(UiEffect::CoreCommand(Command::SelectTrack {
                kind: riina_core::TrackKind::Video,
                id: Some(7),
            })),
            HostEvent::Ui(UiEffect::CoreCommand(Command::SelectTrack {
                kind: riina_core::TrackKind::Video,
                id: None,
            })),
        ]
    );
    for invalid in ["-1", "1.5"] {
        assert!(
            execute_entry(
                &format!("iina.core.subtitle.secondID = {invalid};"),
                "org.example.core-track-api",
                &[],
                &[],
            )
            .is_err()
        );
    }
    assert!(
        execute_entry(
            "iina.core.audio.volume = 201;",
            "org.example.core-track-api",
            &[],
            &[],
        )
        .is_err()
    );
    assert!(
        execute_entry(
            "iina.core.audio.loadTrack('https://media.example/commentary.m4a');",
            "org.example.core-track-api",
            &[],
            &[],
        )
        .is_err()
    );
}

#[test]
fn core_status_chapter_recent_document_and_version_reads_follow_playback_context() {
    let identifier = "org.example.core-snapshot";
    let files = PluginFiles::temporary(identifier);
    files.set_player_context(
        PluginPlayerFileContext::new(None, BTreeMap::new())
            .with_core_snapshot(
                BTreeMap::from([
                    ("paused".into(), serde_json::json!(true)),
                    ("position".into(), serde_json::json!(17.25)),
                    ("title".into(), serde_json::json!("Sample")),
                ]),
                vec![serde_json::json!({"title":"Opening", "start":0.0})],
            )
            .with_core_version(serde_json::json!({
                "iina": "0.3.1",
                "build": "1234",
                "mpv": "mpv 0.41.0-git"
            }))
            .with_recent_documents(
                vec![serde_json::json!({
                    "name": "sample.mp4",
                    "url": "file:///Media/sample.mp4"
                })]
                .into(),
            )
            .with_playback_history(
                vec![serde_json::json!({
                    "name": "sample.mp4",
                    "url": "file:///Media/sample.mp4",
                    "date": 1_750_000_000_000_u64,
                    "progress": 12.5,
                    "duration": 80.0
                })]
                .into(),
            ),
    );
    let script = r#"
        if (iina.core.status.paused !== true) throw new Error('pause status mismatch');
        if (iina.core.status.position !== 17.25) throw new Error('position mismatch');
        if (iina.core.status.title !== 'Sample') throw new Error('title mismatch');
        if (iina.core.status.unknown !== undefined) throw new Error('unknown status should be undefined');
        const chapters = iina.core.getChapters();
        if (chapters.length !== 1 || chapters[0].title !== 'Opening' || chapters[0].start !== 0) {
            throw new Error('chapter snapshot mismatch');
        }
        const recent = iina.core.getRecentDocuments();
        if (recent.length !== 1 || recent[0].name !== 'sample.mp4' || recent[0].url !== 'file:///Media/sample.mp4') {
            throw new Error('recent-document snapshot mismatch');
        }
        const history = iina.core.getHistory();
        if (history.length !== 1 || history[0].name !== 'sample.mp4' ||
            history[0].url !== 'file:///Media/sample.mp4' ||
            !(history[0].date instanceof Date) || history[0].date.getTime() !== 1750000000000 ||
            history[0].progress !== 12.5 || history[0].duration !== 80) {
            throw new Error('playback-history snapshot mismatch');
        }
        const version = iina.core.getVersion();
        if (version.iina !== '0.3.1' || version.build !== '1234' || version.mpv !== 'mpv 0.41.0-git') {
            throw new Error('version snapshot mismatch');
        }
    "#;
    let session = PluginRuntimeSession::start_entry_with_context(
        script,
        identifier,
        &[],
        &[],
        None,
        None,
        PluginStorageContext {
            ui: Default::default(),
            plugin_name: "Test".into(),
            file_system: files,
            player_mpv: None,
            allowed_domains: Vec::new(),
            preferences: PluginPreferences::temporary(),
        },
    )
    .unwrap();
    assert!(session.drain_events().unwrap().is_empty());
}

#[test]
fn core_open_requires_the_matching_network_or_filesystem_grant() {
    let no_grant = AvailablePermissions::default();
    let network = AvailablePermissions {
        network_request: true,
        ..no_grant
    };
    let file_system = AvailablePermissions {
        file_system: true,
        ..no_grant
    };
    let identifier = "org.example.core-open";
    let files = PluginFiles::temporary(identifier);
    files
        .write_text("@data/clip.mkv", "fixture", false)
        .unwrap();
    let path = files
        .existing_path("@data/clip.mkv", false)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        execute_with_files("iina.core.open('@data/clip.mkv')", identifier, &[], files).unwrap(),
        [HostEvent::Ui(UiEffect::CoreCommand(Command::Load(path)))]
    );
    let files = PluginFiles::temporary("org.example.core-open-policy");
    assert!(
        plugin_media_reference(
            "https://media.example/video.mp4",
            &files,
            no_grant,
            &["media.example".into()],
        )
        .is_err()
    );
    assert_eq!(
        plugin_media_reference(
            "https://media.example/video.mp4",
            &files,
            network,
            &["media.example".into()],
        )
        .unwrap(),
        "https://media.example/video.mp4"
    );
    assert_eq!(
        plugin_media_reference(
            "smb://media.example/share/video.mkv",
            &files,
            network,
            &["media.example".into()],
        )
        .unwrap(),
        "smb://media.example/share/video.mkv"
    );
    assert!(
        plugin_media_reference(
            "rtsp://media.example/live",
            &files,
            no_grant,
            &["media.example".into()],
        )
        .is_err()
    );
    assert_eq!(
        plugin_media_reference(
            "rtsp://media.example/live",
            &files,
            network,
            &["media.example".into()],
        )
        .unwrap(),
        "rtsp://media.example/live"
    );
    assert!(
        plugin_media_reference(
            "rtmp://media.example/live/channel",
            &files,
            file_system,
            &["media.example".into()],
        )
        .is_err()
    );
    assert_eq!(
        plugin_media_reference(
            "rtmp://media.example/live/channel",
            &files,
            network,
            &["media.example".into()],
        )
        .unwrap(),
        "rtmp://media.example/live/channel"
    );
    assert_eq!(
        plugin_media_reference(
            "ytdl://https://media.example/watch?id=42",
            &files,
            network,
            &["media.example".into()],
        )
        .unwrap(),
        "ytdl://https://media.example/watch?id=42"
    );
    assert!(
        plugin_media_reference(
            "ytdl://https://media.example/watch?id=42",
            &files,
            network,
            &["elsewhere.example".into()],
        )
        .is_err()
    );
    assert!(
        plugin_media_reference(
            "https://media.example/video.mp4",
            &files,
            network,
            &["elsewhere.example".into()],
        )
        .is_err()
    );
    assert!(plugin_media_reference("C:/private/video.mp4", &files, no_grant, &[],).is_err());
}

#[test]
fn permission_gated_http_transport_returns_json_from_an_allowed_host() {
    use std::{io::Write, net::TcpListener};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut request = [0; 4096];
        let _ = stream.read(&mut request).unwrap();
        let body = r#"{"ready":true}"#;
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        )
        .unwrap();
    });
    let result = perform_http_request(
        "GET",
        &format!("http://{address}/health"),
        &serde_json::json!({}),
        &["127.0.0.1".into()],
    )
    .unwrap();
    server.join().unwrap();
    assert_eq!(result["statusCode"], 200);
    assert_eq!(result["data"]["ready"], true);
    assert_eq!(result["text"], r#"{"ready":true}"#);
}

#[test]
fn simple_mode_style_and_content_are_forwarded_after_activation() {
    use riina_core::plugin::OverlayEffect;
    let permissions = vec!["video-overlay".to_owned()];
    let events = execute_entry(
        "iina.overlay.setStyle('ignored before mode'); iina.overlay.simpleMode(); iina.overlay.setStyle('body { color: white; }'); iina.overlay.setContent('<b>Ready</b>');",
        "org.example.player-tools",
        &permissions,
        &permissions,
    )
    .unwrap();

    assert_eq!(
        events,
        [
            HostEvent::Overlay(OverlayEffect::EnterSimpleMode),
            HostEvent::Overlay(OverlayEffect::SetStyle("body { color: white; }".into())),
            HostEvent::Overlay(OverlayEffect::SetContent("<b>Ready</b>".into())),
        ]
    );
}

#[test]
fn overlay_listener_registration_keeps_the_source_api_shape() {
    use riina_core::plugin::OverlayEffect;
    let permissions = vec!["video-overlay".to_owned()];
    let events = execute_entry(
        "iina.overlay.simpleMode(); iina.overlay.onMessage('reply', () => {});",
        "org.example.player-tools",
        &permissions,
        &permissions,
    )
    .unwrap();
    assert_eq!(
        events,
        [
            HostEvent::Overlay(OverlayEffect::EnterSimpleMode),
            HostEvent::Overlay(OverlayEffect::ListenMessage("reply".into())),
        ]
    );
}

#[test]
fn persistent_session_delivers_overlay_messages_to_registered_callbacks() {
    let permissions = vec!["video-overlay".to_owned()];
    let session = PluginRuntimeSession::start_entry(
        "iina.overlay.simpleMode(); iina.overlay.onMessage('reply', value => iina.log(value.answer));",
        "org.example.player-tools",
        &permissions,
        &permissions,
    )
    .unwrap();
    assert!(session.drain_events().unwrap().iter().any(|event| {
        matches!(event, HostEvent::Overlay(OverlayEffect::ListenMessage(name)) if name == "reply")
    }));
    session
        .deliver_overlay_message("unregistered".into(), serde_json::json!(null))
        .unwrap();
    session
        .deliver_overlay_message("reply".into(), serde_json::json!({"answer": "received"}))
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let events = session.drain_events().unwrap();
        if events.iter().any(
            |event| matches!(event, HostEvent::Ui(UiEffect::Log(message)) if message == "received"),
        ) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "plugin callback was not delivered"
        );
        std::thread::yield_now();
    }
}

#[test]
fn sidebar_api_emits_confined_document_and_visibility_effects() {
    let events = execute_entry(
        "iina.sidebar.show(); iina.sidebar.loadFile('sidebar/index.html'); iina.sidebar.show(); iina.sidebar.hide();",
        "org.example.sidebar",
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(
        events,
        [
            HostEvent::Sidebar(PluginSidebarEffect::LoadFile("sidebar/index.html".into())),
            HostEvent::Sidebar(PluginSidebarEffect::Show),
            HostEvent::Sidebar(PluginSidebarEffect::Hide),
        ]
    );
    assert!(
        execute_entry(
            "iina.sidebar.loadFile('../outside.html')",
            "org.example.sidebar",
            &[],
            &[],
        )
        .is_err()
    );
}

#[test]
fn persistent_sidebar_session_delivers_only_registered_messages() {
    let session = PluginRuntimeSession::start_entry(
        "iina.sidebar.loadFile('sidebar/index.html'); iina.sidebar.onMessage('ready', value => iina.log(value.answer));",
        "org.example.sidebar",
        &[],
        &[],
    )
    .unwrap();
    assert!(matches!(
        session.drain_events().unwrap().as_slice(),
        [
            HostEvent::Sidebar(PluginSidebarEffect::LoadFile(_)),
            HostEvent::Sidebar(PluginSidebarEffect::ListenMessage(name))
        ] if name == "ready"
    ));
    session
        .deliver_sidebar_message("ignored".into(), serde_json::Value::Null)
        .unwrap();
    session
        .deliver_sidebar_message("ready".into(), serde_json::json!({"answer": "received"}))
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let events = session.drain_events().unwrap();
        if events.iter().any(
            |event| matches!(event, HostEvent::Ui(UiEffect::Log(message)) if message == "received"),
        ) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "sidebar callback was not delivered"
        );
        std::thread::yield_now();
    }
}

#[test]
fn plugin_menu_snapshot_and_action_callback_reach_the_host() {
    let session = PluginRuntimeSession::start_entry(
        "const entry = iina.menu.item('Toggle', item => iina.log(item.selected ? 'checked' : 'clear'), { selected: true, keyBinding: 'Cmd+T' }); iina.menu.addItem(entry); iina.menu.removeAt(0); iina.menu.addItem(entry);",
        "org.example.player-tools",
        &[],
        &[],
    )
    .unwrap();
    let events = session.drain_events().unwrap();
    assert!(events.iter().any(|event| matches!(event,
        HostEvent::MenuUpdate(items)
            if items.len() == 1
                && items[0].title == "Toggle"
                && items[0].selected
                && items[0].key_binding.as_deref() == Some("Cmd+T")
    )));

    session.deliver_plugin_menu_action("menu-1".into()).unwrap();
    session.flush_events(Duration::from_secs(1)).unwrap();
    assert!(session.drain_events().unwrap().iter().any(
        |event| matches!(event, HostEvent::Ui(UiEffect::Log(message)) if message == "checked")
    ));
}

#[test]
fn queued_playback_callback_keeps_its_media_generation_through_microtasks() {
    let root = TempDir::new("plugin-playback-notification").unwrap();
    let mut manifest = manifest("player.js".into());
    manifest.global_entry = Some("global.js".into());
    manifest.permissions.push("show-osd".into());
    std::fs::write(
        root.path().join(&manifest.entry),
        "iina.event.on('iina.file-started', () => Promise.resolve().then(() => iina.core.osd('Opening')));",
    )
    .unwrap();
    std::fs::write(
        root.path().join("global.js"),
        "iina.core.osd('Application');",
    )
    .unwrap();
    let global = PluginRuntimeSession::start_package_global_entry(
        root.path(),
        &manifest,
        &manifest.permissions,
        Default::default(),
    )
    .unwrap();
    assert_eq!(
        global.drain_events().unwrap(),
        [HostEvent::Ui(UiEffect::ShowOsd {
            message: "Application".into(),
            media_generation: None,
        })]
    );

    let session =
        PluginRuntimeSession::start_package_entry(root.path(), &manifest, &manifest.permissions)
            .unwrap();
    session
        .update_player_file_context(PluginPlayerFileContext::default().with_media_generation(12));
    session
        .deliver_event_at("iina.file-started", None, Some(11))
        .unwrap();
    session.deliver_event("iina.file-started", None).unwrap();
    session.flush_events(Duration::from_secs(1)).unwrap();
    assert_eq!(
        session.drain_events().unwrap(),
        [11, 12].map(|generation| HostEvent::Ui(UiEffect::ShowOsd {
            message: "Opening".into(),
            media_generation: Some(generation),
        }))
    );
}

#[test]
fn persistent_session_delivers_player_events_and_unregisters_listeners() {
    let session = PluginRuntimeSession::start_entry(
        "iina.event.on('iina.file-started', () => iina.log('started')); iina.event.on('iina.file-loaded', url => iina.log(url)); iina.event.on('iina.window-loaded', () => iina.log('window-loaded')); iina.event.on('iina.window-resized', frame => iina.log(String(frame.width))); iina.event.on('iina.window-size-adjusted', frame => iina.log(`adjusted:${frame.width}`)); iina.event.on('iina.pip.changed', value => iina.log(`pip:${value}`)); iina.event.on('iina.music-mode.changed', value => iina.log(`music:${value}`)); iina.event.on('iina.window-main.changed', value => iina.log(`main:${value}`)); iina.event.on('mpv.pause.changed', value => iina.log(String(value))); iina.event.on('mpv.cache-buffering-state.changed', value => iina.log(String(value)));",
        "org.example.player-events",
        &[],
        &[],
    )
    .unwrap();
    assert!(session.is_subscribed_to_player_event("iina.file-started"));
    assert!(session.is_subscribed_to_player_event("iina.file-loaded"));
    assert!(session.is_subscribed_to_player_event("iina.window-loaded"));
    assert!(session.is_subscribed_to_player_event("iina.window-resized"));
    assert!(session.is_subscribed_to_player_event("iina.window-size-adjusted"));
    assert!(session.is_subscribed_to_player_event("iina.pip.changed"));
    assert!(session.is_subscribed_to_player_event("iina.music-mode.changed"));
    assert!(session.is_subscribed_to_player_event("iina.window-main.changed"));
    assert!(session.is_subscribed_to_player_event("mpv.pause.changed"));
    assert!(session.is_subscribed_to_player_event("mpv.cache-buffering-state.changed"));
    assert_eq!(
        session.take_mpv_property_observation_requests(),
        ["cache-buffering-state", "pause"]
    );
    assert!(session.take_mpv_property_observation_requests().is_empty());
    session
        .deliver_player_event("iina.file-started".into(), serde_json::Value::Null)
        .unwrap();
    session
        .deliver_player_event(
            "iina.file-loaded".into(),
            serde_json::json!("file:///media/example.mkv"),
        )
        .unwrap();
    session
        .deliver_player_event("iina.window-loaded".into(), serde_json::Value::Null)
        .unwrap();
    session
        .deliver_player_event(
            "iina.window-resized".into(),
            serde_json::json!({"x": 10, "y": 15, "width": 800, "height": 450}),
        )
        .unwrap();
    session
        .deliver_player_event("iina.pip.changed".into(), serde_json::json!(true))
        .unwrap();
    session
        .deliver_player_event("iina.music-mode.changed".into(), serde_json::json!(true))
        .unwrap();
    session
        .deliver_player_event("iina.window-main.changed".into(), serde_json::json!(true))
        .unwrap();
    session
        .deliver_player_event("mpv.pause.changed".into(), serde_json::json!(true))
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(1);
    let mut seen = Vec::new();
    loop {
        seen.extend(session.drain_events().unwrap());
        let file_loaded = seen.iter().any(|event| {
            matches!(event, HostEvent::Ui(UiEffect::Log(message)) if message == "file:///media/example.mkv")
        });
        let file_started = seen.iter().any(
            |event| matches!(event, HostEvent::Ui(UiEffect::Log(message)) if message == "started"),
        );
        let paused = seen.iter().any(
            |event| matches!(event, HostEvent::Ui(UiEffect::Log(message)) if message == "true"),
        );
        let window_loaded = seen
            .iter()
            .any(|event| matches!(event, HostEvent::Ui(UiEffect::Log(message)) if message == "window-loaded"));
        let window_resized = seen.iter().any(
            |event| matches!(event, HostEvent::Ui(UiEffect::Log(message)) if message == "800"),
        );
        let pip_changed = seen.iter().any(
            |event| matches!(event, HostEvent::Ui(UiEffect::Log(message)) if message == "pip:true"),
        );
        let music_mode_changed = seen
            .iter()
            .any(|event| matches!(event, HostEvent::Ui(UiEffect::Log(message)) if message == "music:true"));
        let main_window_changed = seen
            .iter()
            .any(|event| matches!(event, HostEvent::Ui(UiEffect::Log(message)) if message == "main:true"));
        if file_started
            && file_loaded
            && paused
            && window_loaded
            && window_resized
            && pip_changed
            && music_mode_changed
            && main_window_changed
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "player event callback was not delivered: {seen:?}"
        );
        std::thread::yield_now();
    }

    let removed = PluginRuntimeSession::start_entry(
        "const listener = iina.event.on('iina.file-loaded', url => iina.log(url)); iina.event.off('iina.file-loaded', listener);",
        "org.example.player-events-off",
        &[],
        &[],
    )
    .unwrap();
    assert!(!removed.is_subscribed_to_player_event("iina.file-loaded"));
    removed
        .deliver_player_event(
            "iina.file-loaded".into(),
            serde_json::json!("file:///media/ignored.mkv"),
        )
        .unwrap();
    assert!(removed.drain_events().unwrap().is_empty());
}

#[test]
fn player_event_listener_rejects_invalid_names() {
    assert!(
        execute_entry(
            "iina.event.on('mpv..changed', () => {});",
            "org.example.invalid-player-event",
            &[],
            &[],
        )
        .is_err()
    );
}

#[test]
fn overlay_host_output_is_bounded_across_repeated_large_calls() {
    let permissions = vec!["video-overlay".to_owned()];
    let events = execute_entry(
        "iina.overlay.simpleMode(); const payload = 'x'.repeat(1048576); for (let i = 0; i < 8; i++) iina.overlay.setContent(payload);",
        "org.example.player-tools",
        &permissions,
        &permissions,
    )
    .unwrap();
    let output_bytes = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Overlay(OverlayEffect::SetContent(content)) => Some(content.len()),
            _ => None,
        })
        .sum::<usize>();
    assert!(output_bytes <= MAX_HOST_OUTPUT_BYTES);
    assert!(output_bytes < 8 * 1024 * 1024);
}

#[test]
fn interrupts_unbounded_entry_code() {
    let started = Instant::now();
    let result = execute_entry("while (true) {}", "org.example.player-tools", &[], &[]);
    assert!(result.is_err());
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn bounds_source_and_host_output() {
    let too_large = " ".repeat(MAX_ENTRY_BYTES + 1);
    assert!(execute_entry(&too_large, "org.example.player-tools", &[], &[]).is_err());

    let many_logs = (0..MAX_HOST_EVENTS + 10)
        .map(|index| format!("iina.log('{index}')"))
        .collect::<Vec<_>>()
        .join(";");
    let events = execute_entry(&many_logs, "org.example.player-tools", &[], &[]).unwrap();
    assert_eq!(events.len(), MAX_HOST_EVENTS);
}

#[test]
fn package_entry_must_resolve_inside_its_installed_root() {
    let directory = TempDir::new("plugin-package").unwrap();
    let root = directory.path().join("package");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("entry.js"), "iina.log('inside')").unwrap();
    let events = execute_package_entry(&root, &manifest("entry.js".into()), &[]).unwrap();
    assert_eq!(events, [HostEvent::Ui(UiEffect::Log("inside".into()))]);

    let sibling_entry = directory.path().join("sibling.js");
    std::fs::write(&sibling_entry, "iina.log('outside')").unwrap();
    let traversal_entry = PathBuf::from("..").join("sibling.js");
    assert!(execute_package_entry(&root, &manifest(traversal_entry), &[]).is_err());
}

#[test]
fn plugin_visible_host_api_errors_keep_their_text() {
    let granted = [
        "network-request",
        "file-system",
        "video-overlay",
        "show-alert",
    ]
    .map(str::to_owned);
    let events = execute_entry(
        r#"const record = (label, action) => {
            try { action(); iina.log(`${label}: no error`); }
            catch (error) { iina.log(`${label}: ${String(error)}`); }
        };
        record('core', () => iina.core.osd('not declared'));
        record('core track', () => iina.core.audio.loadTrack(''));
        record('mpv', () => iina.mpv.command('', []));
        record('mpv hook', () => iina.mpv.addHook('', 0, () => {}));
        record('file', () => iina.file.read('@data/missing.txt'));
        record('timer', () => setTimeout(() => {}, 1e12));
        record('preferences', () => iina.preferences.set('key', () => {}));
        record('ws', () => iina.ws.createServer({ port: -1 }));
        record('menu', () => iina.menu.addItem(null));
        record('sidebar', () => iina.sidebar.loadFile('../outside.html'));
        record('overlay', () => iina.overlay.loadFile('../outside.html'));
        record('standalone', () => iina.standaloneWindow.loadFile('../outside.html'));
        record('event', () => iina.event.on('not.an.event', () => {}));
        const recordAsync = (label, action) => Promise.resolve()
            .then(action)
            .then(() => iina.log(`${label}: no error`), (error) => iina.log(`${label}: ${String(error)}`));
        recordAsync('http', () => iina.http.get('https://not-allowed.example/'));"#,
        "org.example.error-text",
        &granted,
        &granted,
    )
    .unwrap();
    let logs = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Ui(UiEffect::Log(text)) => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        logs,
        [
            concat!(
                "core: TypeError: Error converting from js 'iina.core'",
                " into type 'a valid permitted player command': ",
                "core.osd requires the show-osd permission",
            ),
            concat!(
                "core track: TypeError: Error converting from js 'iina.core'",
                " into type 'a valid permitted player command': ",
                "File paths must be absolute or use @data/ and @tmp/",
            ),
            concat!(
                "mpv: TypeError: Error converting from js 'iina.mpv' into type 'valid player operation': ",
                "This native command is outside the plugin playback capability",
            ),
            concat!(
                "mpv hook: TypeError: Error converting from js 'iina.mpv.addHook' into type 'mpv hook': ",
                "The player engine is unavailable",
            ),
            concat!(
                "file: TypeError: Error converting from js 'plugin file'",
                " into type 'an allowed plugin path': ",
                "File does not exist",
            ),
            concat!(
                "timer: TypeError: Error converting from js 'timer delay'",
                " into type 'finite delay up to one day': ",
                "Plugin timer delay must be between 0 and 86400000 milliseconds",
            ),
            concat!(
                "preferences: TypeError: Error converting from js 'iina.preferences'",
                " into type 'an available plugin preference': ",
                "Plugin preferences require JSON values",
            ),
            concat!(
                "ws: TypeError: Error converting from js 'iina.ws' into type 'WebSocket operation': ",
                "The network-listener permission is required",
            ),
            "menu: TypeError: item must be a plugin menu item",
            concat!(
                "sidebar: TypeError: Error converting from js 'sidebar request'",
                " into type 'valid sidebar effect': ",
                "Overlay files must use a safe relative plugin path",
            ),
            concat!(
                "overlay: TypeError: Error converting from js 'overlay request'",
                " into type 'valid overlay effect': ",
                "Overlay files must use a safe relative plugin path",
            ),
            concat!(
                "standalone: TypeError: Error converting from js 'iina.standaloneWindow'",
                " into type 'window': ",
                "Expected a safe relative plugin path",
            ),
            "event: Error: Incorrect event name syntax: not.an.event",
            concat!(
                "http: TypeError: Error converting from js 'HTTP request'",
                " into type 'valid allowed request': ",
                "Plugin is not allowed to access this URL",
            ),
        ]
    );
}
