//! Player-owned subtitle search window and its provider callbacks.
mod automatic_search;
mod builtin_download;
mod media;
mod plugin_search;
mod shooter;
mod source;
use super::{
    ChoiceProvider, ResultRow, provider_from_index, provider_index, provider_name, search_provider,
};
use crate::ui_binding::bind;
use crate::{
    OnlineSubtitlesWindow, PlaybackStore, PlayerWindow, online_subtitles_credentials::Credential,
    subtitle_discovery::Readiness,
};
use automatic_search::install_automatic_search;
use media::Media;
use riina_core::online_subtitles::{Provider, ResultSelection};
use riina_mpv::CommandSender;
use slint::{ComponentHandle, ModelRc, Weak};
use source::Source;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

#[derive(Clone, PartialEq, Eq)]
struct SearchContext {
    media: Media,
    media_path: Option<PathBuf>,
    languages: String,
    provider: ChoiceProvider,
}

#[derive(Default)]
struct SearchRequests {
    automatic: Cell<Option<u64>>,
    manual: Cell<Option<u64>>,
}

fn provider_credential(app: &PlayerWindow, provider: ChoiceProvider) -> (Credential, String) {
    let preferences = app.player_preferences();
    let (credential, cached) = match provider {
        ChoiceProvider::OpenSubtitles => (
            Credential::OpenSubtitles,
            preferences.get_open_subtitles_api_key(),
        ),
        ChoiceProvider::Assrt => (Credential::Assrt, preferences.get_assrt_token()),
    };
    (credential, cached.to_string())
}

#[derive(Clone, Default)]
struct SearchState {
    context: Rc<RefCell<Option<SearchContext>>>,
    rows: Arc<Mutex<Vec<ResultRow>>>,
    selection: Rc<RefCell<ResultSelection>>,
    ticket: Arc<AtomicU64>,
}

impl SearchState {
    fn start(
        &self,
        app: &PlayerWindow,
        slot: &RefCell<Option<OnlineSubtitlesWindow>>,
        sender: &CommandSender,
        playback: &PlaybackStore,
        context: SearchContext,
        query: String,
    ) {
        let existing = slot.borrow().as_ref().map(ComponentHandle::clone_strong);
        let window = if let Some(window) = existing {
            if (window.get_searching() || window.get_downloading())
                && self.context.borrow().as_ref() == Some(&context)
            {
                return;
            }
            window
        } else {
            let window = match OnlineSubtitlesWindow::new() {
                Ok(window) => window,
                Err(error) => {
                    crate::diagnostics::report(
                        app,
                        format!("Could not open online subtitle search: {error}"),
                    );
                    return;
                }
            };
            install_window_callbacks(app, &window, self, sender, playback);
            crate::auxiliary_windows::appearance::follow_player(&window);
            crate::platform::center_auxiliary_window(&window, app);
            *slot.borrow_mut() = Some(window.clone_strong());
            window
        };
        let provider = context.provider.provider();
        let can_search = context.media_path.is_some() || source::is_stream_title(&query);
        self.retire(&window);
        _ = window.hide();
        *self.context.borrow_mut() = Some(context);
        window.set_query(query.into());
        window.set_provider_index(provider_index(provider));
        window.set_status_text(window.invoke_ready_message(provider_name(provider).into()));
        if can_search {
            window.invoke_search();
        } else if show_search_window(app, &window) {
            window.invoke_focus_title();
        }
    }

    fn retire(&self, window: &OnlineSubtitlesWindow) {
        self.ticket.fetch_add(1, Ordering::AcqRel);
        self.context.borrow_mut().take();
        riina_core::sync::lock(&self.rows).clear();
        self.selection.borrow_mut().clear();
        window.set_searching(false);
        window.set_downloading(false);
        window.set_selected_count(0);
        window.set_results(ModelRc::default());
    }

    fn request(&self) -> Option<Request> {
        Some(Request {
            context: self.context.borrow().as_ref()?.clone(),
            counter: self.ticket.clone(),
            ticket: self.ticket.load(Ordering::Acquire),
        })
    }
}

fn show_search_window(app: &PlayerWindow, window: &OnlineSubtitlesWindow) -> bool {
    if window.window().is_visible() {
        return true;
    }
    if let Err(error) = crate::platform::show_window(window) {
        crate::diagnostics::report(
            app,
            format!("Could not show online subtitle search: {error}"),
        );
        return false;
    }
    crate::platform::apply_window_material(window, crate::platform::SurfaceRole::OnlineSubtitles);
    true
}

fn update_search_status(
    app: &PlayerWindow,
    window: &OnlineSubtitlesWindow,
    message: slint::SharedString,
) {
    window.set_status_text(message.clone());
    crate::diagnostics::notice(app, message);
}

struct Request {
    context: SearchContext,
    counter: Arc<AtomicU64>,
    ticket: u64,
}

impl Request {
    fn active(&self) -> bool {
        self.ticket == self.counter.load(Ordering::Acquire)
    }

    fn check(&self, owner: &Player, window: &OnlineSubtitlesWindow) -> Option<PlayerWindow> {
        let app = owner.app.upgrade()?;
        if self
            .context
            .media
            .is_current(&app, &riina_core::sync::lock(&owner.playback))
        {
            Some(app)
        } else {
            window.set_status_text(window.invoke_media_changed_message());
            None
        }
    }
}

#[derive(Clone)]
struct Player {
    app: Weak<PlayerWindow>,
    playback: PlaybackStore,
}

pub(crate) struct SearchWindowGuard {
    window: Rc<RefCell<Option<OnlineSubtitlesWindow>>>,
    builtin: SearchState,
    plugin: Option<plugin_search::Search>,
    shooter: shooter::Search,
    _automatic_search: Rc<crate::repeating_timer::RepeatingTimer>,
}

impl Drop for SearchWindowGuard {
    fn drop(&mut self) {
        self.shooter.cancel();
        if let Some(window) = self.window.borrow_mut().take() {
            self.builtin.retire(&window);
            // A window that is already closing has nothing left to hide.
            let _ = window.hide();
        }
        if let Some(plugin) = &self.plugin {
            plugin.close();
        }
    }
}

/// The handles every Find Online Subtitles entry point shares.
#[derive(Clone)]
struct SearchHandles {
    window: Rc<RefCell<Option<OnlineSubtitlesWindow>>>,
    search: SearchState,
    shooter: shooter::Search,
    requests: Rc<SearchRequests>,
    playback: PlaybackStore,
}

impl SearchHandles {
    /// Stop the built-in search and hide its window before another provider takes over.
    fn retire_builtin(&self) {
        if let Some(window) = self.window.borrow().as_ref() {
            self.search.retire(window);
            _ = window.hide();
        }
    }
}

pub(crate) fn connect_player(
    app: &PlayerWindow,
    sender: CommandSender,
    playback: PlaybackStore,
    subtitle_discovery_ready: Arc<Readiness>,
    plugins: Option<crate::plugin_host::PluginHostHandle>,
) -> SearchWindowGuard {
    let handles = SearchHandles {
        window: Rc::new(RefCell::new(None)),
        search: SearchState::default(),
        shooter: shooter::Search::default(),
        requests: Rc::new(SearchRequests::default()),
        playback,
    };
    let requested_provider = Rc::new(Cell::new(None::<Provider>));
    let plugin_search = plugins.map(|host| {
        plugin_search::Search::new(app, host, sender.clone(), handles.playback.clone())
    });
    if let Some(plugin) = plugin_search.clone() {
        let handles = handles.clone();
        app.menu_actions()
            .on_find_online_subtitles_with_plugin(move |key| {
                handles
                    .requests
                    .manual
                    .set(Some(riina_core::sync::lock(&handles.playback).generation));
                handles.shooter.cancel();
                handles.retire_builtin();
                plugin.open(key.as_str());
            });
    }
    install_find_online_subtitles(
        app,
        &handles,
        &requested_provider,
        plugin_search.clone(),
        sender,
    );
    bind!(
        window(app),
        app.menu_actions(),
        on_find_online_subtitles_with_provider,
        [requested_provider],
        |app, index| {
            requested_provider.set(Some(provider_from_index(index)));
            app.menu_actions().invoke_find_online_subtitles();
        }
    );

    SearchWindowGuard {
        window: handles.window,
        builtin: handles.search,
        plugin: plugin_search,
        shooter: handles.shooter,
        _automatic_search: install_automatic_search(
            app,
            handles.playback,
            subtitle_discovery_ready,
            handles.requests,
        ),
    }
}

fn install_find_online_subtitles(
    app: &PlayerWindow,
    handles: &SearchHandles,
    requested_provider: &Rc<Cell<Option<Provider>>>,
    plugin: Option<plugin_search::Search>,
    sender: CommandSender,
) {
    let app_weak = app.as_weak();
    let handles = handles.clone();
    let requested_provider_for_open = requested_provider.clone();
    app.menu_actions().on_find_online_subtitles(move || {
        let automatic_generation = handles.requests.automatic.take();
        let requested_provider = requested_provider_for_open.replace(None);
        let Some(app) = app_weak.upgrade() else {
            return;
        };
        let playback = riina_core::sync::lock(&handles.playback).clone();
        if automatic_generation.is_none() {
            handles.requests.manual.set(Some(playback.generation));
        }
        if automatic_generation.is_some_and(|generation| {
            generation != playback.generation || !source::has_local_media(&playback)
        }) {
            return;
        }
        if let Some(plugin) = &plugin {
            let key = app
                .player_preferences()
                .get_open_subtitles_plugin_provider();
            if requested_provider.is_none()
                && crate::online_subtitles_preferences::plugin_label(&app, key.as_str()).is_some()
            {
                handles.shooter.cancel();
                handles.retire_builtin();
                plugin.open(key.as_str());
                return;
            }
            plugin.close();
        }
        let preferences = app.player_preferences();
        let provider = requested_provider.unwrap_or_else(|| {
            provider_from_index(preferences.get_open_subtitles_provider_index())
        });
        let source = match Source::for_media(&app, &playback, provider) {
            Ok(source) => source,
            Err(error) => {
                crate::diagnostics::notice(&app, error);
                return;
            }
        };
        let (media, media_path, query, choice) = match source {
            Source::Choice {
                media,
                path,
                query,
                provider,
            } => (media, path, query, provider),
            Source::Shooter { media, path } => {
                handles.retire_builtin();
                handles
                    .shooter
                    .start(&app, media, path, &handles.playback, &sender);
                return;
            }
        };
        handles.shooter.cancel();
        let context = SearchContext {
            media,
            media_path,
            languages: preferences.get_subtitle_preferred_languages().to_string(),
            provider: choice,
        };
        handles.search.start(
            &app,
            &handles.window,
            &sender,
            &handles.playback,
            context,
            query,
        );
    });
}

fn install_window_callbacks(
    app: &PlayerWindow,
    window: &OnlineSubtitlesWindow,
    state: &SearchState,
    sender: &CommandSender,
    playback: &PlaybackStore,
) {
    let owner = Player {
        app: app.as_weak(),
        playback: playback.clone(),
    };
    crate::appearance_preferences::install_system_typography(window);
    install_search(window, state, owner.clone());
    install_selection(window, state);
    builtin_download::install(window, state, owner, sender);
    install_auxiliary_actions(app, window, state);
}

fn install_search(window: &OnlineSubtitlesWindow, state: &SearchState, owner: Player) {
    let weak_window = window.as_weak();
    let state = state.clone();
    window.on_search(move || {
        let (Some(window), Some(request)) = (weak_window.upgrade(), state.request()) else {
            return;
        };
        if window.get_searching() || window.get_downloading() {
            return;
        }
        let Some(app) = request.check(&owner, &window) else {
            return;
        };
        let query = window.get_query().to_string();
        if request.context.media_path.is_none() && !source::is_stream_title(&query) {
            window.set_status_text(window.invoke_title_required_message());
            return;
        }
        let provider = request.context.provider;
        let (credential, cached) = provider_credential(&app, provider);
        let provider_id = provider.provider();
        window.set_searching(true);
        window.set_provider_index(provider_index(provider_id));
        update_search_status(
            &app,
            &window,
            window.invoke_searching_message(provider_name(provider_id).into()),
        );
        window.set_selected_count(0);
        state.selection.borrow_mut().clear();
        riina_core::sync::lock(&state.rows).clear();
        window.set_results(ModelRc::default());
        let weak_window = window.as_weak();
        let rows = state.rows.clone();
        let owner = owner.clone();
        let started = crate::background::spawn_named("riina-subtitle-search", move || {
            if !request.active() {
                return;
            }
            let secret = credential.resolve(cached).map_err(String::from);
            if !request.active() {
                return;
            }
            let result = secret.and_then(|secret| {
                search_provider(
                    provider,
                    &secret,
                    request.context.media_path.as_deref(),
                    &query,
                    &request.context.languages,
                )
                .map_err(String::from)
            });
            // The result has no recipient once its window or event loop closes.
            let _ = crate::background::to_ui(weak_window, move |window| {
                if !request.active() {
                    return;
                }
                window.set_searching(false);
                let Some(app) = request.check(&owner, &window) else {
                    return;
                };
                match result {
                    Ok(found) => present_results(&app, &window, &rows, provider_id, found),
                    Err(error) => update_search_status(&app, &window, error.into()),
                }
            });
        });
        if let Err(error) = started {
            window.set_searching(false);
            update_search_status(
                &app,
                &window,
                format!("Could not start subtitle search: {error}").into(),
            );
        }
    });
}

fn present_results(
    app: &PlayerWindow,
    window: &OnlineSubtitlesWindow,
    rows: &Mutex<Vec<ResultRow>>,
    provider: Provider,
    found: Vec<ResultRow>,
) {
    let count = found.len();
    show_results(window, rows, provider, found);
    if count != 1 {
        crate::diagnostics::notice(app, window.get_status_text());
    }
    if count > 1 {
        show_search_window(app, window);
    }
}

fn show_results(
    window: &OnlineSubtitlesWindow,
    rows: &Mutex<Vec<ResultRow>>,
    provider: Provider,
    found: Vec<ResultRow>,
) {
    let count = found.len();
    let model = ui_rows(&found, &ResultSelection::default());
    *riina_core::sync::lock(rows) = found;
    window.set_selected_count(0);
    window.set_results(riina_ui::row_model(model));
    match count {
        1 => {
            window.invoke_select_result(0, false, false);
            window.invoke_download_selected();
        }
        _ => window.set_status_text(window.invoke_results_message(
            provider_name(provider).into(),
            i32::try_from(count).unwrap_or(i32::MAX),
        )),
    }
}

fn install_selection(window: &OnlineSubtitlesWindow, state: &SearchState) {
    let weak_window = window.as_weak();
    let rows = state.rows.clone();
    let selection = state.selection.clone();
    window.on_select_result(move |index, extend, range| {
        let (Some(window), Ok(rows)) = (weak_window.upgrade(), rows.lock()) else {
            return;
        };
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let mut selection = selection.borrow_mut();
        selection.click(
            index,
            rows.len(),
            riina_core::SelectionKeys { add: extend, range },
        );
        let selected_count = i32::try_from(selection.len()).unwrap_or(i32::MAX);
        let model = ui_rows(&rows, &selection);
        window.set_results(riina_ui::row_model(model));
        window.set_selected_count(selected_count);
        window.set_status_text(window.invoke_selection_message(selected_count));
    });

    let weak_window = window.as_weak();
    let rows = state.rows.clone();
    let selection = state.selection.clone();
    window.on_selection_action(move |action| {
        if action != 0 {
            return;
        }
        let (Some(window), Ok(rows)) = (weak_window.upgrade(), rows.lock()) else {
            return;
        };
        let mut selection = selection.borrow_mut();
        selection.select_all(rows.len());
        window.set_results(riina_ui::row_model(ui_rows(&rows, &selection)));
        let selected_count = i32::try_from(selection.len()).unwrap_or(i32::MAX);
        window.set_selected_count(selected_count);
        window.set_status_text(window.invoke_selection_message(selected_count));
    });
}

fn install_auxiliary_actions(
    app: &PlayerWindow,
    window: &OnlineSubtitlesWindow,
    state: &SearchState,
) {
    let weak_window = window.as_weak();
    let cancel = state.clone();
    window.on_cancel(move || {
        if let Some(window) = weak_window.upgrade() {
            cancel.retire(&window);
            // A window that is already closing has nothing left to hide.
            let _ = window.hide();
        }
    });
    let weak_window = window.as_weak();
    let close = state.clone();
    window.window().on_close_requested(move || {
        if let Some(window) = weak_window.upgrade() {
            close.retire(&window);
        }
        slint::CloseRequestResponse::HideWindow
    });
    let weak_app = app.as_weak();
    window.on_open_assrt_site(move || {
        if let Some(app) = weak_app.upgrade()
            && let Err(error) = crate::platform::open_http_url_in_browser("https://assrt.net")
        {
            crate::diagnostics::report(&app, format!("Could not open Assrt.net: {error}"));
        }
    });
}

fn ui_rows(rows: &[ResultRow], selection: &ResultSelection) -> Vec<crate::OnlineSubtitleRow> {
    rows.iter()
        .enumerate()
        .map(|(index, row)| ui_row(row, selection.contains(index)))
        .collect()
}

fn ui_row(row: &ResultRow, selected: bool) -> crate::OnlineSubtitleRow {
    crate::OnlineSubtitleRow {
        file_name: row.file_name.clone().into(),
        language: row.language.clone().into(),
        release: row.release.clone().into(),
        year: row
            .year
            .map(|year| year.to_string())
            .unwrap_or_default()
            .into(),
        downloads: row
            .downloads
            .map(|downloads| downloads.to_string())
            .unwrap_or_default()
            .into(),
        rating: row
            .uploaded_at
            .clone()
            .or_else(|| row.rating.map(|rating| format!("{rating:.1}")))
            .unwrap_or_default()
            .into(),
        uploaded_at: row.uploaded_at.clone().unwrap_or_default().into(),
        selected,
    }
}

#[cfg(test)]
mod tests;
