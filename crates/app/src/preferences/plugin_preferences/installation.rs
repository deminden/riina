//! Review and install packages selected in Settings or handed over by the desktop.
mod error;
mod store;
mod transaction;

use super::{
    Playback, PluginSettings, current_runtime_supports,
    inventory::{load_enabled, refresh},
    permissions::describe_permissions,
    status,
};
use crate::{PreferencesWindow, plugin_host::GlobalHandle, plugin_packages::StagedPackage};
use error::InstallError;
use rfd::{AsyncFileDialog, AsyncMessageDialog, MessageButtons, MessageDialogResult};
use riina_ui::{PluginReviewText, PluginStatus, PluginStoreState};
use slint::{ComponentHandle, SharedString, Weak, winit_030::WinitWindowAccessor};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};
use transaction::{Installed, Profile, Review};

enum Source {
    ChooseArchive,
    Archive(PathBuf),
    Repository {
        source: String,
        expected_identifier: Option<String>,
    },
}

impl Source {
    fn stage(self, profile: &Profile) -> Result<StagedPackage, InstallError> {
        match self {
            Self::Archive(path) => crate::plugin_packages::stage_archive(&path, profile.plugins())
                .map_err(InstallError::failed("Package rejected")),
            Self::Repository {
                source,
                expected_identifier,
            } => {
                let staged = crate::plugin_github::stage_repository(&source, profile.plugins())
                    .map_err(InstallError::failed("GitHub plugin could not be installed"))?;
                if let Some(expected) = expected_identifier
                    && staged.manifest.identifier != expected
                {
                    return Err(InstallError::Mismatch {
                        found: staged.manifest.identifier.clone(),
                        expected,
                    });
                }
                Ok(staged)
            }
            Self::ChooseArchive => unreachable!("The file dialog resolves the archive first"),
        }
    }
}

struct Installer {
    window: Weak<PreferencesWindow>,
    settings: PluginSettings,
    profile: Profile,
    store: Rc<store::Store>,
    playback: Option<Playback>,
    active: RefCell<Option<Rc<Cell<Phase>>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Reviewing,
    Installing,
    Closed,
}

struct Request {
    installer: Rc<Installer>,
    phase: Rc<Cell<Phase>>,
}

impl Drop for Request {
    fn drop(&mut self) {
        if self.phase.get() != Phase::Closed {
            self.installer.finish_request();
        }
    }
}

pub(super) fn connect(
    window: &PreferencesWindow,
    settings: &PluginSettings,
    host: Option<&GlobalHandle>,
    playback: Option<Playback>,
) {
    let installer = Rc::new(Installer {
        window: window.as_weak(),
        settings: settings.clone(),
        profile: Profile::new(
            settings.plugins.clone(),
            settings.preferences_path.clone(),
            settings.enabled_path.clone(),
            host.cloned(),
        ),
        store: store::Store::new(window, settings),
        playback,
        active: RefCell::default(),
    });
    let picker = installer.clone();
    window.on_plugin_request_local_install(move || picker.start(Source::ChooseArchive));
    let archive = installer.clone();
    window.on_plugin_install_archive(move |path| {
        archive.start(Source::Archive(PathBuf::from(path.as_str())));
    });
    installer.store.connect(window, &installer);
    let github = installer.clone();
    window.on_plugin_github_install_requested(move |source| {
        if crate::plugin_github::standardize_repository(source.as_str()).is_ok() {
            github.start(Source::Repository {
                source: source.to_string(),
                expected_identifier: None,
            });
        }
    });
    window.on_plugin_cancel_import(move || installer.cancel_review());
}

impl Installer {
    fn start(self: &Rc<Self>, source: Source) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if self.active.borrow().is_some() || window.get_plugin_github_installing() {
            report(&window, PluginStatus::Busy, "");
            return;
        }
        let close_store_on_success = matches!(
            &source,
            Source::Repository {
                expected_identifier: None,
                ..
            }
        );
        window.set_plugin_github_installing(true);
        let phase = Rc::new(Cell::new(Phase::Reviewing));
        self.active.replace(Some(phase.clone()));
        let request = Request {
            installer: self.clone(),
            phase,
        };
        if let Err(error) = slint::spawn_local(async move {
            let result = request.run(source).await;
            if let Some(window) = request.settings() {
                match result {
                    Ok(Some(installed)) => {
                        request.installer.finish(&window, installed);
                        if close_store_on_success {
                            window.set_plugin_github_sheet_open(false);
                        }
                    }
                    Ok(None) => report(&window, PluginStatus::InstallCancelled, ""),
                    Err(error) => set_status(&window, error.to_string().into()),
                }
            }
        }) {
            report(&window, PluginStatus::ImportNotStarted, error);
        }
    }

    fn cancel_review(&self) {
        let reviewing = self
            .active
            .borrow()
            .as_ref()
            .is_some_and(|phase| phase.get() == Phase::Reviewing);
        if reviewing {
            self.finish_request();
            if let Some(window) = self.window.upgrade() {
                window.set_plugin_github_sheet_open(false);
                report(&window, PluginStatus::InstallCancelled, "");
            }
        }
    }

    fn finish_request(&self) {
        let phase = self.active.borrow_mut().take();
        if let Some(phase) = phase {
            phase.set(Phase::Closed);
            if let Some(window) = self.window.upgrade() {
                window.set_plugin_github_installing(false);
            }
        }
    }

    fn finish(&self, window: &PreferencesWindow, installed: Installed) {
        let settings = &self.settings;
        *settings.enabled.borrow_mut() = load_enabled(&settings.enabled_path);
        refresh(
            window,
            &settings.plugins,
            &settings.inventory,
            &settings.enabled.borrow(),
            settings.runtime_available,
        );
        let outcome = match (installed.enabled, installed.replaced) {
            (true, false) => PluginStatus::Installed,
            (true, true) => PluginStatus::Reinstalled,
            (false, _) => PluginStatus::InstalledDisabled,
        };
        let status = status::describe(window, outcome, &installed.manifest.name);
        self.store.refresh_installed(window);
        set_status(window, status.clone());
        if let Some(playback) = &self.playback {
            if installed.manifest.identifier == "io.iina.ytdl" {
                playback.ytdl_changed(installed.enabled);
            }
            if let Some(player) = playback.window.upgrade() {
                crate::diagnostics::report(
                    &player,
                    crate::diagnostics::UserMessage::info(status.into()),
                );
            }
        }
    }
}

impl Request {
    fn settings(&self) -> Option<PreferencesWindow> {
        if self.phase.get() == Phase::Closed {
            return None;
        }
        self.installer.window.upgrade()
    }

    fn window(&self) -> Option<PreferencesWindow> {
        self.settings()
            .filter(|window| window.window().is_visible())
    }

    async fn run(&self, source: Source) -> Result<Option<Installed>, InstallError> {
        let source = match source {
            Source::ChooseArchive => {
                let Some(window) = self.window() else {
                    return Ok(None);
                };
                let owner = window.window().winit_window().await?;
                let text = window.global::<PluginReviewText>();
                let title = text.get_choose_package();
                let filter = text.get_package_files();
                drop(window);
                let file = AsyncFileDialog::new()
                    .set_title(title)
                    .set_parent(owner.as_ref())
                    .add_filter(filter, &["iinaplgz"])
                    .pick_file()
                    .await;
                let Some(file) = file else { return Ok(None) };
                Source::Archive(file.path().to_owned())
            }
            source => source,
        };
        let Some(window) = self.window() else {
            return Ok(None);
        };
        match &source {
            Source::Repository { source, .. } => {
                report(&window, PluginStatus::Downloading, source);
            }
            _ => report(&window, PluginStatus::Reading, ""),
        }
        drop(window);
        let profile = self.installer.profile.clone();
        let review = run_worker("plugin-import-stage", move || {
            Ok(profile.review(source.stage(&profile)?)?)
        })
        .await?;
        if !self.confirm(&review).await? {
            return Ok(None);
        }
        let Some(window) = self.window() else {
            return Ok(None);
        };
        self.phase.set(Phase::Installing);
        report(&window, PluginStatus::Installing, &review.manifest().name);
        drop(window);
        let profile = self.installer.profile.clone();
        run_worker("plugin-import-commit", move || Ok(profile.install(review)?))
            .await
            .map(Some)
    }

    async fn confirm(&self, review: &Review) -> Result<bool, InstallError> {
        let Some(window) = self.window() else {
            return Ok(false);
        };
        let owner = window.window().winit_window().await?;
        let manifest = review.manifest();
        let text = window.global::<PluginReviewText>();
        let title = text.invoke_install_title(manifest.name.as_str().into(), review.replaces());
        let can_enable =
            self.installer.settings.runtime_available && current_runtime_supports(manifest);
        let effect = if can_enable {
            text.get_will_enable()
        } else {
            text.get_runtime_unavailable()
        };
        let permissions = describe_permissions(&window, manifest);
        let permissions = if permissions.is_empty() {
            text.get_no_additional_permissions().to_string()
        } else {
            permissions
        };
        drop(window);
        let result = AsyncMessageDialog::new()
            .set_parent(owner.as_ref())
            .set_title(title.as_str())
            .set_description(format!("{effect}\n\n{permissions}"))
            .set_buttons(MessageButtons::YesNo)
            .show()
            .await;
        Ok(result == MessageDialogResult::Yes)
    }
}

fn report(window: &PreferencesWindow, status: PluginStatus, argument: impl ToString) {
    set_status(window, status::describe(window, status, argument));
}

fn set_status(window: &PreferencesWindow, status: SharedString) {
    window.set_plugin_update_status(status.clone());
    if window.get_plugin_github_sheet_open() {
        window.global::<PluginStoreState>().set_status(status);
    }
}

async fn run_worker<T: Send + 'static>(
    title: &'static str,
    work: impl FnOnce() -> Result<T, InstallError> + Send + 'static,
) -> Result<T, InstallError> {
    let (complete, result) = tokio::sync::oneshot::channel();
    crate::background::spawn_named(title, move || {
        // The requester may have stopped waiting; the reply then has no recipient.
        let _ = complete.send(work());
    })
    .map_err(InstallError::Worker)?;
    result.await.map_err(InstallError::Interrupted)?
}

#[cfg(test)]
mod tests;
