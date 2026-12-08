//! Safe staging for local IINA-compatible plugin archives.

mod catalog;
mod error;
pub(crate) use catalog::{InstalledPlugin, discover};
pub(crate) use error::PluginPackageError;

use riina_core::plugin::Manifest;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use zip::ZipArchive;

const MAX_ENTRIES: usize = 10_000;
const MAX_UNPACKED_BYTES: u64 = 512 * 1024 * 1024;
const STALE_STAGE_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const STAGE_PREFIX: &str = ".plugin-stage-";
const BACKUP_PREFIX: &str = ".plugin-backup-";
const REMOVAL_PREFIX: &str = ".plugin-removed-";
static NEXT_STAGE: AtomicU64 = AtomicU64::new(0);

#[cfg(any(target_os = "macos", test))]
pub(crate) fn first_archive(paths: &[String]) -> Option<&str> {
    paths.iter().map(String::as_str).find(|path| {
        Path::new(path)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("iinaplgz"))
    })
}

pub(crate) struct StagedPackage {
    stage_directory: PathBuf,
    package_directory: PathBuf,
    _lease: StageLease,
    pub manifest: Manifest,
}

struct StageLease {
    path: PathBuf,
    file: Option<File>,
}

impl StageLease {
    fn acquire(stage: &Path) -> io::Result<Self> {
        let path = stage.with_extension("lease");
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let lease = Self {
            path,
            file: Some(file),
        };
        if let Some(file) = &lease.file {
            file.lock()?;
        }
        Ok(lease)
    }
}

impl Drop for StageLease {
    fn drop(&mut self) {
        drop(self.file.take());
        remove_stage_lease(&self.path);
    }
}

impl StagedPackage {
    /// Hold the package lock through placement, profile changes and rollback.
    pub(crate) fn reserve(
        self,
        plugins_directory: &Path,
        expected: Option<&InstalledPlugin>,
    ) -> Result<PackagePlan, PluginPackageError> {
        fs::create_dir_all(plugins_directory).map_err(PluginPackageError::io)?;
        let lock = lock_packages(plugins_directory)?;
        let destination =
            plugins_directory.join(format!("{}.iinaplugin", self.manifest.identifier));
        verify_destination(&destination, expected, &self.manifest.identifier)?;
        Ok(PackagePlan {
            staged: self,
            destination,
            previous: expected.cloned(),
            lock,
        })
    }
}

pub(crate) struct PackagePlan {
    staged: StagedPackage,
    destination: PathBuf,
    previous: Option<InstalledPlugin>,
    lock: File,
}

impl PackagePlan {
    pub(crate) fn manifest(&self) -> &Manifest {
        &self.staged.manifest
    }

    pub(crate) fn place(self) -> Result<PackageReplacement, PluginPackageError> {
        let destination = self.destination;
        verify_destination(
            &destination,
            self.previous.as_ref(),
            &self.staged.manifest.identifier,
        )?;
        let backup = if self.previous.is_some() {
            let root = destination.parent().ok_or(PluginPackageError::Rejected(
                "The plugin installation directory is unavailable",
            ))?;
            let backup = root.join(unique_directory_name(BACKUP_PREFIX));
            fs::rename(&destination, &backup)
                .map_err(PluginPackageError::failed("preserve the installed plugin"))?;
            Some(backup)
        } else {
            None
        };
        if let Err(error) = fs::rename(&self.staged.package_directory, &destination) {
            if let Some(backup) = &backup
                && let Err(restore_error) = fs::rename(backup, &destination)
            {
                return Err(PluginPackageError::RestoreAfterInstall {
                    install: error.to_string(),
                    backup: backup.clone(),
                    restore: restore_error.to_string(),
                });
            }
            return Err(PluginPackageError::Failed {
                operation: "install the plugin package",
                detail: error.to_string(),
            });
        }
        Ok(PackageReplacement {
            destination,
            backup,
            pending: true,
            _lock: self.lock,
        })
    }
}

fn verify_destination(
    destination: &Path,
    previous: Option<&InstalledPlugin>,
    identifier: &str,
) -> Result<(), PluginPackageError> {
    let Some(previous) = previous else {
        return match fs::symlink_metadata(destination) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(PluginPackageError::io(error)),
            Ok(_) => Err(PluginPackageError::AlreadyInstalled(identifier.to_string())),
        };
    };
    if !previous.can_update() || previous.directory != destination {
        return Err(PluginPackageError::Rejected(
            "The installed plugin is managed outside the package installer.",
        ));
    }
    let metadata = fs::symlink_metadata(destination)
        .map_err(PluginPackageError::failed("locate the installed plugin"))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(PluginPackageError::Rejected(
            "The installed plugin path is not a regular directory",
        ));
    }
    let current =
        Manifest::load_from_directory(destination).map_err(PluginPackageError::manifest)?;
    if current.identifier != previous.declared_identifier
        || current.version != previous.manifest.version
    {
        return Err(PluginPackageError::Rejected(
            "The installed plugin changed during review. Open the package again.",
        ));
    }
    Ok(())
}

pub(crate) struct PackageReplacement {
    destination: PathBuf,
    backup: Option<PathBuf>,
    pending: bool,
    _lock: File,
}

pub(crate) struct PackageRemoval {
    source: PathBuf,
    parked: PathBuf,
    _lock: File,
}

impl PackageRemoval {
    pub(crate) fn stage(root: &Path, plugin: &InstalledPlugin) -> Result<Self, PluginPackageError> {
        let root = root.canonicalize().map_err(PluginPackageError::io)?;
        let lock = lock_packages(&root)?;
        let source = plugin
            .directory
            .canonicalize()
            .map_err(PluginPackageError::io)?;
        let expected = root.join(plugin.directory.file_name().unwrap_or_default());
        if plugin.is_development()
            || source != expected
            || source.parent() != Some(root.as_path())
            || source.extension().and_then(|entry| entry.to_str()) != Some("iinaplugin")
            || !source.is_dir()
        {
            return Err(PluginPackageError::Rejected(
                "Uninstall is available for installed plugin packages.",
            ));
        }
        let current =
            Manifest::load_from_directory(&source).map_err(PluginPackageError::manifest)?;
        if current.identifier != plugin.declared_identifier
            || current.version != plugin.manifest.version
        {
            return Err(PluginPackageError::Rejected(
                "The package changed. Refresh Plugins and select it again.",
            ));
        }
        let parked = root.join(unique_directory_name(REMOVAL_PREFIX));
        fs::rename(&source, &parked).map_err(PluginPackageError::failed(
            "move the plugin out of the installed list",
        ))?;
        Ok(Self {
            source,
            parked,
            _lock: lock,
        })
    }

    pub(crate) fn restore(self) -> Result<(), PluginPackageError> {
        if !matches!(fs::symlink_metadata(&self.source), Err(error) if error.kind() == io::ErrorKind::NotFound)
        {
            return Err(PluginPackageError::Occupied(self.parked.clone()));
        }
        fs::rename(&self.parked, &self.source).map_err(PluginPackageError::failed_at(
            "restore the plugin from",
            &self.parked,
        ))
    }

    pub(crate) fn finish(self) -> Result<(), PluginPackageError> {
        if self.parked.canonicalize().as_ref().ok() != Some(&self.parked) {
            return Err(PluginPackageError::RemovalFolderChanged(
                self.parked.clone(),
            ));
        }
        fs::remove_dir_all(&self.parked).map_err(PluginPackageError::failed_at(
            "clean up the removed package at",
            &self.parked,
        ))
    }
}

fn lock_packages(root: &Path) -> Result<File, PluginPackageError> {
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(".plugin-packages.lock"))
        .map_err(PluginPackageError::failed("open the plugin package lock"))?;
    lock.try_lock()
        .map_err(|error| PluginPackageError::Busy(error.to_string()))?;
    Ok(lock)
}

impl PackageReplacement {
    pub(crate) fn directory(&self) -> &Path {
        &self.destination
    }

    pub fn commit(mut self) -> Result<(), PluginPackageError> {
        self.pending = false;
        let Some(backup) = self.backup.take() else {
            return Ok(());
        };
        fs::remove_dir_all(&backup).map_err(PluginPackageError::failed(
            "remove the previous plugin version",
        ))?;
        Ok(())
    }

    pub fn rollback(&mut self) -> Result<(), PluginPackageError> {
        self.restore()
    }

    fn restore(&mut self) -> Result<(), PluginPackageError> {
        if let Err(error) = fs::remove_dir_all(&self.destination)
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(PluginPackageError::failed(
                "remove the incomplete plugin package",
            )(error));
        }
        if let Some(backup) = &self.backup {
            fs::rename(backup, &self.destination).map_err(PluginPackageError::failed_at(
                "restore the previous plugin from",
                backup,
            ))?;
        }
        self.pending = false;
        Ok(())
    }
}

impl Drop for PackageReplacement {
    fn drop(&mut self) {
        if self.pending
            && let Err(error) = self.restore()
        {
            crate::diagnostics::warn!("{error}");
        }
    }
}

impl Drop for StagedPackage {
    fn drop(&mut self) {
        // A successful install can already have moved the staging directory.
        if let Err(error) = fs::remove_dir_all(&self.stage_directory)
            && error.kind() != io::ErrorKind::NotFound
        {
            crate::diagnostics::warn!("Could not remove the staged plugin directory: {error}");
        }
    }
}

pub(crate) fn stage_archive(
    path: &Path,
    plugins_directory: &Path,
) -> Result<StagedPackage, PluginPackageError> {
    let metadata = fs::metadata(path).map_err(PluginPackageError::failed("read package"))?;
    if !metadata.is_file() {
        return Err(PluginPackageError::Rejected(
            "The plugin package must be a file",
        ));
    }
    let archive = File::open(path).map_err(PluginPackageError::failed("read package"))?;
    stage(archive, plugins_directory)
}

pub(crate) fn stage_archive_bytes(
    bytes: Vec<u8>,
    plugins_directory: &Path,
) -> Result<StagedPackage, PluginPackageError> {
    stage(io::Cursor::new(bytes), plugins_directory)
}

fn stage(
    source: impl Read + Seek,
    plugins_directory: &Path,
) -> Result<StagedPackage, PluginPackageError> {
    let locale = crate::platform::language::current_locale_identifier();
    fs::create_dir_all(plugins_directory).map_err(PluginPackageError::io)?;
    let stage_directory = plugins_directory.join(unique_directory_name(STAGE_PREFIX));
    fs::create_dir(&stage_directory).map_err(PluginPackageError::io)?;
    let lease = match StageLease::acquire(&stage_directory) {
        Ok(lease) => lease,
        Err(error) => {
            if let Err(cleanup_error) = fs::remove_dir(&stage_directory) {
                crate::diagnostics::warn!(
                    "Could not discard an unclaimed plugin stage: {cleanup_error}"
                );
            }
            return Err(PluginPackageError::io(error));
        }
    };
    let result = extract_validate(source, &stage_directory).and_then(|package_directory| {
        Manifest::load_from_directory_with_locale(&package_directory, locale.as_deref())
            .map(|manifest| (package_directory, manifest))
            .map_err(PluginPackageError::manifest)
    });
    match result {
        Ok((package_directory, manifest)) => Ok(StagedPackage {
            stage_directory,
            package_directory,
            _lease: lease,
            manifest,
        }),
        Err(error) => {
            if let Err(cleanup_error) = fs::remove_dir_all(&stage_directory)
                && cleanup_error.kind() != io::ErrorKind::NotFound
            {
                crate::diagnostics::warn!(
                    "Could not discard a rejected plugin stage: {cleanup_error}"
                );
            }
            Err(error)
        }
    }
}

pub(crate) fn sweep_staging(plugins_directory: &Path) {
    if let Err(error) = sweep(
        plugins_directory,
        SystemTime::now(),
        |directory, identifier| {
            crate::diagnostics::warn!(
                "Plugin backup {directory} has no installed package for {identifier}"
            );
        },
    ) && error.kind() != io::ErrorKind::NotFound
    {
        crate::diagnostics::warn!("Could not inspect plugin staging directories: {error}");
    }
}

fn sweep(
    plugins_directory: &Path,
    now: SystemTime,
    mut report_backup: impl FnMut(&str, &str),
) -> io::Result<()> {
    let root = plugins_directory.canonicalize()?;
    for item in fs::read_dir(&root)? {
        let item = item?;
        let name = item.file_name();
        let Some(name) = name.to_str() else { continue };
        if !item.file_type()?.is_dir() {
            continue;
        }
        let path = item.path();
        if generated_directory_name(name, STAGE_PREFIX) {
            let old = item
                .metadata()?
                .modified()
                .ok()
                .and_then(|modified| now.duration_since(modified).ok())
                .is_some_and(|age| age > STALE_STAGE_AGE);
            if old {
                sweep_stage(&root, &path)?;
            }
        } else if generated_directory_name(name, BACKUP_PREFIX)
            && let Ok(manifest) = Manifest::load_from_directory(&path)
            && !root
                .join(format!("{}.iinaplugin", manifest.identifier))
                .exists()
        {
            report_backup(name, &manifest.identifier);
        }
    }
    Ok(())
}

fn sweep_stage(root: &Path, path: &Path) -> io::Result<()> {
    if path.canonicalize()?.parent() != Some(root) {
        return Ok(());
    }
    let marker = path.with_extension("lease");
    let lease = match OpenOptions::new().write(true).open(&marker) {
        Ok(file) => {
            // Another running player may still be waiting for confirmation.
            if file.try_lock().is_err() {
                return Ok(());
            }
            Some(file)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    fs::remove_dir_all(path)?;
    if let Some(lease) = lease {
        drop(lease);
        remove_stage_lease(&marker);
    }
    Ok(())
}

fn remove_stage_lease(path: &Path) {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        crate::diagnostics::warn!("Could not remove a plugin stage lease: {error}");
    }
}

fn generated_directory_name(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix).is_some_and(|suffix| {
        let mut parts = suffix.split('-');
        parts
            .by_ref()
            .take(3)
            .filter(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
            .count()
            == 3
            && parts.next().is_none()
    })
}

fn extract_validate<R: Read + Seek>(
    source: R,
    stage: &Path,
) -> Result<PathBuf, PluginPackageError> {
    let mut archive = ZipArchive::new(source)
        .map_err(|error| PluginPackageError::InvalidArchive(error.to_string()))?;
    if archive.is_empty() || archive.len() > MAX_ENTRIES {
        return Err(PluginPackageError::Rejected(
            "Plugin archive has an invalid number of entries",
        ));
    }
    let mut declared_total = 0_u64;
    let mut written_total = 0_u64;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(PluginPackageError::failed("read plugin archive entry"))?;
        let name = entry
            .name()
            .map_err(PluginPackageError::failed("read plugin archive entry name"))?
            .into_owned();
        let enclosed = entry
            .enclosed_name()
            .ok_or_else(|| PluginPackageError::UnsafePath(name.to_string()))?;
        if enclosed
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err(PluginPackageError::UnsafePath(name.to_string()));
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(PluginPackageError::Symlink(name.to_string()));
        }
        let declared = entry.size();
        declared_total = declared_total
            .checked_add(declared)
            .filter(|size| *size <= MAX_UNPACKED_BYTES)
            .ok_or(PluginPackageError::Rejected(
                "Plugin archive expands beyond the 512 MiB limit",
            ))?;
        let destination = stage.join(enclosed);
        if entry.is_dir() {
            fs::create_dir_all(&destination).map_err(PluginPackageError::io)?;
            continue;
        }
        let parent = destination.parent().ok_or(PluginPackageError::Rejected(
            "Plugin archive entry has no parent directory",
        ))?;
        fs::create_dir_all(parent).map_err(PluginPackageError::io)?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destination)
            .map_err(|error| PluginPackageError::Unwritable(error.to_string()))?;
        let remaining = MAX_UNPACKED_BYTES - written_total;
        let written = copy_with_budget(&mut entry, &mut output, remaining)?;
        output.flush().map_err(PluginPackageError::io)?;
        if written != declared {
            return Err(PluginPackageError::Truncated(name.to_string()));
        }
        written_total += written;
    }
    find_manifest_root(stage)
}

fn copy_with_budget(
    input: &mut impl Read,
    output: &mut impl Write,
    remaining: u64,
) -> Result<u64, PluginPackageError> {
    let written =
        io::copy(&mut input.take(remaining + 1), output).map_err(PluginPackageError::io)?;
    if written > remaining {
        return Err(PluginPackageError::Rejected(
            "Plugin archive expands beyond the 512 MiB limit",
        ));
    }
    Ok(written)
}

fn find_manifest_root(stage: &Path) -> Result<PathBuf, PluginPackageError> {
    if stage.join("Info.json").is_file() {
        return Ok(stage.to_owned());
    }
    let mut candidates = fs::read_dir(stage)
        .map_err(PluginPackageError::io)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && path.join("Info.json").is_file());
    let root = candidates.next().ok_or(PluginPackageError::Rejected(
        "Plugin archive does not contain Info.json",
    ))?;
    if candidates.next().is_some() {
        return Err(PluginPackageError::Rejected(
            "Plugin archive contains multiple package manifests",
        ));
    }
    Ok(root)
}

fn unique_directory_name(prefix: &str) -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!(
        "{prefix}{}-{stamp}-{}",
        std::process::id(),
        NEXT_STAGE.fetch_add(1, Ordering::Relaxed)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_test_support::TempDir;
    use std::io::Cursor;
    use zip::{ZipWriter, write::SimpleFileOptions};

    #[test]
    fn desktop_document_groups_select_the_first_package() {
        let paths = [
            "/tmp/example.iinaplgz/episode.mkv",
            "/tmp/example.iinaplgz.avi",
            "/tmp/First Review.IINAPLGZ",
            "/tmp/Second.iinaplgz",
        ]
        .map(str::to_owned);
        assert_eq!(first_archive(&paths), Some("/tmp/First Review.IINAPLGZ"));
        assert_eq!(first_archive(&paths[..2]), None);
    }

    #[test]
    fn the_copy_budget_stops_reading_after_the_first_excess_byte() {
        let payload = [1, 2, 3, 4, 5, 6];
        let mut source = Cursor::new(payload);
        let mut output = Vec::new();
        assert!(copy_with_budget(&mut source, &mut output, 3).is_err());
        assert_eq!(source.position(), 4);
        assert_eq!(output, [1, 2, 3, 4]);

        let mut source = Cursor::new(payload);
        let mut output = Vec::new();
        assert_eq!(copy_with_budget(&mut source, &mut output, 6).unwrap(), 6);
        assert_eq!(output, payload);
    }

    #[test]
    fn the_sweep_preserves_recent_and_leased_staging_directories() {
        let directory = TempDir::new("plugin-package").unwrap();
        let root = directory.path();
        let live = root.join(unique_directory_name(STAGE_PREFIX));
        let abandoned = root.join(unique_directory_name(STAGE_PREFIX));
        let other = root.join(".plugin-stage-personal");
        for directory in [&live, &abandoned, &other] {
            fs::create_dir(directory).unwrap();
        }
        let marker = abandoned.with_extension("lease");
        fs::write(&marker, []).unwrap();
        let lease = StageLease::acquire(&live).unwrap();

        let now = SystemTime::now();
        sweep(root, now, |_, _| unreachable!()).unwrap();
        assert!(abandoned.exists());

        sweep(
            root,
            now + STALE_STAGE_AGE + Duration::from_secs(60),
            |_, _| unreachable!(),
        )
        .unwrap();
        assert!(live.exists());
        assert!(other.exists());
        assert!(!abandoned.exists());
        assert!(!marker.exists());
        drop(lease);
    }

    #[test]
    fn the_sweep_reports_an_orphaned_backup_and_leaves_it_available() {
        let directory = TempDir::new("plugin-package").unwrap();
        let root = directory.path();
        let backup = root.join(unique_directory_name(BACKUP_PREFIX));
        fs::create_dir(&backup).unwrap();
        fs::write(backup.join("Info.json"), INFO).unwrap();
        fs::write(backup.join("main.js"), "let test = true;").unwrap();
        let mut reported = Vec::new();
        sweep(root, SystemTime::now(), |name, identifier| {
            reported.push((name.to_owned(), identifier.to_owned()));
        })
        .unwrap();
        assert_eq!(
            reported,
            [(
                backup.file_name().unwrap().to_str().unwrap().into(),
                "org.test.plugin".into()
            )]
        );
        assert!(backup.is_dir());
        fs::create_dir(root.join("org.test.plugin.iinaplugin")).unwrap();
        sweep(root, SystemTime::now(), |_, _| unreachable!()).unwrap();
        assert!(backup.is_dir());
    }

    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, contents) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(contents).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    const INFO: &[u8] = br#"{"name":"Test","identifier":"org.test.plugin","version":"1","author":{"name":"Tester"},"entry":"main.js","permissions":["video-overlay"]}"#;

    #[test]
    fn archive_is_staged_then_installed_only_after_validation() {
        let directory = TempDir::new("plugin-package").unwrap();
        let base = directory.path();
        let plugins = base.join("plugins");
        fs::create_dir_all(&plugins).unwrap();
        let archive_path = base.join("plugin.iinaplgz");
        fs::write(
            &archive_path,
            archive(&[
                ("Sample/Info.json", INFO),
                ("Sample/main.js", b"console.log('ready')"),
            ]),
        )
        .unwrap();
        let staged = stage_archive(&archive_path, &plugins).unwrap();
        assert_eq!(staged.manifest.identifier, "org.test.plugin");
        assert!(staged.package_directory.join("main.js").is_file());
        let placed = staged.reserve(&plugins, None).unwrap().place().unwrap();
        assert!(placed.directory().join("Info.json").is_file());
        placed.commit().unwrap();
        assert_eq!(discover(&plugins, None).plugins.len(), 1);
    }

    #[test]
    fn package_reservation_excludes_another_writer_until_rollback_finishes() {
        let directory = TempDir::new("reserved-plugin-package").unwrap();
        let plugins = directory.path().join("plugins");
        let package = archive(&[("Info.json", INFO), ("main.js", b"void 0;")]);
        let stage = || stage_archive_bytes(package.clone(), &plugins).unwrap();

        let plan = stage().reserve(&plugins, None).unwrap();
        let rejected = stage().reserve(&plugins, None);
        assert!(
            rejected
                .err()
                .unwrap()
                .to_string()
                .contains("Another plugin package change")
        );

        let mut replacement = plan.place().unwrap();
        replacement.rollback().unwrap();
        assert!(stage().reserve(&plugins, None).is_err());
        drop(replacement);

        let placed = stage().reserve(&plugins, None).unwrap().place().unwrap();
        placed.commit().unwrap();
        assert_eq!(discover(&plugins, None).plugins.len(), 1);
    }

    #[test]
    fn archive_rejects_path_traversal_duplicate_manifests_and_missing_entry() {
        let directory = TempDir::new("plugin-package").unwrap();
        let base = directory.path();
        let plugins = base.join("plugins");
        fs::create_dir_all(&plugins).unwrap();
        for (index, entries) in [
            vec![
                ("../escape", b"bad".as_slice()),
                ("Info.json", INFO),
                ("main.js", b"x"),
            ],
            vec![
                ("a/Info.json", INFO),
                ("a/main.js", b"x"),
                ("b/Info.json", INFO),
            ],
            vec![("Info.json", INFO)],
        ]
        .into_iter()
        .enumerate()
        {
            let path = base.join(format!("bad-{index}.iinaplgz"));
            fs::write(&path, archive(&entries)).unwrap();
            assert!(stage_archive(&path, &plugins).is_err());
        }
        assert_eq!(fs::read_dir(&plugins).unwrap().count(), 0);
    }
}
