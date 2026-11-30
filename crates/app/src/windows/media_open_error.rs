//! Open failures keep the application alive until the user dismisses the alert.
use super::close_observer::CloseObserver;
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

#[cfg(any(target_os = "windows", target_os = "macos"))]
async fn show(error: &OpenError, _dark: bool) {
    let (title, detail) = match error {
        OpenError::Playback(detail) => ("Cannot open this file or stream.", detail.as_str()),
        OpenError::NothingToOpen => ("Error", "Nothing to open."),
    };
    rfd::AsyncMessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(title)
        .set_description(detail)
        .set_buttons(rfd::MessageButtons::Ok)
        .show()
        .await;
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
async fn show(error: &OpenError, dark: bool) {
    if let Err(error) = show_desktop_alert(error, dark).await {
        crate::diagnostics::warn!("Could not show the media opening error: {error}");
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
async fn show_desktop_alert(error: &OpenError, dark: bool) -> Result<(), slint::PlatformError> {
    use riina_ui::MediaOpenErrorWindow;
    use slint::{CloseRequestResponse, ComponentHandle};

    let window = MediaOpenErrorWindow::new()?;
    crate::appearance_preferences::install_system_typography(&window);
    window.set_dark_theme(dark);
    match error {
        OpenError::Playback(detail) => window.set_detail(detail.as_str().into()),
        OpenError::NothingToOpen => window.set_nothing_to_open(true),
    }
    let (dismiss, response) = tokio::sync::oneshot::channel();
    let dismiss = Rc::new(Cell::new(Some(dismiss)));
    let close = move || {
        if let Some(dismiss) = dismiss.take() {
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
    let _ = response.await;
    window.hide()
}
