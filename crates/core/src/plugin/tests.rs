use super::{overlay::MAX_OVERLAY_TEXT_BYTES, *};

const MANIFEST: &str = r#"{
    "name":"Sample plugin",
    "identifier":"org.example.sample",
    "version":"1.2.3",
    "author":{"name":"Example author","email":"a@example.org"},
    "entry":"main.js",
    "globalEntry":"global.js",
    "permissions":["show-osd","network-request","future-permission"],
    "allowedDomains":["example.org","*.media.example"],
    "ghRepo":"example/sample",
    "ghVersion":1
}"#;

#[test]
fn manifest_errors_preserve_field_and_package_diagnostics() {
    let input = MANIFEST.replace("Sample plugin", "");
    let error = Manifest::parse(&input).unwrap_err();
    assert!(matches!(error, PluginManifestError::EmptyField("name")));
    assert_eq!(
        error.to_string(),
        "Plugin manifest field name cannot be empty"
    );

    let package = riina_test_support::TempDir::new("manifest-entry").unwrap();
    fs::write(package.path().join("Info.json"), MANIFEST).unwrap();
    let error = Manifest::load_from_directory(package.path()).unwrap_err();
    assert!(
        matches!(&error, PluginManifestError::UnavailableFile { path, .. } if path == Path::new("main.js"))
    );
    assert!(
        error
            .to_string()
            .starts_with("Plugin file main.js is unavailable: ")
    );
}

#[test]
fn manifest_keeps_declared_intent_and_separates_known_permissions() {
    let manifest = Manifest::parse(MANIFEST).unwrap();
    assert_eq!(manifest.identifier, "org.example.sample");
    assert_eq!(manifest.entry, PathBuf::from("main.js"));
    assert_eq!(manifest.permissions.len(), 3);
    assert_eq!(
        manifest.known_permissions().collect::<Vec<_>>(),
        [Permission::ShowOsd, Permission::NetworkRequest]
    );
    assert_eq!(
        manifest.unknown_permissions().collect::<Vec<_>>(),
        ["future-permission"]
    );
    assert!(Permission::NetworkRequest.is_dangerous());
    assert!(!Permission::ShowOsd.is_dangerous());
}

#[test]
fn manifest_preserves_valid_subtitle_provider_declarations() {
    let mut document: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
    document["subtitleProviders"] = serde_json::json!([
        {"id":"captions.en", "name":"English captions"},
        {"id":"missing-label"},
        {"id":"captions.en", "name":"Duplicate"},
        {"id":"captions.fr", "name":"Sous-titres"}
    ]);
    let manifest = Manifest::parse(&document.to_string()).unwrap();
    assert_eq!(
        manifest
            .subtitle_providers
            .iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>(),
        ["captions.en", "captions.fr"]
    );
}

#[test]
fn manifest_settings_pages_are_optional_and_confined() {
    let mut json: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
    for invalid in ["../settings.html", "https://example.invalid/settings.html"] {
        json["preferencesPage"] = invalid.into();
        assert!(
            Manifest::parse(&json.to_string())
                .unwrap()
                .preferences_page
                .is_none()
        );
    }

    let package = riina_test_support::TempDir::new("manifest-settings").unwrap();
    let root = package.path();
    json["preferencesPage"] = "settings.html".into();
    fs::write(root.join("Info.json"), json.to_string()).unwrap();
    fs::write(root.join("main.js"), "").unwrap();
    fs::write(root.join("global.js"), "").unwrap();
    assert!(
        Manifest::load_from_directory(root)
            .unwrap()
            .preferences_page
            .is_none()
    );
    fs::write(root.join("settings.html"), "<!doctype html>").unwrap();
    assert_eq!(
        Manifest::load_from_directory(root)
            .unwrap()
            .preferences_page
            .as_deref(),
        Some(Path::new("settings.html"))
    );
}

#[test]
fn manifest_help_accepts_confined_documents_and_absolute_web_urls() {
    let mut json: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
    for invalid in [
        "../elsewhere.html",
        "file:///tmp/readme.html",
        "https:///example.invalid/help",
        "https://user:password@example.invalid/help",
    ] {
        json["helpPage"] = invalid.into();
        assert!(
            Manifest::parse(&json.to_string())
                .unwrap()
                .help_page
                .is_none()
        );
    }
    let root = riina_test_support::TempDir::new("manifest-help").unwrap();
    let root = root.path();
    fs::write(root.join("main.js"), "").unwrap();
    fs::write(root.join("global.js"), "").unwrap();
    json["helpPage"] = "https://example.invalid/help#options".into();
    fs::write(root.join("Info.json"), json.to_string()).unwrap();
    assert_eq!(
        Manifest::load_from_directory(root).unwrap().help_page,
        Some(HelpPage::Remote(
            url::Url::parse("https://example.invalid/help#options").unwrap()
        )),
    );
    json["helpPage"] = "docs/help.html".into();
    fs::write(root.join("Info.json"), json.to_string()).unwrap();
    assert!(
        Manifest::load_from_directory(root)
            .unwrap()
            .help_page
            .is_none()
    );
    fs::create_dir(root.join("docs")).unwrap();
    fs::write(root.join("docs/help.html"), "<p>Help</p>").unwrap();
    assert_eq!(
        Manifest::load_from_directory(root).unwrap().help_page,
        Some(HelpPage::Package("docs/help.html".into())),
    );
}

#[test]
fn manifest_reads_a_bounded_sidebar_tab_label() {
    let json = MANIFEST.replace(
        "\"ghVersion\":1",
        "\"ghVersion\":1,\"sidebarTab\":{\"name\":\" Online Media \"}",
    );
    assert_eq!(
        Manifest::parse(&json).unwrap().sidebar_tab_name.as_deref(),
        Some("Online Media")
    );

    for name in ["x".repeat(129), "invalid\nlabel".to_owned()] {
        let json = MANIFEST.replace(
            "\"ghVersion\":1",
            &format!(
                "\"ghVersion\":1,\"sidebarTab\":{{\"name\":{}}}",
                serde_json::json!(name)
            ),
        );
        assert!(Manifest::parse(&json).is_err(), "accepted label {name:?}");
    }

    let json = MANIFEST.replace(
        "\"ghVersion\":1",
        "\"ghVersion\":1,\"sidebarTab\":{\"name\":23}",
    );
    assert_eq!(Manifest::parse(&json).unwrap().sidebar_tab_name, None);

    let json = MANIFEST.replace(
        "\"ghVersion\":1",
        "\"ghVersion\":1,\"sidebarTab\":{\"name\":\" \"}",
    );
    assert_eq!(Manifest::parse(&json).unwrap().sidebar_tab_name, None);
}

#[test]
fn manifest_sidebar_labels_follow_the_selected_locale_and_fallbacks() {
    let json = MANIFEST.replace(
        "\"ghVersion\":1",
        "\"ghVersion\":1,\"sidebarTab\":{\"name\":\"Sidebar\"},\
            \"localized\":{\
                \"fr-CA\":{\"sidebarTab\":{\"name\":\"Médias\"}},\
                \"fr\":{\"sidebarTab\":{\"name\":\"French\"}},\
                \"en\":{\"sidebarTab\":{\"name\":\"Online\"}}\
            }",
    );
    for (locale, expected) in [
        (Some("fr-CA"), "Médias"),
        (Some("fr-BE"), "French"),
        (Some("de-DE"), "Online"),
        (None, "Sidebar"),
    ] {
        assert_eq!(
            Manifest::parse_with_locale(&json, locale)
                .unwrap()
                .sidebar_tab_name
                .as_deref(),
            Some(expected),
            "locale {locale:?}"
        );
    }
}

#[test]
fn manifest_rejects_invalid_identity_and_escaping_entry_paths() {
    for (from, to) in [
        ("org.example.sample", "not-a-domain"),
        ("main.js", "../main.js"),
        ("main.js", "sub/../../main.js"),
    ] {
        let json = MANIFEST
            .replace(from, to)
            .replace("future-permission", "show-alert");
        assert!(
            Manifest::parse(&json).is_err(),
            "unexpectedly accepted {to}"
        );
    }
}

#[test]
fn domain_patterns_are_host_only_and_allow_subdomain_wildcards() {
    assert!(valid_domain_pattern("*"));
    assert!(valid_domain_pattern("*.example.org"));
    assert!(valid_domain_pattern("video.example.org"));
    assert!(!valid_domain_pattern("https://example.org"));
    assert!(!valid_domain_pattern("*."));
}

#[test]
fn network_urls_match_declared_http_hosts_only() {
    let domains = vec!["example.org".to_owned(), "*.media.example".to_owned()];
    assert!(network_url_allowed("https://example.org/watch", &domains));
    assert!(network_url_allowed(
        "http://cdn.media.example:8080/watch",
        &domains
    ));
    assert!(!network_url_allowed("https://sub.example.org/", &domains));
    assert!(!network_url_allowed("https://notexample.org/", &domains));
    assert!(!network_url_allowed("file:///etc/passwd", &domains));
    assert!(!network_url_allowed(
        "https://user@example.org/watch",
        &domains
    ));
}

#[test]
fn overlay_starts_hidden_and_ignores_visibility_requests_until_loaded() {
    let mut overlay = OverlayState::default();
    assert!(!overlay.is_loaded());
    assert!(!overlay.is_visible());
    assert_eq!(overlay.opacity(), 1.0);
    assert!(!overlay.is_clickable());
    assert!(overlay.apply(OverlayIntent::Show).unwrap().is_empty());
    assert!(!overlay.is_visible());
}

#[test]
fn overlay_file_load_is_relative_and_simple_mode_accepts_bounded_content() {
    let mut overlay = OverlayState::default();
    assert!(
        overlay
            .apply(OverlayIntent::LoadFile(PathBuf::from("../outside.html")))
            .is_err()
    );
    assert_eq!(
        overlay
            .apply(OverlayIntent::LoadFile(PathBuf::from("overlay/index.html")))
            .unwrap(),
        [OverlayEffect::LoadPluginFile(PathBuf::from(
            "overlay/index.html"
        ))]
    );
    assert!(!overlay.is_visible());
    assert!(
        overlay
            .apply(OverlayIntent::SetContent(
                "<p>before simple mode</p>".into()
            ))
            .unwrap()
            .is_empty()
    );

    assert_eq!(
        overlay.apply(OverlayIntent::SimpleMode).unwrap(),
        [OverlayEffect::EnterSimpleMode]
    );
    assert_eq!(
        overlay
            .apply(OverlayIntent::SetContent("<p>Ready</p>".into()))
            .unwrap(),
        [OverlayEffect::SetContent("<p>Ready</p>".into())]
    );
    assert_eq!(
        overlay
            .apply(OverlayIntent::SetStyle("p { color: white; }".into()))
            .unwrap(),
        [OverlayEffect::SetStyle("p { color: white; }".into())]
    );
    assert!(
        overlay
            .apply(OverlayIntent::SetContent(
                "x".repeat(MAX_OVERLAY_TEXT_BYTES + 1)
            ))
            .is_err()
    );
}

#[test]
fn overlay_visibility_opacity_clickability_and_messages_are_typed() {
    let mut overlay = OverlayState::default();
    overlay.apply(OverlayIntent::SimpleMode).unwrap();
    assert_eq!(
        overlay.apply(OverlayIntent::SetOpacity(2.0)).unwrap(),
        [OverlayEffect::SetOpacity(1.0)]
    );
    assert!(overlay.apply(OverlayIntent::SetOpacity(f64::NAN)).is_err());
    assert_eq!(
        overlay.apply(OverlayIntent::SetClickable(true)).unwrap(),
        [OverlayEffect::SetClickable(true)]
    );
    assert!(overlay.is_clickable());
    assert_eq!(
        overlay.apply(OverlayIntent::Show).unwrap(),
        [OverlayEffect::Show]
    );
    assert!(overlay.is_visible());
    assert!(
        overlay
            .receive_message("ready".into(), serde_json::json!({"ok": true}))
            .unwrap()
            .is_none()
    );
    assert_eq!(
        overlay
            .apply(OverlayIntent::OnMessage("ready".into()))
            .unwrap(),
        [OverlayEffect::ListenMessage("ready".into())]
    );
    assert!(
        overlay
            .apply(OverlayIntent::OnMessage("ready".into()))
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        overlay
            .receive_message("ready".into(), serde_json::json!({"ok": true}))
            .unwrap(),
        Some(OverlayEffect::DeliverMessage {
            name: "ready".into(),
            data: serde_json::json!({"ok": true}),
        })
    );
    assert_eq!(
        overlay
            .apply(OverlayIntent::PostMessage {
                name: "seek-to".into(),
                data: serde_json::json!({"seconds": 12.5}),
            })
            .unwrap(),
        [OverlayEffect::PostMessage {
            name: "seek-to".into(),
            data: serde_json::json!({"seconds": 12.5}),
        }]
    );
    assert!(
        overlay
            .apply(OverlayIntent::OnMessage(String::new()))
            .is_err()
    );
}
