use super::*;
use riina_test_support::TempDir;
use std::time::{Duration, Instant};

const WRITER_COUNT: u32 = 4;
const WRITES_PER_WORKER: u32 = 12;
const PROCESS_PHASE_TIMEOUT: Duration = Duration::from_secs(30);

#[test]
fn independent_writers_preserve_settings_and_can_return_to_initial_values() {
    let profile = TempDir::new("interleave").unwrap();
    let path = profile.path().join("preferences.json");
    let initial = Preferences::default();
    let settings = Writer::new(path.clone(), initial.clone());
    let layout = Writer::new(path.clone(), initial.clone());
    let session = Writer::new(path.clone(), initial.clone());
    let mut changed = initial.clone();
    changed.video_threads = 7;
    changed.load_icc_profile = !initial.load_icc_profile;
    settings.save(&changed).unwrap();
    let mut resized = initial.clone();
    resized.leading_sidebar_width += 30;
    layout.save(&resized).unwrap();
    session.save(&initial).unwrap();
    let saved = Preferences::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved.video_threads, 7);
    assert_eq!(saved.load_icc_profile, changed.load_icc_profile);
    assert_eq!(saved.leading_sidebar_width, resized.leading_sidebar_width);
    settings.save(&initial).unwrap();
    let saved = Preferences::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved.video_threads, initial.video_threads);
    assert_eq!(saved.leading_sidebar_width, resized.leading_sidebar_width);
}
#[test]
fn concurrent_players_do_not_lose_read_modify_write_updates() {
    let profile = TempDir::new("concurrent").unwrap();
    let path = profile.path().join("preferences.json");
    let gate = path.with_extension("start");
    let (_, module) = module_path!().split_once("::").unwrap();
    let worker_test = format!("{module}::preference_process_worker");
    let mut workers = Vec::new();
    let ready_until = Instant::now() + PROCESS_PHASE_TIMEOUT;
    for index in 0..WRITER_COUNT {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &worker_test, "--ignored", "--nocapture"])
            .env("RIINA_TEST_PREFERENCES", &path)
            .env("RIINA_TEST_WRITER", index.to_string())
            .spawn()
            .unwrap();
        workers.push(ChildGuard(child));
    }
    wait_until(
        ready_until,
        || (0..WRITER_COUNT).all(|index| path.with_extension(index.to_string()).exists()),
        "writers ready",
    );
    std::fs::write(gate, []).unwrap();
    // Loading the test executable can compete with other suites on a busy runner.
    // Give the transactions their own deadline once every writer can start.
    let write_until = Instant::now() + PROCESS_PHASE_TIMEOUT;
    for (index, worker) in workers.iter_mut().enumerate() {
        let mut status = None;
        wait_until(
            write_until,
            || {
                status = worker.0.try_wait().unwrap();
                status.is_some()
            },
            &format!("writer {index} exit"),
        );
        assert!(status.unwrap().success(), "writer {index} failed");
    }
    let saved = Preferences::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    // Every process performs a read/modify/write. A process-local mutex cannot
    // satisfy this total, even if each individual replacement is atomic.
    assert_eq!(
        saved.video_threads,
        WRITER_COUNT * WRITES_PER_WORKER,
        "lost a cross-process update"
    );
}

struct ChildGuard(std::process::Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

fn wait_until(until: Instant, mut done: impl FnMut() -> bool, label: &str) {
    while !done() {
        assert!(Instant::now() < until, "Timed out waiting for {label}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "helper launched in isolated child processes by concurrent_players_do_not_lose_read_modify_write_updates"]
fn preference_process_worker() {
    let path =
        PathBuf::from(std::env::var_os("RIINA_TEST_PREFERENCES").expect("child fixture path"));
    let index = std::env::var("RIINA_TEST_WRITER").unwrap();
    std::fs::write(path.with_extension(index), []).unwrap();
    wait_until(
        Instant::now() + PROCESS_PHASE_TIMEOUT,
        || path.with_extension("start").exists(),
        "start gate",
    );
    for _ in 0..WRITES_PER_WORKER {
        update(&path, &Preferences::default(), |latest| {
            // Widen the contested read/commit interval deterministically; the
            // start gate ensures all four independent processes participate.
            let previous = latest.video_threads;
            std::thread::sleep(Duration::from_millis(2));
            latest.video_threads = previous + 1;
            Ok(())
        })
        .unwrap();
    }
}

#[test]
fn stale_writer_sequences_match_explicit_field_ownership_model() {
    for seed in [1_u64, 17, 0x5eed] {
        let profile = TempDir::new(&format!("model-{seed}")).unwrap();
        let path = profile.path().join("preferences.json");
        let initial = Preferences::default();
        let writers: Vec<_> = (0..4)
            .map(|_| Writer::new(path.clone(), initial.clone()))
            .collect();
        let mut snapshots = vec![initial.clone(); 4];
        let mut expected = initial.clone();
        let mut random = seed;
        for step in 0..96 {
            random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
            let index = ((random >> 32) % 4) as usize;
            let previous = snapshots[index].clone();
            let next = &mut snapshots[index];
            match (random >> 40) % 8 {
                0 => next.video_threads = (step % 8) + 1,
                1 => next.video_threads = initial.video_threads,
                2 => next.audio.audio_threads = (step % 4 + 1) as u8,
                3 => next.network.user_agent = format!("writer-{index}-step-{step}"),
                4 => next.load_icc_profile = !next.load_icc_profile,
                5 => next.network.http_proxy = format!("http://127.0.0.1:{}", 8000 + step),
                6 => next
                    .network
                    .user_agent
                    .clone_from(&initial.network.user_agent),
                _ => {} // An unchanged save must not reclaim another writer's fields.
            }
            // This oracle names individual fields; it does not reuse the JSON
            // merge algorithm whose nested-object behavior it is checking.
            if previous.video_threads != next.video_threads {
                expected.video_threads = next.video_threads;
            }
            if previous.audio.audio_threads != next.audio.audio_threads {
                expected.audio.audio_threads = next.audio.audio_threads;
            }
            if previous.network.user_agent != next.network.user_agent {
                expected
                    .network
                    .user_agent
                    .clone_from(&next.network.user_agent);
            }
            if previous.network.http_proxy != next.network.http_proxy {
                expected
                    .network
                    .http_proxy
                    .clone_from(&next.network.http_proxy);
            }
            if previous.load_icc_profile != next.load_icc_profile {
                expected.load_icc_profile = next.load_icc_profile;
            }
            writers[index]
                .save(next)
                .unwrap_or_else(|e| panic!("seed {seed}, step {step}, writer {index}: {e}"));
            let saved = Preferences::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(
                serde_json::to_value(saved).unwrap(),
                serde_json::to_value(&expected).unwrap(),
                "seed {seed}, step {step}, writer {index}"
            );
        }
    }
}

#[test]
fn rejected_changes_preserve_bytes_release_lock_and_do_not_advance_writer() {
    let profile = TempDir::new("rollback").unwrap();
    let path = profile.path().join("preferences.json");
    let initial = Preferences::default();
    let writer = Writer::new(path.clone(), initial.clone());
    writer.save(&initial).unwrap();
    let original = std::fs::read(&path).unwrap();
    assert!(
        update(&path, &initial, |latest| {
            latest.volume = 19.0;
            Err("cancelled edit".into())
        })
        .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), original);
    let mut invalid = initial.clone();
    invalid.video_threads = u32::MAX;
    invalid.volume = 19.0;
    assert!(writer.save(&invalid).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    update(&path, &initial, |latest| {
        latest.volume = 37.0;
        Ok(())
    })
    .unwrap();
    writer.save(&initial).unwrap();
    let saved = Preferences::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved.video_threads, initial.video_threads);
    assert_eq!(
        saved.volume, 37.0,
        "failed save must not change the writer's observed snapshot"
    );
}

#[test]
fn explicit_edit_repairs_a_backed_up_profile_and_preserves_recovered_settings() {
    for original in [
        br#"{"schema_version":19,"volume":29,"video_threads":"bad"}"#.as_slice(),
        b"\xff\xfe",
    ] {
        let profile = TempDir::new("backed-up-repair").unwrap();
        let path = profile.path().join("preferences.json");
        std::fs::write(&path, original).unwrap();
        let loaded = crate::preference_load::load(&path).unwrap();
        let backup = loaded.recovery.unwrap().quarantined_as.unwrap();
        let initial = loaded.preferences;
        let writer = Writer::new(path.clone(), initial.clone());
        writer.save(&initial).unwrap();
        let mut next = initial.clone();
        next.video_threads = 7;
        writer.save_session(&next).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), original);

        writer.save(&next).unwrap();
        let saved = Preferences::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved.schema_version, 1);
        assert_eq!(saved.volume, initial.volume);
        assert_eq!(saved.video_threads, 7);
        assert_eq!(std::fs::read(backup).unwrap(), original);
    }
}

#[test]
fn an_older_backup_does_not_authorize_replacing_newly_damaged_bytes() {
    let profile = TempDir::new("changed-damage").unwrap();
    let path = profile.path().join("preferences.json");
    std::fs::write(&path, b"old damage").unwrap();
    let initial = crate::preference_load::load(&path).unwrap().preferences;
    let writer = Writer::new(path.clone(), initial.clone());
    std::fs::write(&path, b"new damage").unwrap();
    let next = Preferences {
        video_threads: 7,
        ..initial
    };
    assert!(writer.save(&next).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"new damage");
}

#[test]
fn explicit_field_update_repairs_a_backed_up_profile_but_automatic_updates_wait() {
    let profile = TempDir::new("field-repair").unwrap();
    let path = profile.path().join("preferences.json");
    let original = br#"{"schema_version":19,"volume":29}"#;
    std::fs::write(&path, original).unwrap();
    let loaded = crate::preference_load::load(&path).unwrap();
    let backup = loaded.recovery.unwrap().quarantined_as.unwrap();
    update_automatically(&path, &loaded.preferences, |_| panic!("automatic write")).unwrap();
    update(&path, &loaded.preferences, |_| Ok(())).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), original);
    update(&path, &loaded.preferences, |prefs| {
        prefs.video_threads = 3;
        Ok(())
    })
    .unwrap();
    let saved = Preferences::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved.volume, 29.0);
    assert_eq!(saved.video_threads, 3);
    assert_eq!(std::fs::read(backup).unwrap(), original);
}

#[test]
fn optional_setting_removal_and_history_clear_preserve_newer_network_settings() {
    let profile = TempDir::new("optional-history").unwrap();
    let path = profile.path().join("preferences.json");
    let mut initial = Preferences::default();
    initial.online_subtitles.plugin_provider = Some("plugin:example.provider:captions".into());
    let subtitles = Writer::new(path.clone(), initial.clone());
    let session = Writer::new(path.clone(), initial.clone());
    let mut provider = initial.clone();
    provider.online_subtitles.plugin_provider = None;
    subtitles.save(&provider).unwrap();
    let mut history = initial.clone();
    history.recent_media.push(riina_core::RecentMedia {
        path: "C:/media/example.mp4".into(),
        title: "Example".into(),
        position: 12.0,
    });
    session.save(&history).unwrap();
    update(&path, &initial, |latest| {
        latest.network.user_agent = "newer setting".into();
        Ok(())
    })
    .unwrap();
    session.save(&initial).unwrap();
    let saved = Preferences::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(saved.recent_media.is_empty());
    assert_eq!(
        saved.online_subtitles.plugin_provider, None,
        "stale history writer must not recreate a removed optional field"
    );
    assert_eq!(saved.network.user_agent, "newer setting");
    subtitles.save(&initial).unwrap();
    let saved = Preferences::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        saved.online_subtitles.plugin_provider,
        initial.online_subtitles.plugin_provider
    );
    assert!(saved.recent_media.is_empty());
    assert_eq!(saved.network.user_agent, "newer setting");
}

#[cfg(target_os = "windows")]
#[test]
fn failed_atomic_commit_can_retry_the_identical_candidate() {
    let profile = TempDir::new("commit-retry").unwrap();
    let path = profile.path().join("preferences.json");
    let initial = Preferences::default();
    let writer = Writer::new(path.clone(), initial.clone());
    writer.save(&initial).unwrap();
    let before = std::fs::read(&path).unwrap();
    let permissions = std::fs::metadata(&path).unwrap().permissions();
    let mut read_only = permissions.clone();
    read_only.set_readonly(true);
    std::fs::set_permissions(&path, read_only).unwrap();
    let mut next = initial;
    next.video_threads = 7;
    next.volume = 19.0;
    let result = writer.save(&next);
    std::fs::set_permissions(&path, permissions).unwrap();
    assert!(result.is_err(), "fixture must fail at atomic replacement");
    assert_eq!(std::fs::read(&path).unwrap(), before);
    writer.save(&next).unwrap();
    let saved = Preferences::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved.video_threads, 7);
    assert_eq!(saved.volume, 19.0);
    assert_eq!(
        std::fs::read_dir(path.parent().unwrap()).unwrap().count(),
        2,
        "only preferences and the stable lock file should remain"
    );
}

#[test]
fn json_merge_handles_removal_arrays_and_type_changes_without_losing_siblings() {
    use serde_json::json;
    let cases = [
        (
            json!({"a":{"keep":9,"edit":1,"new":8}}),
            json!({"a":{"keep":0,"edit":1}}),
            json!({"a":{"keep":0,"edit":2}}),
            json!({"a":{"keep":9,"edit":2,"new":8}}),
        ),
        (
            json!({"optional":1,"other":2}),
            json!({"optional":1}),
            json!({}),
            json!({"other":2}),
        ),
        (
            json!({"list":[9],"other":2}),
            json!({"list":[1]}),
            json!({"list":[2,3]}),
            json!({"list":[2,3],"other":2}),
        ),
        (
            json!({"a":null,"other":2}),
            json!({"a":1}),
            json!({"a":{"b":3}}),
            json!({"a":{"b":3},"other":2}),
        ),
        (
            json!({"a":9}),
            json!({}),
            json!({"a":null}),
            json!({"a":null}),
        ),
        (
            json!({"other":2}),
            json!({"a":1,"edit":1}),
            json!({"a":1,"edit":2}),
            json!({"other":2,"edit":2}),
        ),
    ];
    for (index, (mut latest, previous, next, expected)) in cases.into_iter().enumerate() {
        merge_changes(&mut latest, &previous, &next);
        assert_eq!(latest, expected, "merge case {index}");
    }
}
#[test]
fn invalid_existing_file_is_preserved_and_failed_write_can_be_retried() {
    let profile = TempDir::new("failure").unwrap();
    let path = profile.path().join("preferences.json");
    std::fs::write(&path, "not json").unwrap();
    let initial = Preferences::default();
    let writer = Writer::new(path.clone(), initial.clone());
    let mut next = initial;
    next.video_threads = 3;
    assert!(writer.save(&next).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");
    std::fs::remove_file(&path).unwrap();
    writer.save(&next).unwrap();
    assert_eq!(
        Preferences::parse(&std::fs::read_to_string(&path).unwrap())
            .unwrap()
            .video_threads,
        3
    );
}

#[test]
fn store_errors_keep_their_text() {
    let profile = TempDir::new("store-errors").unwrap();
    let path = profile.path().join("preferences.json");
    let initial = Preferences::default();
    let change = update(&path, &initial, |_| Err("cancelled edit".into()));
    assert_eq!(change.unwrap_err().to_string(), "cancelled edit");

    let mut invalid = initial.clone();
    invalid.video_threads = u32::MAX;
    let expected = Preferences::parse(&serde_json::to_string_pretty(&invalid).unwrap())
        .unwrap_err()
        .to_string();
    let rejected = Writer::new(path.clone(), initial.clone()).save(&invalid);
    assert_eq!(rejected.unwrap_err().to_string(), expected);

    let bytes = vec![0xff, 0xfe];
    std::fs::write(&path, &bytes).unwrap();
    let expected = std::str::from_utf8(&bytes).unwrap_err().to_string();
    let unreadable = update(&path, &initial, |_| Ok(()));
    assert_eq!(unreadable.unwrap_err().to_string(), expected);

    std::fs::write(&path, "{").unwrap();
    let expected = Preferences::parse("{").unwrap_err().to_string();
    let damaged = update(&path, &initial, |_| Ok(()));
    assert_eq!(damaged.unwrap_err().to_string(), expected);
}
