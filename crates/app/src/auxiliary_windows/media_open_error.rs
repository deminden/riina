//! Open failures keep the application alive until the user dismisses the alert.
use super::close_observer::CloseObserver;
use riina_ui::MediaOpenErrorWindow;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};

#[derive(Default)]
pub(crate) struct OpenErrors {
    active: Cell<bool>,
    pending: RefCell<VecDeque<(OpenError, bool)>>,
    pub(crate) closed: CloseObserver,
}

enum OpenError {
    Playback(String),
    NothingToOpen,
}

impl OpenErrors {
    pub(crate) fn is_active(&self) -> bool {
        self.active.get()
    }

    pub(crate) fn report(self: &Rc<Self>, detail: String, dark: bool) {
        self.enqueue(OpenError::Playback(detail), dark);
    }

    pub(crate) fn nothing_to_open(self: &Rc<Self>, dark: bool) {
        self.enqueue(OpenError::NothingToOpen, dark);
    }

    fn enqueue(self: &Rc<Self>, error: OpenError, dark: bool) {
        self.pending.borrow_mut().push_back((error, dark));
        if self.active.replace(true) {
            return;
        }
        let owner = self.clone();
        if let Err(error) = slint::spawn_local(async move { owner.show_pending().await }) {
            self.pending.borrow_mut().clear();
            self.active.set(false);
            crate::diagnostics::warn!("Could not present the media opening error: {error}");
        }
    }

    async fn show_pending(self: Rc<Self>) {
        // A set of separate opens can fail together. Show one alert at a time.
        while let Some((error, dark)) = self.next() {
            show(&error, dark).await;
        }
        self.active.set(false);
        self.closed.notify();
    }

    fn next(&self) -> Option<(OpenError, bool)> {
        self.pending.borrow_mut().pop_front()
    }
}

impl OpenError {
    fn window(&self) -> Result<MediaOpenErrorWindow, slint::PlatformError> {
        let window = MediaOpenErrorWindow::new()?;
        match self {
            Self::Playback(detail) => window.set_detail(detail.as_str().into()),
            Self::NothingToOpen => window.set_nothing_to_open(true),
        }
        Ok(window)
    }
}

async fn show(error: &OpenError, dark: bool) {
    if let Err(error) = show_alert(error, dark).await {
        crate::diagnostics::warn!("Could not show the media opening error: {error}");
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
async fn show_alert(error: &OpenError, _dark: bool) -> Result<(), slint::PlatformError> {
    let window = error.window()?;
    let title = window.get_alert_title();
    let detail = window.get_alert_detail();
    drop(window);
    let alert = rfd::AsyncMessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(title.as_str())
        .set_description(detail.as_str())
        .set_buttons(rfd::MessageButtons::Ok);
    crate::platform::own_alert(alert).show().await;
    Ok(())
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
async fn show_alert(error: &OpenError, dark: bool) -> Result<(), slint::PlatformError> {
    use slint::{CloseRequestResponse, ComponentHandle};

    let window = error.window()?;
    crate::appearance_preferences::install_system_typography(&window);
    window.set_dark_theme(dark);
    let (dismiss, response) = tokio::sync::oneshot::channel();
    let dismiss = Rc::new(Cell::new(Some(dismiss)));
    let close = move || {
        if let Some(dismiss) = dismiss.take() {
            // The worker may already have stopped; the signal then has no recipient.
            let _ = dismiss.send(());
        }
    };
    window.on_dismiss(close.clone());
    window.window().on_close_requested(move || {
        close();
        CloseRequestResponse::HideWindow
    });
    crate::platform::show_window(&window)?;
    window.invoke_focus_default();
    // Closing and dismissing both end the wait; which one happened does not matter.
    let _ = response.await;
    window.hide()
}

#[cfg(test)]
mod tests {
    use super::OpenError;

    #[test]
    fn media_open_alert_uses_the_selected_language_and_preserves_playback_detail()
    -> Result<(), Box<dyn std::error::Error>> {
        i_slint_backend_testing::init_no_event_loop();
        let detail = "Opening {0}.mkv";
        let playback = OpenError::Playback(detail.into()).window()?;
        let empty = OpenError::NothingToOpen.window()?;
        for (locale, title, empty_detail) in [
            (
                "ru",
                "Не удалось открыть файл или поток.",
                "Нечего открывать.",
            ),
            ("ar", "تعذّر فتح هذا الملف أو البث.", "لا يوجد شيء لفتحه."),
        ] {
            slint::select_bundled_translation(locale)?;
            assert_eq!(playback.get_alert_title(), title);
            assert_eq!(playback.get_alert_detail(), detail);
            assert_eq!(empty.get_alert_detail(), empty_detail);
        }
        slint::select_bundled_translation("en")?;
        Ok(())
    }
}
